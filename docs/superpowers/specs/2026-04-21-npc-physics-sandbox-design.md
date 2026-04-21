# NPC Physics Sandbox — Design

**Date:** 2026-04-21
**Status:** Draft for review

## Summary

A native Rust application where two LLM-driven NPCs inhabit a procedurally generated 3D physics room and pursue a cooperative task the LLM also generated. The user watches, interacts by dragging/poking objects, and can chat into the room via an on-screen text box. Every tick the physics sim runs at 60Hz; between ticks the NPCs think in layers — hardcoded reflexes, procedural motor control, and a slow LLM brain that picks one high-level action per turn.

The project exists to answer: *does combining an LLM brain with a physics body produce watchable, emergent behavior?* Physics provides the reality-check that grounds LLM output; the LLM provides the social/narrative reasoning that scripted NPCs can't fake.

## Goals and Non-Goals

### Goals

- Prove the core loop is entertaining with two NPCs, one room, one goal.
- Keep inference fully local on a single consumer GPU (AMD 9070 XT).
- Make NPC decision-making legible via a debug overlay so behavior can be diagnosed.
- LLM generates both the scene and the NPC task, so each session is different.

### Non-Goals

- Multiplayer, networked viewing, or any server component.
- Humanoid animation, IK-driven ragdolls, or realistic character art.
- Long-horizon symbolic planning (GOAP). Out for v1; bolt on if NPCs look scatterbrained.
- Persistent memory across sessions. Rolling event buffer only.
- Formal success criteria for NPC tasks. Goals are natural-language strings; the demo runs indefinitely.
- Hardcoded scenarios. Every session is LLM-generated.

## Architecture Overview

Single native binary. Bevy owns the main loop, rendering, input, and ECS. bevy_rapier3d owns the physics world. An async task pool handles LLM calls without blocking the sim.

```
┌─────────────────────────────────────────────────────────────┐
│                        Bevy App                             │
│                                                             │
│  ┌──────────┐  ┌────────────┐  ┌──────────┐  ┌──────────┐   │
│  │  Render  │  │   Input    │  │  Rapier  │  │ NPC Sys  │   │
│  │  Systems │  │  Systems   │  │  Physics │  │ (layered)│   │
│  └──────────┘  └────────────┘  └──────────┘  └────┬─────┘   │
│                                                   │         │
│  ┌──────────────────────────────────────────┐     │         │
│  │      SceneSpec + Scene Loader            │     │         │
│  └──────────────────────────────────────────┘     │         │
│                                                   ▼         │
│  ┌──────────────────────────────────────────────────────┐   │
│  │          LlmProvider (trait, async)                  │   │
│  │          ├─ OllamaProvider (default)                 │   │
│  │          └─ stub for remote providers                │   │
│  └──────────────────────┬───────────────────────────────┘   │
│                         │ HTTP                              │
└─────────────────────────┼───────────────────────────────────┘
                          ▼
                  Ollama @ localhost:11434
                  model: gemma4:e4b
```

### Crate layout

Single Cargo project, organized as modules (not separate crates) for v1. Promote to workspace if modules grow past ~1kloc each.

```
src/
  main.rs                    — Bevy App, plugin registration, CLI args
  scene/
    spec.rs                  — SceneSpec types (serde)
    generator.rs             — Calls LLM, validates, retries
    loader.rs                — Spawns Bevy entities from spec
    primitives.rs            — Fixed palette (wall, table, block, etc.)
  npc/
    components.rs            — Personality, Goal, Brain, Perception, EventBuffer
    reactive.rs              — Layer 1: reflexes (flinch, balance)
    motor.rs                 — Layer 2: FSM + IK + pathing + ballistic
    strategic.rs             — Layer 4: LLM call scheduling + action dispatch
    perception.rs            — World state → narrative prompt string
    actions.rs               — Action enum + handlers (maps to motor state)
  llm/
    provider.rs              — LlmProvider trait + schema types
    ollama.rs                — Ollama impl
  ui/
    camera.rs                — Orbit camera
    debug_overlay.rs         — Per-NPC: goal, last action, perception preview
    chat.rs                  — ~ toggles input box; user text → perception event
    drag.rs                  — Left-click-drag + right-click-poke
  physics/
    character.rs             — Capsule body + jointed arms + motor driving
```

Is the architecture clear? Any layer or module that feels wrong?

## Components in Detail

### 1. Scene Generation

**Input:** an optional user prompt string ("messy kitchen"). If empty, a random seed word chosen from a short list.

**Flow:**
1. Build a system prompt listing the primitive palette and JSON schema.
2. Call `LlmProvider::chat` with grammar-constrained output (Ollama supports this via the `format` parameter with a JSON schema).
3. Parse into `SceneSpec`. On parse or validation failure, retry once with the error appended. On second failure, load a hand-authored fallback scene.
4. `scene::loader` walks the spec and spawns Bevy entities with Rapier colliders.

**SceneSpec** (pseudocode):

```rust
struct SceneSpec {
    description: String,         // for flavor / debug overlay
    floor: FloorSpec,            // size, color
    props: Vec<PropSpec>,        // primitive + transform + color
    npcs: [NpcSpec; 2],          // spawn pos, name, personality sentence
    goal: String,                // natural-language shared goal
}

enum Primitive {
    Wall, Ramp, Table, Shelf, Chair, Bucket, Mat,
    Block, Ball, Bottle, Rope,
    GoalZone,  // tagged region NPCs can reference
}
```

**Validation rules (hard fails):**
- No two static colliders overlap.
- Every NPC spawn is reachable from the floor (trivial flood-fill for v1).
- `goal` is non-empty and ≤200 chars.
- Prop count in [4, 30].
- NPC personality sentences ≤150 chars.

**Primitive palette is fixed** so Gemma can only choose from known shapes, positions, rotations (within bounds), and colors. No free-form mesh generation.

### 2. NPC Brain (layered)

Four layers, decreasing frequency, increasing abstraction:

**Layer 1 — Reactive (60Hz, hardcoded).**
Runs as a Bevy system on every physics tick. Examples:
- If tilted past 30°, apply corrective torque toward upright.
- If struck with impulse > threshold, play `flinch` animation (brief arm raise).
- If falling > 1s, emit motor-state transition to `STUMBLING`.

Contains zero LLM calls. Its only job is keeping NPCs looking alive between slow layers.

**Layer 2 — Motor (10–20Hz, procedural).**
Translates a stated intent (from Layer 4) into physics forces:
- `walk_to(target)` — steering behavior (seek + obstacle avoidance) for v1; A* navmesh if needed in v2.
- `grab(entity)` — two-bone IK solver drives arm motors to reach the target's position; on contact, attach a fixed joint between hand and object.
- `throw(target, strength)` — ballistic solver computes the impulse for a parabola landing near target; strength buckets scale magnitude.
- `place_on(surface)` — walk toward surface, IK to hover hand above it, release joint.
- `push(dir)` — impulse opposite the requested direction from the NPC's hand.
- `look_at(target)` — turn body+head quaternion toward target.
- `say(text)` — emits a SpeechEvent; writes into other NPCs' next perception and shows a speech bubble.
- `wait` — no-op; motor state goes IDLE.

Each intent maps to a small FSM (e.g. `REACHING → GRIPPING → HOLDING`). FSM reports success/failure back into the NPC's event buffer.

**Layer 3 — Tactical.** Intentionally empty in v1. Reserved for GOAP.

**Layer 4 — Strategic (~0.5–1Hz, LLM).**
Scheduled per NPC with a staggered offset so both NPCs don't hit the LLM simultaneously. Steps per call:

1. `perception::build_prompt(npc)` — produces the narrative prompt from world state.
2. `LlmProvider::chat(prompt, action_schema)` — async; returns a validated tool call.
3. Dispatch the action: either mutate NPC's `Goal` component (`set_goal`) or push an intent to Layer 2.
4. Append the action (and its eventual result) to the NPC's `EventBuffer` (ring buffer of 6).

If the LLM call times out (10s) or parse-retries fail, NPC emits `wait` and the miss is logged to the debug overlay.

### 3. Perception

A pure function:

```rust
fn build_prompt(
    npc: &Npc,
    world: &WorldView,
    heard: &[SpeechEvent],
    events: &EventBuffer,
) -> String
```

Assembly:
1. **Identity block** — name, personality sentence, current goal.
2. **Salient entities** — filter world by (distance ≤ 8m) OR (linear velocity > 0.1 m/s in the last 1s) OR (goal-tagged), sort by distance ascending with moving entities lifted to the top, cap at ~12. Describe each relative to NPC's facing: "2m to your left", "on the table in front of you".
3. **Goal-region summary** — e.g., "2 blocks already stacked on the red mat (unstable)" if a goal_zone exists.
4. **Self state** — holding / standing / arms free.
5. **Recent events** — up to 6 from the ring buffer, newest last. Speech from other NPCs and user chat appear here.
6. **Prompt footer** — "Respond with one action as JSON: {...}" and the schema.

No raw coordinates, quaternions, or entity IDs leak into the prompt. IDs are translated to names or short descriptions (`block_7` → "a blue block"). The processor is stateless; same inputs → same prompt.

### 4. User Interaction

| Input | Behavior |
|---|---|
| Left-click-drag | Spring joint between cursor ray intersection and object; physical drag. |
| Right-click | Apply impulse along camera-forward to clicked object. |
| Scroll | Zoom. |
| Middle-drag | Orbit camera around focal point. |
| WASD | Pan focal point. |
| Space | Pause/unpause physics and NPC ticks. |
| ` (backtick) | Open chat text box. Submitted text becomes a SpeechEvent audible to both NPCs. |
| B | Spawn a block at cursor hit point. |
| R | Regenerate scene (despawn world, re-run scene generator). |
| Tab | Toggle debug overlay. |

**Chat is perception, not a special channel.** To NPCs, the room has a disembodied voice. They react per personality.

### 5. LLM Integration

**Provider trait:**

```rust
#[async_trait]
trait LlmProvider: Send + Sync {
    async fn chat(
        &self,
        system: &str,
        user: &str,
        schema: &serde_json::Value,
    ) -> Result<serde_json::Value, LlmError>;
}
```

**OllamaProvider:**
- Endpoint: `POST http://localhost:11434/api/chat`.
- Model: `gemma4:e4b` (configurable via CLI `--model`).
- `format` field passed as a JSON schema for grammar-constrained decoding — makes malformed tool calls effectively impossible.
- Timeout: 10s per call.
- Retries: 1 on parse failure with the validation error appended to the user message.

**Two schemas in play:**
- `SceneSpec` schema — used once per scene generation.
- `NpcAction` schema — used per NPC tick; matches the action table in the action-space section.

### 6. Character Embodiment

Per NPC:
- One `RigidBody::Dynamic` capsule (body), locked in rotation around Y so it doesn't spin, dynamic around X/Z so it can fall over.
- Two `RigidBody::Dynamic` cylinder arms, attached with revolute joints at shoulder and elbow, motor-driven by the IK solver.
- One kinematic sphere "head" parented visually to the body.
- Facing direction is the body's forward vector; `look_at` rotates via motor on the Y-axis joint.

This is option **B** from brainstorming: NPCs are physical objects (can fall, bump, pile up), arms can actually reach and miss, but nothing as ambitious as a full ragdoll.

## Data Flow (per NPC tick)

```
┌─────────────────────────────────────────────────────────┐
│ Layer 4 scheduler fires for NPC                         │
│     │                                                   │
│     ▼                                                   │
│ perception::build_prompt() reads world + events         │
│     │                                                   │
│     ▼                                                   │
│ async task: OllamaProvider::chat(prompt, schema)        │
│     │                                                   │
│     ▼ (completes ~0.5–2s later)                         │
│ Parse NpcAction                                         │
│     │                                                   │
│     ├─ set_goal        → mutate Goal component          │
│     ├─ say             → emit SpeechEvent               │
│     └─ other actions   → push Intent to Motor FSM       │
│     │                                                   │
│     ▼                                                   │
│ Append to EventBuffer                                   │
└─────────────────────────────────────────────────────────┘

Meanwhile at 60Hz:
  - Rapier steps physics
  - Layer 1 applies reflexes
  - Layer 2 FSM progresses, reports results back into EventBuffer
  - Renderer draws frame
```

## Error Handling

System-boundary errors matter here; internal code is trusted.

- **LLM parse failure** → one retry with error context; if second fails, NPC gets `wait`, failure logged.
- **LLM timeout (10s)** → NPC gets `wait`, logged.
- **Ollama unreachable** → startup check on launch; hard-fail with a clear message ("start Ollama with: `ollama serve`").
- **Scene validation fails twice** → load fallback scene, warn in overlay.
- **Action preconditions fail at motor layer** (e.g., `grab` on out-of-reach target) → motor FSM reports `failed` into event buffer. The next perception includes "you tried to grab X but couldn't" — the LLM sees the failure and reacts.
- **NPC falls out of world** (physics escape) → reset to spawn point, emit `stumbled` event.

## Testing

Not TDD here — this is a creative/emergent prototype where "does it look good" is the truth. But structured tests where they pay off:

- **Scene spec validation** — unit tests on the validator (overlap detection, bounds, schema). Pure function, easy.
- **Perception builder** — snapshot tests: given a mock `WorldView`, assert the prompt string is what we expect. Catches regressions when we tune the format.
- **Ballistic solver** — unit tests that computed impulse actually lands near target in headless Rapier steps.
- **IK solver** — unit tests on reachability and elbow-flip edge cases.
- **Motor FSM transitions** — unit tests for each action's state machine.
- **Integration test: full tick loop** — mock `LlmProvider` returning scripted actions; assert NPC ends up in expected state after N ticks. Gives a non-GPU CI path.

## Open Questions

None blocking v1. Worth revisiting after the prototype runs:

- Does e4b's reasoning hold up for scene gen? If not, swap to `gemma4:31b` at Q4 (no architecture change).
- Does 6-event rolling buffer keep NPCs coherent for > 1 minute of play? If not, add summarization or a small vector recall.
- Do NPCs need `point` or `give_to` actions? Will know after watching the demo.
- Is 2 NPCs enough, or does 3 produce qualitatively different dynamics worth the extra context cost?

## Build Order (sketch, not a plan)

The actual implementation plan is the next step. Rough shape of what gets built first:

1. Bevy + bevy_rapier3d scaffold with a hand-authored scene and a capsule character that can walk with arrow keys. Proves the rendering + physics + input stack.
2. Character with jointed arms + IK solver + motor FSM. Can be commanded via keyboard to `walk_to`, `grab`, `drop`.
3. `LlmProvider` trait + Ollama impl. Single scripted prompt that returns an action each time you press a key.
4. Perception builder. Takes current world state, emits the prompt string. Print to console.
5. Wire perception → LLM → action dispatch. One NPC acting autonomously in a hand-authored scene.
6. Second NPC. Speech. Event buffer.
7. Scene generator + loader.
8. User interactions (drag, poke, chat, regen).
9. Debug overlay.
10. Polish: speech bubbles, name tags, spawn effects.
