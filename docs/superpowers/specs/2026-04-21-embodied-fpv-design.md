# NPC Embodied FPV Control — Design

**Date:** 2026-04-21
**Status:** Draft for review
**Supersedes:** the original Phase 3 scope in `2026-04-21-npc-physics-sandbox-design.md` (second NPC + speech). That scope moves to Phase 4.

## Summary

Replace Phase 2's semantic action set (`walk_to entity`, `grab entity`) with embodied low-level actions (`walk_forward`, `turn`, `pitch`, `grab`) and give Alice a first-person vision camera whose output is sent to Gemma as a multimodal input every LLM tick. The LLM no longer reasons over coordinate strings — it sees an image and acts on what's in front of her.

This solves the Phase 2 failure where Alice tries to walk *into* a table because the LLM doesn't understand that a block "at" a position is actually on top of something solid. With vision, Gemma sees the table; with `turn` / `walk_forward` she navigates around it.

## Goals and Non-Goals

### Goals

- Alice navigates by observation, not coordinates: she turns, walks, and looks at things using only what she sees.
- `grab` is aimed by look direction (camera crosshair), not by entity name. Gemma chooses what to grab by *looking at it*.
- Text prompt shrinks to identity + goal + self-state + event log. Spatial reasoning lives entirely in the image.
- Alice can still be driven manually via keyboard for testing (arrow keys), so the embodied physics is testable without an LLM.

### Non-Goals

- Second NPC, speech, or any social dynamics. (Phase 4.)
- Sub-decimeter precision building (walls, stacks of 4+ blocks). Rough stacking works; precision planning is Phase 4.
- Planning / GOAP. Actions are decided one tick at a time; the event buffer is the only memory.
- Scene generation, user chat, drag-and-poke. Still Phase 4+.
- Left arm control. The right arm is the manipulator; the left arm hangs for visual symmetry.
- Backward compatibility with Phase 2's `Intent::WalkTo { target }` / `Intent::Grab { target }`. Those are removed.

## Action Set

Eight actions total. Grammar-constrained JSON via Ollama's `format` field.

| Action | Schema | Behavior |
|---|---|---|
| `walk_forward` | `{meters: f32}` | Signed distance in body's local -Z direction. Negative = backward. Clamped to ±3m per action. |
| `turn` | `{degrees: f32}` | Signed rotation around Y axis. Positive = right (clockwise from above). Clamped to ±180° per action. |
| `pitch` | `{degrees: f32}` | Signed head pitch adjustment. Positive = look up. Camera pitch is an accumulating state clamped to ±60°. |
| `grab` | `{}` | Extend right arm along head-forward direction. If a grabbable entity is within 0.25m of hand on completion, attach via fixed joint. If not, retract arm, emit `ActionFailed("grab: nothing in reach")`. |
| `drop` | `{}` | Release held entity (destroy fixed joint). Arm retracts to rest. No-op if not holding. |
| `place` | `{}` | Lower held entity vertically until first contact with another collider. Release on contact. Arm retracts. No-op if not holding. |
| `rotate_held` | `{degrees: f32}` | Rotate held entity around Y axis by signed degrees. Snap to nearest 45° if within 5°. No-op if not holding. |
| `wait` | `{}` | No action. Physics continues; LLM sees updated state next tick. |

A "grabbable" entity is any `RigidBody::Dynamic` with a Collider. Statics (table, ground, red_mat) fail `grab` with a clear event.

### Schema

```json
{
  "type": "object",
  "properties": {
    "action": {"enum": ["walk_forward","turn","pitch","grab","drop","place","rotate_held","wait"]},
    "meters":  {"type": "number"},
    "degrees": {"type": "number"}
  },
  "required": ["action"],
  "allOf": [
    {"if": {"properties": {"action": {"const": "walk_forward"}}}, "then": {"required": ["action","meters"]}},
    {"if": {"properties": {"action": {"const": "turn"}}},         "then": {"required": ["action","degrees"]}},
    {"if": {"properties": {"action": {"const": "pitch"}}},        "then": {"required": ["action","degrees"]}},
    {"if": {"properties": {"action": {"const": "rotate_held"}}},  "then": {"required": ["action","degrees"]}}
  ]
}
```

## Architecture Changes from Phase 2

### Physics: rotation unlocked, head pitch added

- `src/physics/character.rs`: `LockedAxes::ROTATION_LOCKED` → `LockedAxes::ROTATION_LOCKED_X | LockedAxes::ROTATION_LOCKED_Z`. Alice can now rotate around Y, but cannot tip over.
- New component: `HeadPitch(pub f32)` on the character body. Units: radians. Clamped `[-π/3, π/3]` (±60°).
- `Character::max_speed` (2.5 m/s) stays; add `Character::max_turn_rate = 120°/s`.

### Motor system: facing-relative motion

- `walk_forward { meters }`: LocomotionState → Walking. Each frame, applies linear velocity in `body_rotation * Vec3::NEG_Z * sign(meters) * max_speed`. Tracks traveled distance as projection of `(current - walk_start)` onto `sign(meters) * body_forward`. Exits Walking when traveled ≥ |meters|.
- `turn { degrees }`: LocomotionState → Turning. Each frame, applies `angvel.y = sign(degrees) * max_turn_rate_rad`. Tracks rotation delta against `turn_start_yaw` with wraparound. Exits Turning when delta ≥ |degrees|.
- `pitch { degrees }`: Instantaneous. Updates `HeadPitch`, clamps to ±60°, emits observation event.
- `rotate_held { degrees }`: Instantaneous. If ArmState is Holding, rotates the held body around Y by `degrees` (with 45° snap if within 5° of a cardinal).

### Arm tracks head direction

- Shoulder world position = `body.translation + body.rotation * Vec3::new(0.35, 0.4, 0.0)`.
- Head forward world direction = `body.rotation * Quat::from_rotation_x(head_pitch) * Vec3::NEG_Z`.
- When FSM is `Reaching`, arm IK target = `shoulder + head_forward * (upper_len + lower_len) * 0.95`. (Just short of full extension so IK is always reachable.)
- Existing proximity-based contact (`hand within 0.25m of target`) stays but is now evaluated against *all* grabbable entities each frame, not a named target. The target that triggers the transition is recorded in a new `GrabIntent` scratch state.

### Motor FSM: split into two parallel state machines

Phase 1's single `MotorState` enum conflated locomotion with arm state, which becomes awkward once Alice can `walk_forward` while `Holding`. Split into two independent FSMs on the same entity:

**`LocomotionState`** (replaces the walk/turn portion of MotorState)

| State | Purpose | Transition out |
|---|---|---|
| `Idle` | No motion | On new walk_forward / turn intent |
| `Walking` | Executing `walk_forward` | Traveled distance ≥ |target|, or blocked for > 3s, or new intent |
| `Turning` | Executing `turn` | Rotation delta ≥ |target|, or new intent |

**`ArmState`** (replaces the grab/hold portion)

| State | Purpose | Transition out |
|---|---|---|
| `Empty` | Arm at rest | `grab` intent → Reaching |
| `Reaching` | Arm extending along head-forward | Proximity to any grabbable ≤ 0.25m → Gripping; 1.5s elapsed without proximity → Empty (failed) |
| `Gripping` | Single-tick: attach fixed joint to closest in-proximity entity | → Holding |
| `Holding` | Carrying an object | `drop` → Empty; `place` → Placing |
| `Placing` | Held object descending toward ground along world -Y | Contact with any collider below held object → Empty (success); 3s elapsed without contact → Empty (failed, surfaces as "dropped without placement") |

Locomotion and arm advance independently each tick. An action applies to one FSM or the other (or neither, for `pitch` / `rotate_held`):

| Action | Affects |
|---|---|
| `walk_forward` | LocomotionState |
| `turn` | LocomotionState |
| `pitch` | Neither (instant mutation of `HeadPitch`) |
| `grab` | ArmState (if currently Empty) |
| `drop` | ArmState (if currently Holding) |
| `place` | ArmState (if currently Holding) |
| `rotate_held` | Neither (instant mutation of the held body's rotation) |
| `wait` | LocomotionState → Idle; ArmState unchanged |

### Per-action progress tracking

`Walking` and `Turning` need cumulative progress to know when the action is complete. A scratch component holds this:

```rust
#[derive(Component, Default)]
pub struct ActionProgress {
    pub walk_start: Option<Vec3>,      // body.translation at walk_forward start
    pub walk_target_meters: f32,       // signed target
    pub walk_blocked_for: f32,         // seconds with < 0.05m progress; reset on movement
    pub turn_start_yaw: Option<f32>,   // body.rotation.to_euler().1 at turn start
    pub turn_target_degrees: f32,      // signed target
    pub reach_elapsed: f32,            // seconds in Reaching, for timeout
    pub place_elapsed: f32,            // seconds in Placing, for timeout
}
```

Reset the relevant fields when entering the corresponding state.

### Vision pipeline

New module: `src/vision/mod.rs` with:

- `FpvCamera` component: marker for Alice's first-person camera entity.
- `spawn_fpv_camera(body: Entity)`: parents the camera to Alice's body at local `(0, 0.6, 0)`. Camera's own transform contains `Quat::from_rotation_x(head_pitch)` (updated per-frame from `HeadPitch`). Camera's `RenderTarget` is an `Image` asset sized 512×512.
- `vision_capture_system`: triggered by a resource flag (`CaptureRequested`). On trigger: schedules a GPU→CPU readback of the camera's target image, stores result in `CapturedFrame` resource, clears flag. Only runs when flag is set (once per LLM tick).
- `encode_jpeg(raw_bgra_or_rgba: &[u8], w: u32, h: u32) -> Vec<u8>`: pure function using the `image` crate with JPEG quality 80.
- `overlay_crosshair(pixels: &mut [u8], w, h)`: pure function that draws a 9-pixel cross at image center. Applied before JPEG encoding.

Dependencies added: `image = { version = "0.25", default-features = false, features = ["jpeg"] }`.

### LLM integration

**Trait change** (`src/llm/provider.rs`):

```rust
pub struct ChatOutput {
    pub action: Value,              // parsed JSON response (grammar-constrained)
    pub thinking: Option<String>,   // Gemma's native thinking trace, if provider supports it
}

#[async_trait]
pub trait LlmProvider: Send + Sync {
    async fn chat(
        &self,
        system: &str,
        user: &str,
        schema: &Value,
        image: Option<&[u8]>,   // JPEG bytes; None = text-only
    ) -> Result<ChatOutput, LlmError>;
}
```

`MockLlmProvider` returns `thinking: None` plus its scripted action.

`OllamaProvider` sends `{"think": true, ...}` in the chat request body (Gemma 4 e4b lists `thinking` in its Ollama capabilities). Ollama's response in thinking mode has `message.thinking` and `message.content` as separate fields; we parse both. If `thinking` is absent (e.g., model without that capability), we return `thinking: None` without error.

Image handling: `Some(bytes)` → base64, set `messages[1].images: [base64]` per Ollama's multimodal API.

**Brain change** (`src/npc/brain.rs`): before spawning the LLM task, trigger a vision capture and block on the readback (microseconds). Pass the JPEG bytes into the task's `chat` call. On completion, store both `outcome.action` (dispatched as before) and `outcome.thinking` into `Brain::last_thinking: Option<String>` for the debug overlay.

### Text prompt (stripped)

```
You are Alice.
You are curious and methodical.
Your goal: {goal_text}

You are standing. { "You are holding {name}." | "Your hands are empty." }

Recent events:
{bullets with +/-/!/. tags, up to 6}

You can see the room in the image. The small + at the center is where your arm
will aim when you grab. Choose ONE action as JSON:
  {"action":"walk_forward","meters":...}
  {"action":"turn","degrees":...}  (positive = right)
  {"action":"pitch","degrees":...}  (positive = up, clamped ±60°)
  {"action":"grab"}
  {"action":"drop"}
  {"action":"place"}
  {"action":"rotate_held","degrees":...}
  {"action":"wait"}
```

Removed from Phase 2's prompt: the "Around you:" entity list and the `describe_relative_xz` strings. Vision replaces them.

### Default tick interval

`think_interval_secs` default: 3.0 → 7.0. Breakdown of the budget: ~1–2s for vision processing, ~3–5s for thinking tokens (Gemma emits reasoning before the final answer), ~0.5s for the grammar-constrained action output. We conservatively leave some headroom.

### Debug overlay: show the thinking

Phase 2's overlay shows name, goal, last action. Phase 3 adds:

- **`thinking` preview**: last ~200 chars of Gemma's reasoning trace, word-wrapped. If longer, truncate with ellipsis.
- A keybind (`T`) toggles between showing just the last line and showing the full thinking trace.

Layout stays bottom-left. Total overlay height grows from ~4 lines to ~8–12 lines when expanded.

A new `Brain::last_thinking: Option<String>` field holds it. Updated in `brain_poll_system` alongside `last_action_summary`.

## Data Flow

```
Every LLM tick (per-NPC, staggered):

  Brain.timer fires
      │
      ▼
  Set CaptureRequested = true
      │
      ▼  (next frame, vision_capture_system reads GPU → CapturedFrame)
  Build stripped text prompt from Alice's state + events
      │
      ▼
  Spawn IoTaskPool task:
      • base64 the captured JPEG
      • OllamaProvider.chat(system, user, schema, Some(jpeg))
      • receive {action, thinking} from Ollama (think: true)
      • parse action into NpcAction
      • return in LlmCallOutcome
      │
      ▼  (~5-7s later, async)
  brain_poll_system picks up result
      │
      ├─► brain.last_thinking = outcome.thinking    (for overlay)
      │
      ▼
  Dispatch action:
      walk_forward / turn / pitch / rotate_held → set Intent + motor progresses
      grab / drop / place → set Intent + FSM transition
      wait → Intent::Idle
      │
      ▼
  Append ActionStarted to EventBuffer
```

## Error Handling

- **Vision capture fails** (GPU readback error) → log warning; LLM call proceeds text-only that tick (`image: None`). Degraded but not fatal.
- **Ollama rejects oversize image** → shouldn't happen at 512×512 JPEG q80 (~50KB), but on HTTP 413 we retry without image once.
- **LLM returns an action with out-of-range numeric** (e.g., `walk_forward 100`) → clamp silently at dispatch. Don't fail the action.
- **`walk_forward` into an obstacle** → motor applies velocity; physics blocks movement; traveled distance stalls. After a 3s timeout with no progress, FSM exits to Idle with `ActionFailed("walked into obstacle")` so Gemma sees the block.
- **`place` with nothing below the held object** (e.g., holding over the void) → held object falls during lowering; FSM exits to Idle with `ActionCompleted("dropped without placement")` when the held object's velocity exceeds a threshold and no contact has been detected.
- **Held object self-collides with Alice's body** when rotated → unlikely given arm collision filter; if it happens, the fixed joint constraint breaks the rotation. Acceptable.

## Manual Controls (for testing without LLM)

Keyboard only. Mouse click handlers removed.

| Key | Action |
|---|---|
| `W` / `S` | Apply linear velocity forward/back at max_speed while held |
| `A` / `D` | Apply angular velocity left/right at max_turn_rate while held |
| `Q` | Pitch head up by 10° (repeatable) |
| `Z` | Pitch head down by 10° (repeatable) |
| `E` | Trigger `grab` |
| `R` | Trigger `drop` |
| `F` | Trigger `place` |

These feed directly into the same `Intent` enum the LLM path uses, so the physics and motor paths are exercised identically.

## Testing

Pure functions get unit tests. Systems are smoke-tested by running the binary with Ollama live.

- `head_forward(body_rotation, head_pitch) -> Vec3` — pure function; unit tests for axis-aligned and off-axis bodies.
- `shoulder_world(body_translation, body_rotation) -> Vec3` — pure; test that a body rotated 90° puts the right shoulder where left was.
- `walk_progress(initial_position, current_position, target_meters, body_forward) -> (traveled, done)` — pure; test direction-projected distance.
- `turn_progress(initial_yaw, current_yaw, target_degrees) -> (turned, done)` — pure; handle wraparound near ±π.
- `clamp_head_pitch(current, delta, limit)` — pure; test saturation at limits.
- `overlay_crosshair` — pure pixel math; test a 32×32 image has exactly the crosshair pattern at center, rest untouched.
- `encode_jpeg` — smoke: 64×64 solid-color buffer produces a valid JPEG that decodes to within color tolerance.
- `NpcAction` round-trip serde tests for all 8 variants.
- Motor FSM transitions for new states (`Walking`, `Turning`, `Placing`) following the existing fsm_test.rs pattern.
- Integration: `MockLlmProvider` returns a scripted sequence (`turn 90`, `walk_forward 1`, `grab`); after N frames, assert Alice's position/rotation/held state matches.

## Risks

- **Gemma 4 e4b vision accuracy.** The 8B multimodal may not reliably tell a blue block from a red block at 512×512 if they're small in frame. Mitigation: if observed in practice, add entity color labels overlaid on visible grabbables as a second-pass fix.
- **LLM latency with images + thinking.** 5–7s per call under local Ollama (~2s for image processing, 3–5s for thinking tokens). At 7s tick we should be fine; if Gemma ever stalls past 10s the `OllamaProvider` timeout already fails gracefully.
- **Arm extending into Alice's face.** When head pitches hard down and `grab` fires, arm might enter the camera frustum and visually occlude. Acceptable (humans see their hand too) but worth watching.
- **Rotation + physics stacking.** With Y rotation unlocked, Alice can spin faster than intended under impulse from a held object. We cap angular velocity and rely on `angular_damping: 4.0` (already set).
- **Image size in prompts.** Base64 of a 50KB JPEG is ~67KB — transferred to Ollama via HTTP each tick. Trivial.

## Build Order (sketch)

Real plan comes next (writing-plans skill). Rough shape:

1. Unlock Y rotation, add `HeadPitch` component, update `arm_motor_system` to use body rotation for shoulder position.
2. Replace `Intent` enum with embodied variants; replace `NpcAction` and schema; update round-trip tests.
3. Motor FSM: add `Turning` and `Placing` states; rewrite `motor_system` to use facing-relative motion and track per-action progress.
4. `grab` raycast/proximity with head-forward arm target.
5. Vision: offscreen camera + render target + readback + JPEG encode + crosshair.
6. LlmProvider trait change, OllamaProvider multimodal request, brain wiring.
7. Strip perception prompt; delete obsolete `select_salient`/`describe_relative_xz`/`EntitySnapshot` (or leave unused for now).
8. New keyboard manual controls (WASDQZEF).
9. Smoke test: drive manually, verify embodied motor. Then autonomous with vision.

## Open Questions

- **Do we want a minimap too?** A small top-down inset in the FPV image could help Gemma with "where am I in the room" at negligible token cost. Deferred until we see FPV-only behavior.
- **Arm visible in frame or hidden?** FPV cameras in games often hide the character. Here we want the arm visible so Gemma can see where it's reaching. Confirmed: arm is rendered.
- **Head vs. body collision.** The body capsule is 1.2m tall (half-height 0.6, radius 0.3), so "head" at +0.6 from body center is near the top. No separate head collider. Acceptable.
