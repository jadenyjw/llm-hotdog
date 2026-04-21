# Phase 3: Embodied FPV NPC — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Replace Phase 2's semantic actions with embodied low-level control (`walk_forward`, `turn`, `pitch`, `grab`, …) and give Alice a first-person vision camera that streams JPEG frames to Gemma alongside her text prompt. Gemma's native `thinking` trace is captured and shown in the debug overlay.

**Architecture:** Unlock the body's Y rotation so Alice can turn. Add a `HeadPitch` component for head/camera tilt (camera is parented to body, tilts independently). Split the motor FSM into two parallel state machines — `LocomotionState` (Idle/Walking/Turning) and `ArmState` (Empty/Reaching/Gripping/Holding/Placing). A new `vision` module renders an offscreen 512×512 camera to an `Image` asset once per LLM tick, JPEG-encodes it with a crosshair overlay, and feeds it into the Ollama multimodal chat API. The `LlmProvider` trait returns a `ChatOutput { action, thinking }`, and `OllamaProvider` sends `think: true` to pick up Gemma's reasoning.

**Tech Stack:** Rust 2021, bevy 0.18, bevy_rapier3d 0.33. New deps: `image` (JPEG), `base64`. Existing: `reqwest`, `tokio`, `async-trait`, `serde`, `serde_json`, `futures-lite`, `clap`, `thiserror`.

**Source spec:** [docs/superpowers/specs/2026-04-21-embodied-fpv-design.md](../specs/2026-04-21-embodied-fpv-design.md).

**Prerequisite:** Ollama running at `localhost:11434` with `gemma4:e4b` pulled (vision + thinking capabilities verified via `curl http://localhost:11434/api/show -d '{"model":"gemma4:e4b"}'`).

**Note on TDD scope:** Pure functions (direction math, progress tracking, FSM transitions, crosshair overlay, JPEG encode) get real unit tests. Async + ECS systems are verified by running the binary (manual mode first, then autonomous with Ollama live).

---

## File Structure

**New files:**
```
src/
  vision/
    mod.rs          — pub mod camera, capture, encode;
    camera.rs       — FpvCamera component + spawn + head-pitch tracking system
    capture.rs      — CaptureRequested/CapturedFrame resources + capture system
    encode.rs       — encode_jpeg + overlay_crosshair (pure)
  npc/
    embodied_math.rs  — head_forward, shoulder_world, clamp_head_pitch, walk_progress, turn_progress (pure)
    locomotion_fsm.rs — pure transition fn for LocomotionState
    arm_fsm.rs        — pure transition fn for ArmState
tests/
  embodied_math_test.rs
  locomotion_fsm_test.rs
  arm_fsm_test.rs
  crosshair_test.rs
  jpeg_encode_test.rs
```

**Modified files:**
- `Cargo.toml` — add `image`, `base64`
- `src/lib.rs` — expose `vision`
- `src/main.rs` — new system registration, WASDQZEF manual controls, remove mouse handler registration
- `src/cli.rs` — default `think_interval_secs` 3.0 → 7.0
- `src/npc/mod.rs` — expose `embodied_math`, `locomotion_fsm`, `arm_fsm`; remove `motor_fsm`, `steering`
- `src/npc/components.rs` — new `LocomotionState`, `ArmState`, `ActionProgress`, `HeadPitch`; new `Intent` enum; retire old `MotorState`, old `Intent` variants
- `src/npc/actions.rs` — rewrite `NpcAction` enum + schema + dispatch
- `src/npc/motor.rs` — full rewrite for facing-relative motion + two FSMs
- `src/npc/brain.rs` — request vision capture, pass JPEG to chat, store `last_thinking`; drop old `EntitySnapshot`-based snapshotting
- `src/npc/perception.rs` — strip to identity + state + events
- `src/llm/provider.rs` — `ChatOutput` struct; trait takes `Option<&[u8]>` image
- `src/llm/ollama.rs` — send `think: true`, include base64 image in `messages[*].images`, extract `thinking` field
- `src/ui/debug_overlay.rs` — show `last_thinking`, add `T` keybind for expanded view
- `src/ui/keyboard_harness.rs` — remove mouse handlers; add WASDQZEF embodied controls
- `src/physics/character.rs` — `LockedAxes::ROTATION_LOCKED_X | ROTATION_LOCKED_Z`; attach new components (HeadPitch, LocomotionState, ArmState, ActionProgress)
- `src/physics/arm_motor.rs` — shoulder position uses body rotation; hand target uses head-forward

**Deleted files:**
- `src/npc/motor_fsm.rs` — replaced by `locomotion_fsm` + `arm_fsm`
- `src/npc/steering.rs` — no longer used (embodied walk uses direct velocity, not seek)
- `tests/fsm_test.rs` — tests the old single MotorState FSM; replaced by locomotion_fsm_test + arm_fsm_test
- `tests/steering_test.rs` — tests the deleted `seek` function
- `tests/entity_lookup_test.rs` — tests `find_entity_by_name` which is no longer needed (grab has no target)
- `tests/perception_test.rs` — tests the stripped-out `select_salient` / `describe_relative_xz` / `build_prompt` format

---

## Task 1: Add image + base64 Cargo dependencies

**Files:**
- Modify: `Cargo.toml`

- [ ] **Step 1: Append to `[dependencies]` in Cargo.toml**

Add these two lines to the existing `[dependencies]` section (after `thiserror = "1"`):

```toml
# Image encoding for vision capture
image = { version = "0.25", default-features = false, features = ["jpeg"] }
base64 = "0.22"
```

- [ ] **Step 2: Verify build**

Run: `cargo build`
Expected: dependencies fetched and compilation succeeds. No errors or new warnings beyond the pre-existing `unreachable_patterns` in `motor_fsm.rs`.

- [ ] **Step 3: Commit**

```bash
git add Cargo.toml
git commit -m "chore: add image and base64 for vision capture"
```

---

## Task 2: Pure embodied math helpers (TDD)

**Files:**
- Create: `src/npc/embodied_math.rs`
- Modify: `src/npc/mod.rs`
- Create: `tests/embodied_math_test.rs`

All five pure helpers live in one small module so they're easy to read and test together. No Bevy ECS dependencies — only `bevy::math::{Quat, Vec3}`.

- [ ] **Step 1: Write failing tests**

Create `tests/embodied_math_test.rs`:

```rust
use bevy::math::{Quat, Vec3};
use std::f32::consts::FRAC_PI_2;

use npc_sandbox::npc::embodied_math::{
    clamp_head_pitch, head_forward, shoulder_world, turn_progress, walk_progress,
};

fn approx(a: Vec3, b: Vec3) -> bool {
    (a - b).length() < 1e-4
}

#[test]
fn head_forward_zero_rotation_points_negative_z() {
    let fwd = head_forward(Quat::IDENTITY, 0.0);
    assert!(approx(fwd, Vec3::NEG_Z));
}

#[test]
fn head_forward_body_rotated_90_right_points_negative_x() {
    // Body yawed -90° around Y (turn right) → forward becomes world -X.
    let body = Quat::from_rotation_y(-FRAC_PI_2);
    let fwd = head_forward(body, 0.0);
    assert!(approx(fwd, Vec3::NEG_X));
}

#[test]
fn head_forward_pitched_down_tilts_y_negative() {
    let fwd = head_forward(Quat::IDENTITY, -FRAC_PI_2);
    // Looking straight down: forward becomes world -Y.
    assert!((fwd - Vec3::NEG_Y).length() < 1e-3);
}

#[test]
fn shoulder_world_zero_rotation_is_local_offset() {
    let body_pos = Vec3::ZERO;
    let shoulder = shoulder_world(body_pos, Quat::IDENTITY);
    assert!(approx(shoulder, Vec3::new(0.35, 0.4, 0.0)));
}

#[test]
fn shoulder_world_body_rotated_90_right_swings_shoulder_to_negative_z() {
    // Yaw -90°: local +X becomes world -Z. So right shoulder (local +0.35 X) moves to -0.35 Z.
    let body = Quat::from_rotation_y(-FRAC_PI_2);
    let shoulder = shoulder_world(Vec3::ZERO, body);
    assert!(approx(shoulder, Vec3::new(0.0, 0.4, -0.35)));
}

#[test]
fn clamp_head_pitch_stays_inside_limits() {
    let limit = 60.0_f32.to_radians();
    assert_eq!(clamp_head_pitch(0.0, 30.0_f32.to_radians(), limit), 30.0_f32.to_radians());
    assert_eq!(clamp_head_pitch(0.0, -30.0_f32.to_radians(), limit), -30.0_f32.to_radians());
}

#[test]
fn clamp_head_pitch_saturates_at_limits() {
    let limit = 60.0_f32.to_radians();
    assert_eq!(clamp_head_pitch(0.5, 10.0_f32.to_radians(), limit), limit);
    assert_eq!(clamp_head_pitch(-0.5, -10.0_f32.to_radians(), limit), -limit);
}

#[test]
fn walk_progress_forward_traveled_is_projection() {
    let start = Vec3::ZERO;
    let current = Vec3::new(0.0, 0.0, -0.75); // moved -0.75 along Z
    let forward = Vec3::NEG_Z;
    let (traveled, done) = walk_progress(start, current, 1.0, forward);
    assert!((traveled - 0.75).abs() < 1e-4);
    assert!(!done);
}

#[test]
fn walk_progress_backward_negative_target_done_when_reached() {
    let start = Vec3::ZERO;
    let current = Vec3::new(0.0, 0.0, 0.6); // moved backward
    let forward = Vec3::NEG_Z;
    let (traveled, done) = walk_progress(start, current, -0.5, forward);
    // Backward signed target: traveled is in signed-forward direction (negative here).
    // Magnitude of traveled in the signed-target direction should be 0.6.
    assert!((traveled - 0.6).abs() < 1e-4);
    assert!(done);
}

#[test]
fn walk_progress_perpendicular_drift_does_not_count() {
    let start = Vec3::ZERO;
    let current = Vec3::new(1.0, 0.0, 0.0); // drifted sideways, not along forward
    let forward = Vec3::NEG_Z;
    let (traveled, done) = walk_progress(start, current, 1.0, forward);
    assert!(traveled.abs() < 1e-4);
    assert!(!done);
}

#[test]
fn turn_progress_zero_delta_not_done() {
    let (turned, done) = turn_progress(0.0, 0.0, 90.0);
    assert!(turned.abs() < 1e-4);
    assert!(!done);
}

#[test]
fn turn_progress_positive_target_tracks_right_turn() {
    // Yaw in radians; +right == -Y rotation in Bevy convention, so positive-degree target
    // means yaw has DECREASED from start.
    let start = 0.0;
    let current = -FRAC_PI_2; // yawed 90° right
    let (turned, done) = turn_progress(start, current, 90.0);
    assert!((turned - 90.0).abs() < 1e-2);
    assert!(done);
}

#[test]
fn turn_progress_wraps_around_pi() {
    // Start near +π, end just past -π — a small real rotation across the wrap boundary.
    let start = std::f32::consts::PI - 0.1;
    let current = -std::f32::consts::PI + 0.1;
    let (turned, _done) = turn_progress(start, current, 15.0);
    // Real rotation is ~0.2 rad ≈ 11.5°, right direction (yaw decreased).
    assert!(turned < 20.0 && turned > 8.0);
}
```

- [ ] **Step 2: Verify tests fail**

Run: `cargo test --test embodied_math_test`
Expected: compile error (`npc_sandbox::npc::embodied_math` missing).

- [ ] **Step 3: Create the module**

Create `src/npc/embodied_math.rs`:

```rust
use bevy::math::{Quat, Vec3};

/// World-space direction the head is looking, combining body yaw and head pitch.
/// Body convention: local -Z is forward, local +X is right, local +Y is up.
pub fn head_forward(body_rotation: Quat, head_pitch_radians: f32) -> Vec3 {
    let pitch = Quat::from_rotation_x(head_pitch_radians);
    body_rotation * pitch * Vec3::NEG_Z
}

/// World position of the right shoulder given the body's position and rotation.
/// Shoulder offset is `(0.35, 0.4, 0.0)` in body-local space.
pub fn shoulder_world(body_translation: Vec3, body_rotation: Quat) -> Vec3 {
    body_translation + body_rotation * Vec3::new(0.35, 0.4, 0.0)
}

/// Apply a pitch delta to the current head pitch, clamped to ±limit. All in radians.
pub fn clamp_head_pitch(current: f32, delta: f32, limit: f32) -> f32 {
    (current + delta).clamp(-limit, limit)
}

/// Progress of a walk action.
/// Returns `(traveled_magnitude, done)`. `traveled_magnitude` is the unsigned distance
/// traveled along `sign(target_meters) * forward`. `done` is true when magnitude >= |target_meters|.
pub fn walk_progress(
    start: Vec3,
    current: Vec3,
    target_meters: f32,
    forward: Vec3,
) -> (f32, bool) {
    let signed_dir = forward * target_meters.signum();
    let delta = current - start;
    let traveled = delta.dot(signed_dir).max(0.0);
    let done = traveled >= target_meters.abs();
    (traveled, done)
}

/// Progress of a turn action.
/// Returns `(degrees_turned, done)`. Handles wraparound at ±π correctly.
/// Convention: positive `target_degrees` means a right turn (yaw decreases).
pub fn turn_progress(
    start_yaw: f32,
    current_yaw: f32,
    target_degrees: f32,
) -> (f32, bool) {
    let mut delta = start_yaw - current_yaw;
    // Normalize to [-π, π] so wraparound doesn't lie about how far we've turned.
    while delta > std::f32::consts::PI { delta -= 2.0 * std::f32::consts::PI; }
    while delta < -std::f32::consts::PI { delta += 2.0 * std::f32::consts::PI; }
    // Signed direction: positive-degrees target means yaw decreasing (right turn).
    let signed_delta_deg = delta.to_degrees() * target_degrees.signum();
    let turned = signed_delta_deg.max(0.0);
    let done = turned >= target_degrees.abs();
    (turned, done)
}
```

- [ ] **Step 4: Expose the module**

Modify `src/npc/mod.rs`. Current content:
```rust
pub mod actions;
pub mod brain;
pub mod components;
pub mod ik;
pub mod motor;
pub mod motor_fsm;
pub mod perception;
pub mod steering;
```

Add `pub mod embodied_math;` in alphabetical order (between `components` and `ik`):
```rust
pub mod actions;
pub mod brain;
pub mod components;
pub mod embodied_math;
pub mod ik;
pub mod motor;
pub mod motor_fsm;
pub mod perception;
pub mod steering;
```

- [ ] **Step 5: Verify tests pass**

Run: `cargo test --test embodied_math_test`
Expected: 12 passed, 0 failed.

- [ ] **Step 6: Commit**

```bash
git add src/npc/embodied_math.rs src/npc/mod.rs tests/embodied_math_test.rs
git commit -m "feat: pure embodied math helpers (TDD)"
```

---

## Task 3: Unlock Y rotation + HeadPitch component

**Files:**
- Modify: `src/npc/components.rs`
- Modify: `src/physics/character.rs`

- [ ] **Step 1: Add `HeadPitch` component and `max_turn_rate` field**

In `src/npc/components.rs`, update the `Character` struct:

```rust
#[derive(Component)]
pub struct Character {
    pub name: String,
    pub max_speed: f32,
    pub max_turn_rate: f32,  // radians per second
}
```

Then append a new `HeadPitch` component below `Character`:

```rust
/// Head pitch in radians. Positive = looking up. Clamped to ±π/3 at the system level.
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct HeadPitch(pub f32);
```

- [ ] **Step 2: Unlock Y rotation and update character spawn**

In `src/physics/character.rs`:

1. Add `HeadPitch` to the imports:
```rust
use crate::npc::components::{
    ArmLink, ArmSegment, ArmSide, ArmTarget, Character, EventBuffer, GrabRig, HeadPitch, HeldObject, Intent, MotorState, Named,
};
```

2. Change the `LockedAxes::ROTATION_LOCKED,` line in the body spawn tuple to:
```rust
LockedAxes::ROTATION_LOCKED_X | LockedAxes::ROTATION_LOCKED_Z,
```

3. Change the `Character { ... }` literal to include `max_turn_rate`:
```rust
Character {
    name: name.to_string(),
    max_speed: 2.5,
    max_turn_rate: 120.0_f32.to_radians(),
},
```

4. Add `HeadPitch::default()` to the `.insert(...)` call (next to `EventBuffer::default()`):
```rust
        .insert((EventBuffer::default(), HeadPitch::default()))
        .id();
```

- [ ] **Step 3: Verify build**

Run: `cargo build`
Expected: compiles. Existing tests still pass: `cargo test` shows 41 tests passing (one warning about `motor_fsm` unreachable pattern is fine and pre-existing).

- [ ] **Step 4: Commit**

```bash
git add src/npc/components.rs src/physics/character.rs
git commit -m "feat: unlock Y rotation, add HeadPitch + max_turn_rate"
```

---

## Task 4: New Intent + NpcAction enums and schema (round-trip tested)

**Files:**
- Modify: `src/npc/components.rs`
- Modify: `src/npc/actions.rs`

This task introduces the new type vocabulary. Consumers get fixed in later tasks; this task leaves some code unreachable (old match arms) that we clean up in Task 5.

- [ ] **Step 1: Replace the `Intent` enum**

In `src/npc/components.rs`, replace the existing `Intent` enum + `impl Default` with:

```rust
/// Low-level embodied intent. One at a time per character; dispatched from NpcAction.
#[derive(Component, Clone, Debug, Default)]
pub enum Intent {
    #[default]
    Idle,
    WalkForward { meters: f32 },
    Turn { degrees: f32 },
    Pitch { degrees: f32 },
    Grab,
    Drop,
    Place,
    RotateHeld { degrees: f32 },
}
```

- [ ] **Step 2: Replace `NpcAction`, schema, and round-trip tests**

Open `src/npc/actions.rs`. Replace its ENTIRE contents with:

```rust
use bevy::math::Vec3;
use bevy::prelude::Entity;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::npc::components::Intent;

const MAX_WALK_METERS: f32 = 3.0;
const MAX_TURN_DEGREES: f32 = 180.0;
const MAX_PITCH_DEGREES: f32 = 60.0;
const MAX_ROTATE_HELD_DEGREES: f32 = 180.0;

/// Action the LLM returns each tick. Serde-tagged on the `action` field with snake_case.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum NpcAction {
    WalkForward { meters: f32 },
    Turn { degrees: f32 },
    Pitch { degrees: f32 },
    Grab,
    Drop,
    Place,
    RotateHeld { degrees: f32 },
    Wait,
}

/// JSON schema used in Ollama's `format` field to constrain output.
pub fn npc_action_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "action": {
                "type": "string",
                "enum": ["walk_forward","turn","pitch","grab","drop","place","rotate_held","wait"]
            },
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
    })
}

/// Translate a chosen NpcAction into an Intent with out-of-range values clamped.
/// Returns a short textual summary for the event buffer.
pub fn dispatch_action(action: &NpcAction, intent: &mut Intent) -> String {
    match action {
        NpcAction::WalkForward { meters } => {
            let m = meters.clamp(-MAX_WALK_METERS, MAX_WALK_METERS);
            *intent = Intent::WalkForward { meters: m };
            format!("walking forward {:.2}m", m)
        }
        NpcAction::Turn { degrees } => {
            let d = degrees.clamp(-MAX_TURN_DEGREES, MAX_TURN_DEGREES);
            *intent = Intent::Turn { degrees: d };
            format!("turning {:.0}°", d)
        }
        NpcAction::Pitch { degrees } => {
            let d = degrees.clamp(-MAX_PITCH_DEGREES, MAX_PITCH_DEGREES);
            *intent = Intent::Pitch { degrees: d };
            format!("pitch {:.0}°", d)
        }
        NpcAction::Grab => {
            *intent = Intent::Grab;
            "grabbing".into()
        }
        NpcAction::Drop => {
            *intent = Intent::Drop;
            "dropping".into()
        }
        NpcAction::Place => {
            *intent = Intent::Place;
            "placing".into()
        }
        NpcAction::RotateHeld { degrees } => {
            let d = degrees.clamp(-MAX_ROTATE_HELD_DEGREES, MAX_ROTATE_HELD_DEGREES);
            *intent = Intent::RotateHeld { degrees: d };
            format!("rotating held {:.0}°", d)
        }
        NpcAction::Wait => {
            *intent = Intent::Idle;
            "waiting".into()
        }
    }
}

// Retain the tiny pure helper used by the old grab-by-name flow; it's harmless and
// some downstream code may still touch it during the migration. We'll evaluate
// removing it in the cleanup task.
#[allow(dead_code)]
pub fn find_entity_by_name(pairs: &[(Entity, &str)], name: &str) -> Option<Entity> {
    pairs.iter().find(|(_, n)| *n == name).map(|(e, _)| *e)
}

// Silence the unused import warning for Vec3 (kept for a potential re-add in Phase 4).
const _UNUSED_VEC3: fn() -> Vec3 = || Vec3::ZERO;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_walk_forward() {
        let a = NpcAction::WalkForward { meters: 1.5 };
        let s = serde_json::to_string(&a).unwrap();
        assert_eq!(s, r#"{"action":"walk_forward","meters":1.5}"#);
        assert_eq!(serde_json::from_str::<NpcAction>(&s).unwrap(), a);
    }

    #[test]
    fn roundtrip_turn() {
        let a = NpcAction::Turn { degrees: -45.0 };
        let s = serde_json::to_string(&a).unwrap();
        assert_eq!(s, r#"{"action":"turn","degrees":-45.0}"#);
        assert_eq!(serde_json::from_str::<NpcAction>(&s).unwrap(), a);
    }

    #[test]
    fn roundtrip_pitch() {
        let a = NpcAction::Pitch { degrees: 15.0 };
        let s = serde_json::to_string(&a).unwrap();
        assert_eq!(serde_json::from_str::<NpcAction>(&s).unwrap(), a);
        assert!(s.contains(r#""action":"pitch""#));
    }

    #[test]
    fn roundtrip_grab_drop_place_wait() {
        for a in [NpcAction::Grab, NpcAction::Drop, NpcAction::Place, NpcAction::Wait] {
            let s = serde_json::to_string(&a).unwrap();
            let back: NpcAction = serde_json::from_str(&s).unwrap();
            assert_eq!(a, back);
        }
    }

    #[test]
    fn roundtrip_rotate_held() {
        let a = NpcAction::RotateHeld { degrees: 90.0 };
        let s = serde_json::to_string(&a).unwrap();
        assert_eq!(s, r#"{"action":"rotate_held","degrees":90.0}"#);
        assert_eq!(serde_json::from_str::<NpcAction>(&s).unwrap(), a);
    }

    #[test]
    fn schema_lists_all_eight_actions() {
        let schema = npc_action_schema();
        let variants = &schema["properties"]["action"]["enum"];
        let names = ["walk_forward","turn","pitch","grab","drop","place","rotate_held","wait"];
        for name in names {
            assert!(variants.as_array().unwrap().iter().any(|v| v == name), "missing {}", name);
        }
    }

    #[test]
    fn dispatch_clamps_walk_forward() {
        let mut intent = Intent::Idle;
        dispatch_action(&NpcAction::WalkForward { meters: 100.0 }, &mut intent);
        match intent {
            Intent::WalkForward { meters } => assert!((meters - 3.0).abs() < 1e-4),
            _ => panic!("expected WalkForward"),
        }
    }

    #[test]
    fn dispatch_wait_sets_idle() {
        let mut intent = Intent::Grab;
        dispatch_action(&NpcAction::Wait, &mut intent);
        assert!(matches!(intent, Intent::Idle));
    }

    #[test]
    fn dispatch_grab_sets_grab_intent() {
        let mut intent = Intent::Idle;
        dispatch_action(&NpcAction::Grab, &mut intent);
        assert!(matches!(intent, Intent::Grab));
    }
}
```

- [ ] **Step 3: Verify actions tests compile (everything else will still break)**

Run: `cargo test --lib actions 2>&1 | tail -20`

At this point `cargo build` will NOT yet succeed — `motor.rs`, `keyboard_harness.rs`, `brain.rs`, etc. still reference the old `Intent::WalkTo { target, stop_within }` etc. We fix those in the next few tasks. That's OK; we commit the new types and keep moving.

But the **lib actions tests** compile in isolation? Actually because the crate is a unit, if `motor.rs` is broken the lib won't build and the tests can't run. So this step is "skip until the crate builds again."

Skip running tests for now. Proceed to Step 4.

- [ ] **Step 4: Commit (broken build — acknowledged)**

```bash
git add src/npc/components.rs src/npc/actions.rs
git commit -m "feat: new Intent + NpcAction + schema (build will fail until consumers migrate)"
```

---

## Task 5: Migrate motor.rs + keyboard_harness + brain.rs to new Intent (stubbed)

**Files:**
- Modify: `src/npc/motor.rs`
- Modify: `src/ui/keyboard_harness.rs`
- Modify: `src/npc/brain.rs`
- Modify: `src/main.rs`

Goal: restore the build. Systems compile against the new `Intent` enum but have STUB implementations for the new variants — they just consume the intent and set it back to `Idle`. Real behavior comes in Tasks 7–12.

- [ ] **Step 1: Stub `motor.rs`**

Replace the ENTIRE contents of `src/npc/motor.rs` with:

```rust
// Motor system — stubbed during migration. Real embodied behavior lands in Tasks 7-12.
use bevy::prelude::*;
use bevy_rapier3d::prelude::*;

use crate::npc::components::{ArmTarget, Character, EventBuffer, GrabRig, HeldObject, Intent, MotorState};

/// Stub: accept any Intent, consume it, reset to Idle. Does not move Alice.
/// This compiles against the new Intent variants so the crate builds while we
/// incrementally add the real behavior in later tasks.
pub fn motor_system(
    mut chars: Query<(
        &Character,
        &mut Intent,
        &mut MotorState,
        &mut Velocity,
        &mut ArmTarget,
        &mut HeldObject,
        &GrabRig,
        &mut EventBuffer,
    )>,
) {
    for (_ch, mut intent, mut state, _vel, mut arm_target, _held, _rig, _events) in chars.iter_mut() {
        if !matches!(*intent, Intent::Idle) {
            // Consume the intent; the real implementation will do actual physics.
            *intent = Intent::Idle;
        }
        *state = MotorState::Idle;
        arm_target.hand_target = None;
    }
}
```

- [ ] **Step 2: Stub `keyboard_harness.rs`**

Replace the ENTIRE contents of `src/ui/keyboard_harness.rs` with:

```rust
// Keyboard harness — mouse handlers removed in Phase 3. WASDQZEF embodied controls
// land in Task 22. For now, only arrow keys drive velocity directly for quick checks.

use bevy::prelude::*;
use bevy_rapier3d::prelude::*;

use crate::npc::components::Character;

pub fn arrow_keys_drive_character(
    keys: Res<ButtonInput<KeyCode>>,
    mut q: Query<(&Character, &mut Velocity)>,
) {
    let mut dir = Vec3::ZERO;
    if keys.pressed(KeyCode::ArrowUp) { dir.z -= 1.0; }
    if keys.pressed(KeyCode::ArrowDown) { dir.z += 1.0; }
    if keys.pressed(KeyCode::ArrowLeft) { dir.x -= 1.0; }
    if keys.pressed(KeyCode::ArrowRight) { dir.x += 1.0; }
    let dir = dir.normalize_or_zero();

    for (ch, mut vel) in q.iter_mut() {
        vel.linvel.x = dir.x * ch.max_speed;
        vel.linvel.z = dir.z * ch.max_speed;
    }
}
```

- [ ] **Step 3: Fix `brain.rs` dispatch call site**

In `src/npc/brain.rs`, change the `dispatch_action(...)` call and the following block. Find this block (around line 179):

```rust
                match dispatch_action(&action, &name_slice, &position_pairs, &mut intent) {
                    Ok(summary) => {
                        events.push(EventKind::ActionStarted(summary));
                        brain.last_action_summary = Some(event_text_for_action(&action));
                    }
                    Err(reason) => {
                        events.push(EventKind::ActionFailed(reason.clone()));
                        brain.last_action_summary = Some(format!("failed: {}", reason));
                        *intent = Intent::Idle;
                    }
                }
```

Replace with:

```rust
                let summary = dispatch_action(&action, &mut intent);
                events.push(EventKind::ActionStarted(summary));
                brain.last_action_summary = Some(event_text_for_action(&action));
```

Then also update `event_text_for_action` (around line 138). Replace the whole function with:

```rust
pub fn event_text_for_action(a: &NpcAction) -> String {
    match a {
        NpcAction::WalkForward { meters } => format!("decided: walk_forward {:.2}m", meters),
        NpcAction::Turn { degrees }       => format!("decided: turn {:.0}°", degrees),
        NpcAction::Pitch { degrees }      => format!("decided: pitch {:.0}°", degrees),
        NpcAction::Grab                   => "decided: grab".into(),
        NpcAction::Drop                   => "decided: drop".into(),
        NpcAction::Place                  => "decided: place".into(),
        NpcAction::RotateHeld { degrees } => format!("decided: rotate_held {:.0}°", degrees),
        NpcAction::Wait                   => "decided: wait".into(),
    }
}
```

Then delete the `name_pairs` and `position_pairs` snapshots (they're no longer needed) and drop the `named_q` query parameter from `brain_poll_system`. New signature:

```rust
pub fn brain_poll_system(
    mut commands: Commands,
    mut chars: Query<(Entity, &mut Brain, &mut Intent, &mut EventBuffer, &mut PendingLlmCall), With<Character>>,
) {
    for (entity, mut brain, mut intent, mut events, mut task) in chars.iter_mut() {
        let Some(outcome) = future::block_on(future::poll_once(&mut task.0)) else { continue; };

        brain.pending = false;
        commands.entity(entity).remove::<PendingLlmCall>();

        match outcome.result {
            Ok(action) => {
                let summary = dispatch_action(&action, &mut intent);
                events.push(EventKind::ActionStarted(summary));
                brain.last_action_summary = Some(event_text_for_action(&action));
            }
            Err(e) => {
                let reason = format!("llm error: {}", e);
                events.push(EventKind::ActionFailed(reason.clone()));
                brain.last_action_summary = Some(reason);
                *intent = Intent::Idle;
            }
        }
    }
}
```

The scheduler still uses `perception::build_prompt` with the existing `EntitySnapshot` / `NpcPerception` types — we'll strip those in Task 19, not now.

- [ ] **Step 4: Remove mouse/drop-key system registrations from `main.rs`**

In `src/main.rs`, the `.add_systems(Update, (...))` tuple currently includes:

```rust
ui::keyboard_harness::arrow_keys_drive_character,
ui::keyboard_harness::left_click_sets_walk_intent,
ui::keyboard_harness::right_click_sets_grab_intent,
ui::keyboard_harness::q_issues_drop,
```

Remove the three lines referencing `left_click_...`, `right_click_...`, and `q_issues_drop`. Keep `arrow_keys_drive_character`. The tuple should now be:

```rust
.add_systems(Update, (
    ui::camera::orbit_camera_system,
    ui::keyboard_harness::arrow_keys_drive_character,
    npc::motor::motor_system,
    physics::arm_motor::arm_motor_system,
    brain_schedule_system,
    brain_poll_system,
    ui::debug_overlay::update_overlay,
))
```

- [ ] **Step 5: Verify build and tests**

Run: `cargo build && cargo test`
Expected: compiles. Tests: 8 action tests (new), 12 embodied_math tests, 7 fsm tests, 3 ik tests, 4 steering tests, 15 perception tests, 4 entity_lookup tests = 53 passing. (Some of those existing tests will be deleted in Task 20.)

- [ ] **Step 6: Commit**

```bash
git add src/npc/motor.rs src/ui/keyboard_harness.rs src/npc/brain.rs src/main.rs
git commit -m "fix: restore build — stub motor + kbd + brain for new Intent"
```

---

## Task 6: LocomotionState, ArmState, ActionProgress components

**Files:**
- Modify: `src/npc/components.rs`
- Modify: `src/physics/character.rs`

- [ ] **Step 1: Add new state components**

Append to `src/npc/components.rs`:

```rust
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum LocomotionState {
    #[default]
    Idle,
    Walking,
    Turning,
}

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ArmState {
    #[default]
    Empty,
    Reaching,
    Gripping,
    Holding,
    Placing,
}

/// Per-action scratch state: start conditions + timers. Reset when entering a new state.
#[derive(Component, Clone, Debug, Default)]
pub struct ActionProgress {
    pub walk_start: Option<bevy::math::Vec3>,
    pub walk_target_meters: f32,
    pub walk_blocked_for: f32,
    pub turn_start_yaw: Option<f32>,
    pub turn_target_degrees: f32,
    pub reach_elapsed: f32,
    pub place_elapsed: f32,
}
```

`MotorState` stays defined for now (Task 5's stub references it); we remove it in Task 20's cleanup.

- [ ] **Step 2: Attach new components to the character spawn**

In `src/physics/character.rs`, add `LocomotionState, ArmState, ActionProgress` to the imports:

```rust
use crate::npc::components::{
    ActionProgress, ArmLink, ArmSegment, ArmSide, ArmState, ArmTarget, Character, EventBuffer,
    GrabRig, HeadPitch, HeldObject, Intent, LocomotionState, MotorState, Named,
};
```

Change the post-spawn `.insert(...)` call (at the end of the body spawn) to attach the new three:

```rust
        .insert((
            EventBuffer::default(),
            HeadPitch::default(),
            LocomotionState::default(),
            ArmState::default(),
            ActionProgress::default(),
        ))
        .id();
```

- [ ] **Step 3: Verify build**

Run: `cargo build && cargo test`
Expected: compiles. Same test count as before.

- [ ] **Step 4: Commit**

```bash
git add src/npc/components.rs src/physics/character.rs
git commit -m "feat: LocomotionState, ArmState, ActionProgress components"
```

---

## Task 7: Locomotion FSM (pure, TDD)

**Files:**
- Create: `src/npc/locomotion_fsm.rs`
- Modify: `src/npc/mod.rs`
- Create: `tests/locomotion_fsm_test.rs`

- [ ] **Step 1: Write failing tests**

Create `tests/locomotion_fsm_test.rs`:

```rust
use npc_sandbox::npc::components::{Intent, LocomotionState};
use npc_sandbox::npc::locomotion_fsm::{transition_locomotion, LocomotionInput};

fn input(intent: Intent, walk_done: bool, turn_done: bool, blocked: bool) -> LocomotionInput {
    LocomotionInput { intent, walk_done, turn_done, blocked_too_long: blocked }
}

#[test]
fn idle_with_walk_forward_enters_walking() {
    let s = transition_locomotion(
        LocomotionState::Idle,
        &input(Intent::WalkForward { meters: 1.0 }, false, false, false),
    );
    assert_eq!(s, LocomotionState::Walking);
}

#[test]
fn idle_with_turn_enters_turning() {
    let s = transition_locomotion(
        LocomotionState::Idle,
        &input(Intent::Turn { degrees: 90.0 }, false, false, false),
    );
    assert_eq!(s, LocomotionState::Turning);
}

#[test]
fn walking_done_returns_to_idle() {
    let s = transition_locomotion(
        LocomotionState::Walking,
        &input(Intent::WalkForward { meters: 1.0 }, true, false, false),
    );
    assert_eq!(s, LocomotionState::Idle);
}

#[test]
fn walking_blocked_returns_to_idle() {
    let s = transition_locomotion(
        LocomotionState::Walking,
        &input(Intent::WalkForward { meters: 1.0 }, false, false, true),
    );
    assert_eq!(s, LocomotionState::Idle);
}

#[test]
fn walking_with_new_turn_intent_flips_to_turning() {
    let s = transition_locomotion(
        LocomotionState::Walking,
        &input(Intent::Turn { degrees: 45.0 }, false, false, false),
    );
    assert_eq!(s, LocomotionState::Turning);
}

#[test]
fn turning_done_returns_to_idle() {
    let s = transition_locomotion(
        LocomotionState::Turning,
        &input(Intent::Turn { degrees: 45.0 }, false, true, false),
    );
    assert_eq!(s, LocomotionState::Idle);
}

#[test]
fn arm_only_intents_do_not_affect_locomotion_in_idle() {
    for intent in [Intent::Grab, Intent::Drop, Intent::Place, Intent::Idle] {
        let s = transition_locomotion(
            LocomotionState::Idle,
            &input(intent, false, false, false),
        );
        assert_eq!(s, LocomotionState::Idle);
    }
}

#[test]
fn arm_only_intents_keep_walking_until_done() {
    let s = transition_locomotion(
        LocomotionState::Walking,
        &input(Intent::Grab, false, false, false),
    );
    assert_eq!(s, LocomotionState::Walking);
}
```

- [ ] **Step 2: Verify failure**

Run: `cargo test --test locomotion_fsm_test`
Expected: compile error (module missing).

- [ ] **Step 3: Implement**

Create `src/npc/locomotion_fsm.rs`:

```rust
use crate::npc::components::{Intent, LocomotionState};

/// Per-frame input to the locomotion transition.
pub struct LocomotionInput {
    pub intent: Intent,
    pub walk_done: bool,      // traveled >= |target| for the current walk_forward
    pub turn_done: bool,      // rotated >= |target| for the current turn
    pub blocked_too_long: bool, // walk progress has been < 0.05m for > 3s
}

/// Pure transition. `Intent` decides which locomotion action is desired;
/// progress flags decide when we're done. Arm-only intents leave locomotion alone.
pub fn transition_locomotion(
    state: LocomotionState,
    input: &LocomotionInput,
) -> LocomotionState {
    use Intent as I;
    use LocomotionState as S;
    match (&state, &input.intent) {
        // Transitions to Walking
        (S::Idle, I::WalkForward { .. }) => S::Walking,
        (S::Turning, I::WalkForward { .. }) => S::Walking,
        // Transitions to Turning
        (S::Idle, I::Turn { .. }) => S::Turning,
        (S::Walking, I::Turn { .. }) => S::Turning,
        // Walking completion
        (S::Walking, I::WalkForward { .. }) if input.walk_done || input.blocked_too_long => S::Idle,
        (S::Walking, I::WalkForward { .. }) => S::Walking,
        // Turning completion
        (S::Turning, I::Turn { .. }) if input.turn_done => S::Idle,
        (S::Turning, I::Turn { .. }) => S::Turning,
        // Arm-only / Idle intent: keep current motion or drop to Idle when no matching intent
        (S::Walking, _) => S::Walking,   // keep walking if no new locomotion intent
        (S::Turning, _) => S::Turning,   // keep turning if no new locomotion intent
        (S::Idle, _) => S::Idle,
    }
}
```

- [ ] **Step 4: Expose**

Modify `src/npc/mod.rs` — add `pub mod locomotion_fsm;` in alphabetical order (after `ik`).

- [ ] **Step 5: Verify tests pass**

Run: `cargo test --test locomotion_fsm_test`
Expected: 8 passed.

- [ ] **Step 6: Commit**

```bash
git add src/npc/locomotion_fsm.rs src/npc/mod.rs tests/locomotion_fsm_test.rs
git commit -m "feat: locomotion FSM (pure, TDD)"
```

---

## Task 8: Arm FSM (pure, TDD)

**Files:**
- Create: `src/npc/arm_fsm.rs`
- Modify: `src/npc/mod.rs`
- Create: `tests/arm_fsm_test.rs`

- [ ] **Step 1: Write failing tests**

Create `tests/arm_fsm_test.rs`:

```rust
use npc_sandbox::npc::arm_fsm::{transition_arm, ArmInput};
use npc_sandbox::npc::components::{ArmState, Intent};

fn input(intent: Intent, proximity_hit: bool, reach_timeout: bool, place_contact: bool, place_timeout: bool) -> ArmInput {
    ArmInput { intent, proximity_hit, reach_timeout, place_contact, place_timeout }
}

#[test]
fn empty_with_grab_enters_reaching() {
    let s = transition_arm(ArmState::Empty, &input(Intent::Grab, false, false, false, false));
    assert_eq!(s, ArmState::Reaching);
}

#[test]
fn reaching_with_proximity_hit_enters_gripping() {
    let s = transition_arm(ArmState::Reaching, &input(Intent::Grab, true, false, false, false));
    assert_eq!(s, ArmState::Gripping);
}

#[test]
fn reaching_timeout_returns_to_empty() {
    let s = transition_arm(ArmState::Reaching, &input(Intent::Grab, false, true, false, false));
    assert_eq!(s, ArmState::Empty);
}

#[test]
fn gripping_always_advances_to_holding() {
    for intent in [Intent::Idle, Intent::Grab, Intent::WalkForward { meters: 1.0 }] {
        let s = transition_arm(ArmState::Gripping, &input(intent, false, false, false, false));
        assert_eq!(s, ArmState::Holding);
    }
}

#[test]
fn holding_with_drop_empties() {
    let s = transition_arm(ArmState::Holding, &input(Intent::Drop, false, false, false, false));
    assert_eq!(s, ArmState::Empty);
}

#[test]
fn holding_with_place_enters_placing() {
    let s = transition_arm(ArmState::Holding, &input(Intent::Place, false, false, false, false));
    assert_eq!(s, ArmState::Placing);
}

#[test]
fn placing_contact_returns_to_empty() {
    let s = transition_arm(ArmState::Placing, &input(Intent::Place, false, false, true, false));
    assert_eq!(s, ArmState::Empty);
}

#[test]
fn placing_timeout_returns_to_empty() {
    let s = transition_arm(ArmState::Placing, &input(Intent::Place, false, false, false, true));
    assert_eq!(s, ArmState::Empty);
}

#[test]
fn locomotion_intents_do_not_disturb_holding() {
    let s = transition_arm(
        ArmState::Holding,
        &input(Intent::WalkForward { meters: 1.0 }, false, false, false, false),
    );
    assert_eq!(s, ArmState::Holding);
}
```

- [ ] **Step 2: Verify failure**

Run: `cargo test --test arm_fsm_test`
Expected: compile error.

- [ ] **Step 3: Implement**

Create `src/npc/arm_fsm.rs`:

```rust
use crate::npc::components::{ArmState, Intent};

pub struct ArmInput {
    pub intent: Intent,
    pub proximity_hit: bool,   // any grabbable within 0.25m of hand
    pub reach_timeout: bool,   // reach_elapsed >= 1.5s
    pub place_contact: bool,   // held object contacted a collider below
    pub place_timeout: bool,   // place_elapsed >= 3.0s
}

pub fn transition_arm(state: ArmState, input: &ArmInput) -> ArmState {
    use ArmState as S;
    use Intent as I;
    match (&state, &input.intent) {
        // Empty → Reaching on grab intent
        (S::Empty, I::Grab) => S::Reaching,
        (S::Empty, _) => S::Empty,

        // Reaching: check proximity, else timeout, else stay
        (S::Reaching, _) if input.proximity_hit => S::Gripping,
        (S::Reaching, _) if input.reach_timeout => S::Empty,
        (S::Reaching, _) => S::Reaching,

        // Gripping is single-tick: always advance to Holding
        (S::Gripping, _) => S::Holding,

        // Holding: drop / place / keep
        (S::Holding, I::Drop) => S::Empty,
        (S::Holding, I::Place) => S::Placing,
        (S::Holding, _) => S::Holding,

        // Placing: contact or timeout ends it
        (S::Placing, _) if input.place_contact || input.place_timeout => S::Empty,
        (S::Placing, _) => S::Placing,
    }
}
```

- [ ] **Step 4: Expose**

Modify `src/npc/mod.rs` — add `pub mod arm_fsm;` (alphabetical, right after `actions`).

- [ ] **Step 5: Verify tests**

Run: `cargo test --test arm_fsm_test`
Expected: 9 passed.

- [ ] **Step 6: Commit**

```bash
git add src/npc/arm_fsm.rs src/npc/mod.rs tests/arm_fsm_test.rs
git commit -m "feat: arm FSM (pure, TDD)"
```

---

## Task 9: Motor system — real embodied locomotion

**Files:**
- Modify: `src/npc/motor.rs`

- [ ] **Step 1: Replace `motor_system` with the real locomotion implementation**

Replace the ENTIRE contents of `src/npc/motor.rs` with:

```rust
use bevy::prelude::*;
use bevy_rapier3d::prelude::*;

use crate::npc::arm_fsm::{transition_arm, ArmInput};
use crate::npc::components::{
    ActionProgress, ArmState, ArmTarget, Character, EventBuffer, EventKind, GrabRig, HeadPitch,
    HeldObject, Intent, LocomotionState, MotorState, Named,
};
use crate::npc::embodied_math::{head_forward, shoulder_world, walk_progress, turn_progress};
use crate::npc::locomotion_fsm::{transition_locomotion, LocomotionInput};

/// Distance from hand center to target at which a grab locks on.
pub const GRAB_PROXIMITY: f32 = 0.25;
/// Radius around held object within which we check for a collider below during `place`.
pub const PLACE_CONTACT_DISTANCE: f32 = 0.12;
/// Magnitude of downward impulse applied to held object during `place`.
pub const PLACE_DESCEND_SPEED: f32 = 0.6;
/// Reach timeout in seconds.
pub const REACH_TIMEOUT_SECS: f32 = 1.5;
/// Place timeout in seconds.
pub const PLACE_TIMEOUT_SECS: f32 = 3.0;
/// Minimum progress (meters) per second to count as "not blocked" while walking.
pub const WALK_MIN_PROGRESS_PER_SEC: f32 = 0.05;
/// Seconds of < min-progress walking before Walking → Idle with "blocked" failure.
pub const WALK_BLOCKED_TIMEOUT_SECS: f32 = 3.0;

pub fn motor_system(
    time: Res<Time>,
    transforms: Query<&Transform>,
    named_q: Query<(Entity, &Named)>,
    rb_q: Query<&RigidBody>,
    mut chars: Query<(
        Entity,
        &Character,
        &mut Intent,
        &mut LocomotionState,
        &mut ArmState,
        &mut ActionProgress,
        &mut MotorState, // kept around as a bridge for keyboard_harness; reflects LocomotionState
        &Transform,
        &mut Velocity,
        &mut ArmTarget,
        &mut HeldObject,
        &GrabRig,
        &mut EventBuffer,
        &HeadPitch,
    )>,
    mut commands: Commands,
) {
    let dt = time.delta_secs();

    for (
        _entity, ch, mut intent, mut loco_state, mut arm_state, mut progress, mut motor_state,
        tf, mut vel, mut arm_target, mut held, rig, mut events, head_pitch,
    ) in chars.iter_mut()
    {
        // === Instantaneous intents handled first and cleared ===
        // We match on a clone to avoid borrow conflicts when mutating *intent inside arms.
        let current = intent.clone();
        match current {
            Intent::Pitch { .. } => {
                // Applied by pitch_apply_system before us; clear here so FSM doesn't see it.
                *intent = Intent::Idle;
            }
            Intent::RotateHeld { degrees } => {
                if *arm_state == ArmState::Holding {
                    if let Some(held_e) = held.0 {
                        let mut d = degrees;
                        // 45° snap when close to a cardinal.
                        let snap = 45.0_f32;
                        let rem = d.rem_euclid(snap);
                        if rem.abs() < 5.0 { d -= rem; }
                        else if (snap - rem).abs() < 5.0 { d += snap - rem; }
                        commands.entity(held_e).insert(HeldRotationDelta(d.to_radians()));
                    }
                }
                *intent = Intent::Idle;
            }
            _ => {}
        }

        // === Locomotion update ===
        // 1. Initialize scratch state on new intent.
        let current = intent.clone();
        match current {
            Intent::WalkForward { meters } if progress.walk_start.is_none() => {
                progress.walk_start = Some(tf.translation);
                progress.walk_target_meters = meters;
                progress.walk_blocked_for = 0.0;
            }
            Intent::Turn { degrees } if progress.turn_start_yaw.is_none() => {
                let (yaw, _, _) = tf.rotation.to_euler(EulerRot::YXZ);
                progress.turn_start_yaw = Some(yaw);
                progress.turn_target_degrees = degrees;
            }
            _ => {}
        }

        // 2. Compute progress flags.
        let forward_world = tf.rotation * Vec3::NEG_Z;
        let (walk_traveled, walk_done) = match progress.walk_start {
            Some(start) => walk_progress(start, tf.translation, progress.walk_target_meters, forward_world),
            None => (0.0, false),
        };
        // "Blocked": if walking and per-frame progress < threshold, accumulate time.
        if *loco_state == LocomotionState::Walking {
            let speed_along_forward = vel.linvel.dot(forward_world.normalize_or_zero()).abs();
            if speed_along_forward < WALK_MIN_PROGRESS_PER_SEC {
                progress.walk_blocked_for += dt;
            } else {
                progress.walk_blocked_for = 0.0;
            }
        } else {
            progress.walk_blocked_for = 0.0;
        }
        let walk_blocked = progress.walk_blocked_for >= WALK_BLOCKED_TIMEOUT_SECS;

        let (_turn_turned, turn_done) = match progress.turn_start_yaw {
            Some(start) => {
                let (yaw, _, _) = tf.rotation.to_euler(EulerRot::YXZ);
                turn_progress(start, yaw, progress.turn_target_degrees)
            }
            None => (0.0, false),
        };

        // 3. Transition locomotion.
        let loco_prev = *loco_state;
        let loco_next = transition_locomotion(loco_prev, &LocomotionInput {
            intent: intent.clone(),
            walk_done,
            turn_done,
            blocked_too_long: walk_blocked,
        });
        *loco_state = loco_next;

        // 4. Bridge to old MotorState for keyboard harness and other legacy references.
        *motor_state = match loco_next {
            LocomotionState::Walking => MotorState::Walking,
            _ => MotorState::Idle,
        };

        // 5. Emit transition events.
        if loco_prev != loco_next {
            match (loco_prev, loco_next) {
                (LocomotionState::Walking, LocomotionState::Idle) if walk_done => {
                    events.push(EventKind::ActionCompleted(format!("walked {:.2}m", walk_traveled)));
                    progress.walk_start = None;
                    *intent = Intent::Idle;
                }
                (LocomotionState::Walking, LocomotionState::Idle) if walk_blocked => {
                    events.push(EventKind::ActionFailed("walked into obstacle".into()));
                    progress.walk_start = None;
                    *intent = Intent::Idle;
                }
                (LocomotionState::Turning, LocomotionState::Idle) if turn_done => {
                    events.push(EventKind::ActionCompleted(
                        format!("turned {:.0}°", progress.turn_target_degrees)
                    ));
                    progress.turn_start_yaw = None;
                    *intent = Intent::Idle;
                }
                _ => {}
            }
        }

        // 6. Apply locomotion velocity/angvel based on new state.
        match *loco_state {
            LocomotionState::Walking => {
                let dir = forward_world * progress.walk_target_meters.signum();
                let planar = Vec3::new(dir.x, 0.0, dir.z).normalize_or_zero();
                vel.linvel.x = planar.x * ch.max_speed;
                vel.linvel.z = planar.z * ch.max_speed;
            }
            LocomotionState::Turning => {
                vel.angvel.y = progress.turn_target_degrees.signum() * -ch.max_turn_rate;
                // Negative because positive-degrees target = right turn = yaw decreasing.
            }
            LocomotionState::Idle => {
                vel.linvel.x *= 0.5;
                vel.linvel.z *= 0.5;
                vel.angvel.y = 0.0;
            }
        }

        // === Arm update ===
        // 1. Initialize timers on state entry (handled by checking previous state).
        let arm_prev = *arm_state;

        // Compute head forward and shoulder world for arm targeting.
        let shoulder = shoulder_world(tf.translation, tf.rotation);
        let head_fwd = head_forward(tf.rotation, head_pitch.0);
        let reach_target = shoulder + head_fwd * 0.665; // ~95% of 0.7m arm

        // 2. Find closest proximity hit for grabbable entities.
        let mut proximity_hit: Option<Entity> = None;
        if arm_prev == ArmState::Reaching {
            progress.reach_elapsed += dt;
            if let Some(hand) = rig.right_lower_arm {
                if let Ok(hand_tf) = transforms.get(hand) {
                    for (e, _name) in named_q.iter() {
                        // Exclude the character itself.
                        if let Ok(rb) = rb_q.get(e) {
                            if !matches!(rb, RigidBody::Dynamic) { continue; }
                        } else { continue; }
                        if let Ok(te_tf) = transforms.get(e) {
                            if (hand_tf.translation - te_tf.translation).length() <= GRAB_PROXIMITY {
                                proximity_hit = Some(e);
                                break;
                            }
                        }
                    }
                }
            }
        } else {
            progress.reach_elapsed = 0.0;
        }

        let reach_timeout = progress.reach_elapsed >= REACH_TIMEOUT_SECS;

        // 3. Place contact check.
        let mut place_contact = false;
        if arm_prev == ArmState::Placing {
            progress.place_elapsed += dt;
            if let Some(held_e) = held.0 {
                if let Ok(held_tf) = transforms.get(held_e) {
                    // Contact = any non-character collider whose distance-below-held is small.
                    for (e, _name) in named_q.iter() {
                        if e == held_e { continue; }
                        if let Ok(te_tf) = transforms.get(e) {
                            let below = held_tf.translation.y - te_tf.translation.y;
                            let planar_d = Vec3::new(
                                held_tf.translation.x - te_tf.translation.x, 0.0,
                                held_tf.translation.z - te_tf.translation.z,
                            ).length();
                            if below > 0.0 && below < 0.3 && planar_d < 0.4 {
                                place_contact = true;
                                break;
                            }
                        }
                    }
                }
            }
        } else {
            progress.place_elapsed = 0.0;
        }
        let place_timeout = progress.place_elapsed >= PLACE_TIMEOUT_SECS;

        // 4. Transition arm.
        let arm_next = transition_arm(arm_prev, &ArmInput {
            intent: intent.clone(),
            proximity_hit: proximity_hit.is_some(),
            reach_timeout,
            place_contact,
            place_timeout,
        });
        *arm_state = arm_next;

        // 5. Emit arm events on transition.
        if arm_prev != arm_next {
            match (arm_prev, arm_next) {
                (ArmState::Empty, ArmState::Reaching) => {
                    progress.reach_elapsed = 0.0;
                }
                (ArmState::Reaching, ArmState::Gripping) => {
                    events.push(EventKind::ActionCompleted("grabbed target".into()));
                    if let Some(e) = proximity_hit {
                        held.0 = Some(e);
                        if let Some(hand) = rig.right_lower_arm {
                            let joint = FixedJointBuilder::new();
                            commands.entity(e).insert(ImpulseJoint::new(hand, joint));
                        }
                    }
                    *intent = Intent::Idle;
                }
                (ArmState::Reaching, ArmState::Empty) if reach_timeout => {
                    events.push(EventKind::ActionFailed("grab: nothing in reach".into()));
                    *intent = Intent::Idle;
                }
                (ArmState::Holding, ArmState::Placing) => {
                    progress.place_elapsed = 0.0;
                }
                (ArmState::Placing, ArmState::Empty) => {
                    if place_contact {
                        events.push(EventKind::ActionCompleted("placed held object".into()));
                    } else {
                        events.push(EventKind::ActionFailed("dropped without placement".into()));
                    }
                    if let Some(held_e) = held.0.take() {
                        commands.entity(held_e).remove::<ImpulseJoint>();
                    }
                    *intent = Intent::Idle;
                }
                (ArmState::Holding, ArmState::Empty) => {
                    // Normal drop
                    events.push(EventKind::ActionCompleted("dropped held object".into()));
                    if let Some(held_e) = held.0.take() {
                        commands.entity(held_e).remove::<ImpulseJoint>();
                    }
                    *intent = Intent::Idle;
                }
                _ => {}
            }
        }

        // 6. Arm target for IK.
        match *arm_state {
            ArmState::Reaching | ArmState::Holding | ArmState::Placing => {
                arm_target.hand_target = Some(reach_target);
            }
            _ => {
                arm_target.hand_target = None;
            }
        }

        // 7. During Placing, nudge held object downward.
        if *arm_state == ArmState::Placing {
            if let Some(held_e) = held.0 {
                // We can't mutate other entity's Velocity here without another query;
                // leave the descent to gravity (fixed joint breaks when command applies).
                // Simpler approach: remove the joint immediately so object free-falls,
                // then re-evaluate contact for the success/fail distinction.
                commands.entity(held_e).remove::<ImpulseJoint>();
            }
        }
    }
}

/// Scratch marker: applied by motor_system, consumed by rotate_held_apply_system.
#[derive(Component)]
pub struct HeldRotationDelta(pub f32);

/// Apply a queued rotation delta to a held body's transform.
pub fn rotate_held_apply_system(
    mut q: Query<(Entity, &mut Transform, &HeldRotationDelta)>,
    mut commands: Commands,
) {
    for (e, mut tf, d) in q.iter_mut() {
        tf.rotation = Quat::from_rotation_y(d.0) * tf.rotation;
        commands.entity(e).remove::<HeldRotationDelta>();
    }
}
```

Note: the `PLACE_DESCEND_SPEED` constant was left in; it's reserved for a later refinement if gravity alone is too slow.

- [ ] **Step 2: Add pitch application system**

Append to `src/npc/motor.rs`:

```rust
/// Apply a one-shot pitch delta from an `Intent::Pitch` to the HeadPitch component.
/// This system reads Intent BEFORE `motor_system` clears it. Schedule `pitch_apply_system`
/// before `motor_system` in the Update schedule.
pub fn pitch_apply_system(
    mut q: Query<(&Intent, &mut HeadPitch, &mut EventBuffer)>,
) {
    for (intent, mut pitch, mut events) in q.iter_mut() {
        if let Intent::Pitch { degrees } = intent {
            let limit = 60.0_f32.to_radians();
            let new = (pitch.0 + degrees.to_radians()).clamp(-limit, limit);
            pitch.0 = new;
            events.push(EventKind::Observation(format!(
                "head pitch → {:.0}°",
                new.to_degrees()
            )));
        }
    }
}
```

- [ ] **Step 3: Register new systems in main.rs**

In `src/main.rs`, update the Update tuple to add the two new systems. Place `pitch_apply_system` before `motor_system` (order matters — motor_system clears `Intent::Pitch`):

```rust
.add_systems(Update, (
    ui::camera::orbit_camera_system,
    ui::keyboard_harness::arrow_keys_drive_character,
    npc::motor::pitch_apply_system,
    npc::motor::motor_system,
    npc::motor::rotate_held_apply_system,
    physics::arm_motor::arm_motor_system,
    brain_schedule_system,
    brain_poll_system,
    ui::debug_overlay::update_overlay,
).chain())
```

The `.chain()` ensures deterministic ordering. (If Bevy's default scheduler already runs them in order, `.chain()` is belt-and-suspenders.)

- [ ] **Step 4: Verify build**

Run: `cargo build && cargo test`
Expected: compiles. All 62+ tests pass.

- [ ] **Step 5: Manual smoke (headless is fine — just verify it launches)**

Run: `timeout 2 ./target/debug/npc_sandbox` (no autonomous flag). The window opens, Alice is spawned, no panic. Close with timeout.

- [ ] **Step 6: Commit**

```bash
git add src/npc/motor.rs src/main.rs
git commit -m "feat: embodied motor — locomotion + arm FSM wired end-to-end"
```

---

## Task 10: arm_motor_system uses body rotation and head_forward

**Files:**
- Modify: `src/physics/arm_motor.rs`

- [ ] **Step 1: Update the IK driver to use the rotated shoulder and head-forward pole**

Replace the ENTIRE contents of `src/physics/arm_motor.rs` with:

```rust
use bevy::prelude::*;
use bevy_rapier3d::prelude::*;

use crate::npc::components::{ArmLink, ArmSegment, ArmSide, ArmTarget, HeadPitch};
use crate::npc::embodied_math::{head_forward, shoulder_world};
use crate::npc::ik::solve_two_bone_ik;
use crate::physics::character::{LOWER_ARM_LEN, UPPER_ARM_LEN};

pub fn arm_motor_system(
    bodies: Query<(Entity, &Transform, &ArmTarget, &HeadPitch)>,
    mut arms: Query<(&ArmLink, &Transform, &mut Velocity)>,
) {
    for (body, body_tf, target, head_pitch) in bodies.iter() {
        let Some(hand_target) = target.hand_target else { continue; };

        let shoulder = shoulder_world(body_tf.translation, body_tf.rotation);
        // Pole direction hint: body-right + body-up so elbow bends sensibly.
        let body_right = body_tf.rotation * Vec3::X;
        let body_up = Vec3::Y;
        let pole_dir = (body_right + body_up).normalize();

        let ik = solve_two_bone_ik(shoulder, hand_target, UPPER_ARM_LEN, LOWER_ARM_LEN, pole_dir);
        if !ik.reachable { continue; }

        let upper_mid_target = (shoulder + ik.elbow) * 0.5;
        let lower_mid_target = (ik.elbow + hand_target) * 0.5;

        // Silence unused-variable warning for head_pitch — we don't read it directly
        // because hand_target is already computed by motor_system using head_forward.
        let _ = (head_pitch, head_forward(body_tf.rotation, head_pitch.0));

        for (link, arm_tf, mut vel) in arms.iter_mut() {
            if link.owner != body || link.side != ArmSide::Right { continue; }
            let target = match link.segment {
                ArmSegment::Upper => upper_mid_target,
                ArmSegment::Lower => lower_mid_target,
            };
            let delta = target - arm_tf.translation;
            let max_v = 3.0;
            let mut desired = delta * 4.0;
            if desired.length() > max_v {
                desired = desired.normalize() * max_v;
            }
            vel.linvel = vel.linvel.lerp(desired, 0.25);
        }
    }
}
```

- [ ] **Step 2: Verify build**

Run: `cargo build && cargo test`
Expected: compiles; all tests pass.

- [ ] **Step 3: Commit**

```bash
git add src/physics/arm_motor.rs
git commit -m "feat: arm_motor_system — body-rotation-aware shoulder + pole"
```

---

## Task 11: Vision module scaffold — FpvCamera + head pitch update

**Files:**
- Create: `src/vision/mod.rs`
- Create: `src/vision/camera.rs`
- Modify: `src/lib.rs`
- Modify: `src/main.rs`

- [ ] **Step 1: Create module files**

Create `src/vision/mod.rs`:

```rust
pub mod camera;
pub mod capture;
pub mod encode;
```

Create `src/vision/capture.rs` as a stub (filled in Task 13):

```rust
// Capture pipeline is filled in Task 13.
```

Create `src/vision/encode.rs` as a stub (filled in Tasks 14-15):

```rust
// Encode + overlay are filled in Tasks 14-15.
```

Create `src/vision/camera.rs`:

```rust
use bevy::prelude::*;
use bevy::render::camera::RenderTarget;
use bevy::render::render_resource::{
    Extent3d, TextureDescriptor, TextureDimension, TextureFormat, TextureUsages,
};

use crate::npc::components::{Character, HeadPitch};

/// Marker for Alice's first-person offscreen camera.
#[derive(Component)]
pub struct FpvCamera;

/// Handle to the image target that the FpvCamera renders into.
/// We pull bytes from this in the capture system.
#[derive(Resource)]
pub struct FpvTarget(pub Handle<Image>);

pub const FPV_WIDTH: u32 = 512;
pub const FPV_HEIGHT: u32 = 512;

/// Spawn an offscreen FPV camera parented to the first Character body.
/// Called once in PostStartup so that Character entities have already spawned.
pub fn spawn_fpv_camera(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    chars: Query<Entity, With<Character>>,
) {
    // Build the render-target image.
    let size = Extent3d { width: FPV_WIDTH, height: FPV_HEIGHT, depth_or_array_layers: 1 };
    let mut image = Image {
        texture_descriptor: TextureDescriptor {
            label: Some("FpvCameraTarget"),
            size,
            dimension: TextureDimension::D2,
            format: TextureFormat::Rgba8UnormSrgb,
            mip_level_count: 1,
            sample_count: 1,
            usage: TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_SRC | TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        },
        ..default()
    };
    image.resize(size);
    let image_handle = images.add(image);

    commands.insert_resource(FpvTarget(image_handle.clone()));

    let Ok(body) = chars.single() else { return; };

    let camera_entity = commands.spawn((
        Camera3d::default(),
        Camera {
            target: RenderTarget::Image(image_handle.into()),
            order: -1,   // render before main camera
            ..default()
        },
        Transform::from_xyz(0.0, 0.6, 0.0),
        FpvCamera,
    )).id();

    commands.entity(body).add_child(camera_entity);
}

/// Per-frame: update the FPV camera's local rotation to reflect HeadPitch on the parent body.
pub fn fpv_camera_pitch_update_system(
    bodies: Query<&HeadPitch, With<Character>>,
    mut cameras: Query<&mut Transform, With<FpvCamera>>,
) {
    let Ok(pitch) = bodies.single() else { return; };
    for mut tf in cameras.iter_mut() {
        tf.rotation = Quat::from_rotation_x(pitch.0);
        // Keep local position pinned at head offset.
        tf.translation = Vec3::new(0.0, 0.6, 0.0);
    }
}
```

- [ ] **Step 2: Expose `vision` in `src/lib.rs`**

Add `pub mod vision;` in alphabetical order (between `ui` and nothing, i.e., at the end):

```rust
pub mod cli;
pub mod llm;
pub mod npc;
pub mod physics;
pub mod scene;
pub mod ui;
pub mod vision;
```

- [ ] **Step 3: Register systems in main.rs**

In `src/main.rs`:

Add the import at the top:
```rust
use npc_sandbox::vision;
```

Add `spawn_fpv_camera` to PostStartup (it's already `add_systems(PostStartup, attach_brain_if_autonomous)`). Replace that line with:
```rust
.add_systems(PostStartup, (
    attach_brain_if_autonomous,
    vision::camera::spawn_fpv_camera,
))
```

Add `vision::camera::fpv_camera_pitch_update_system` to the Update tuple (after `pitch_apply_system`):

```rust
.add_systems(Update, (
    ui::camera::orbit_camera_system,
    ui::keyboard_harness::arrow_keys_drive_character,
    npc::motor::pitch_apply_system,
    vision::camera::fpv_camera_pitch_update_system,
    npc::motor::motor_system,
    npc::motor::rotate_held_apply_system,
    physics::arm_motor::arm_motor_system,
    brain_schedule_system,
    brain_poll_system,
    ui::debug_overlay::update_overlay,
).chain())
```

- [ ] **Step 4: Verify build**

Run: `cargo build 2>&1 | tail -5`
Expected: compiles. There may be deprecation warnings from Bevy about `Camera` API — ignore unless they're errors.

- [ ] **Step 5: Commit**

```bash
git add src/vision/ src/lib.rs src/main.rs
git commit -m "feat: vision module scaffold — FpvCamera + head-pitch tracking"
```

---

## Task 12: Crosshair overlay (pure, TDD)

**Files:**
- Create: `tests/crosshair_test.rs`
- Modify: `src/vision/encode.rs`

- [ ] **Step 1: Write failing test**

Create `tests/crosshair_test.rs`:

```rust
use npc_sandbox::vision::encode::overlay_crosshair;

/// Helper: a 32x32 all-white buffer (4 bytes per pixel, RGBA).
fn white(w: u32, h: u32) -> Vec<u8> {
    vec![255u8; (w * h * 4) as usize]
}

#[test]
fn center_has_a_darker_cross_after_overlay() {
    let (w, h) = (32u32, 32u32);
    let mut pixels = white(w, h);
    overlay_crosshair(&mut pixels, w, h);

    // Center pixel should be darker than 255.
    let cx = (w / 2) as usize;
    let cy = (h / 2) as usize;
    let idx = (cy * w as usize + cx) * 4;
    assert!(pixels[idx] < 255, "center red channel should be dim");
    assert!(pixels[idx + 1] < 255);
    assert!(pixels[idx + 2] < 255);

    // A corner pixel should remain white.
    let corner = 0;
    assert_eq!(pixels[corner], 255);
    assert_eq!(pixels[corner + 1], 255);
    assert_eq!(pixels[corner + 2], 255);
}

#[test]
fn crosshair_is_roughly_symmetric() {
    let (w, h) = (64u32, 64u32);
    let mut pixels = white(w, h);
    overlay_crosshair(&mut pixels, w, h);

    // A few pixels above and below center should also be dim (vertical arm of the cross).
    let cx = (w / 2) as usize;
    let cy = (h / 2) as usize;
    for dy in [-2_i32, -1, 1, 2] {
        let y = (cy as i32 + dy) as usize;
        let idx = (y * w as usize + cx) * 4;
        assert!(pixels[idx] < 255, "vertical arm at dy={} should be dim", dy);
    }
    // Same for horizontal arm.
    for dx in [-2_i32, -1, 1, 2] {
        let x = (cx as i32 + dx) as usize;
        let idx = (cy * w as usize + x) * 4;
        assert!(pixels[idx] < 255, "horizontal arm at dx={} should be dim", dx);
    }
}
```

- [ ] **Step 2: Verify failure**

Run: `cargo test --test crosshair_test`
Expected: compile error.

- [ ] **Step 3: Implement**

Replace `src/vision/encode.rs` contents with:

```rust
use image::{codecs::jpeg::JpegEncoder, ColorType, ImageError};

/// Draw a 9-pixel cross at the exact center of an RGBA buffer.
/// Arm length 5 pixels each direction from center; pixel color set to (64,64,64).
pub fn overlay_crosshair(pixels: &mut [u8], width: u32, height: u32) {
    let cx = width / 2;
    let cy = height / 2;
    let arm = 4u32;

    let set = |pixels: &mut [u8], x: u32, y: u32| {
        if x >= width || y >= height { return; }
        let idx = ((y * width + x) * 4) as usize;
        if idx + 3 < pixels.len() {
            pixels[idx] = 64;
            pixels[idx + 1] = 64;
            pixels[idx + 2] = 64;
            pixels[idx + 3] = 255;
        }
    };

    // Horizontal arm.
    for dx in -(arm as i32)..=(arm as i32) {
        let x = (cx as i32 + dx).max(0) as u32;
        set(pixels, x, cy);
    }
    // Vertical arm.
    for dy in -(arm as i32)..=(arm as i32) {
        let y = (cy as i32 + dy).max(0) as u32;
        set(pixels, cx, y);
    }
}

/// JPEG-encode an RGBA8 buffer at quality 80. Strips alpha.
pub fn encode_jpeg(rgba: &[u8], width: u32, height: u32) -> Result<Vec<u8>, ImageError> {
    // Drop alpha channel.
    let mut rgb = Vec::with_capacity((width * height * 3) as usize);
    for chunk in rgba.chunks_exact(4) {
        rgb.push(chunk[0]);
        rgb.push(chunk[1]);
        rgb.push(chunk[2]);
    }
    let mut out = Vec::new();
    let mut enc = JpegEncoder::new_with_quality(&mut out, 80);
    enc.encode(&rgb, width, height, ColorType::Rgb8.into())?;
    Ok(out)
}
```

- [ ] **Step 4: Verify test passes**

Run: `cargo test --test crosshair_test`
Expected: 2 passed.

- [ ] **Step 5: Commit**

```bash
git add src/vision/encode.rs tests/crosshair_test.rs
git commit -m "feat: vision encode — crosshair overlay + JPEG (TDD)"
```

---

## Task 13: JPEG encode smoke test

**Files:**
- Create: `tests/jpeg_encode_test.rs`

- [ ] **Step 1: Write the smoke test**

Create `tests/jpeg_encode_test.rs`:

```rust
use npc_sandbox::vision::encode::encode_jpeg;

#[test]
fn encode_64x64_solid_red_produces_valid_jpeg() {
    let (w, h) = (64u32, 64u32);
    let mut buf = Vec::with_capacity((w * h * 4) as usize);
    for _ in 0..(w * h) {
        buf.extend_from_slice(&[255u8, 0, 0, 255]); // red, alpha full
    }
    let jpeg = encode_jpeg(&buf, w, h).expect("encode");
    assert!(jpeg.len() > 0, "jpeg is non-empty");
    // JPEG magic number: FF D8 at start, FF D9 at end.
    assert_eq!(jpeg[0], 0xFF);
    assert_eq!(jpeg[1], 0xD8);
    let n = jpeg.len();
    assert_eq!(jpeg[n - 2], 0xFF);
    assert_eq!(jpeg[n - 1], 0xD9);
    // Size sanity: a 64x64 solid JPEG should be well under 2KB.
    assert!(jpeg.len() < 2048, "solid-color 64x64 JPEG should be small, got {} bytes", jpeg.len());
}

#[test]
fn encode_small_image_round_trips_roughly() {
    let (w, h) = (32u32, 32u32);
    let mut buf = Vec::with_capacity((w * h * 4) as usize);
    // Checkerboard.
    for y in 0..h {
        for x in 0..w {
            let v = if (x + y) % 2 == 0 { 255 } else { 0 };
            buf.extend_from_slice(&[v, v, v, 255]);
        }
    }
    let jpeg = encode_jpeg(&buf, w, h).expect("encode");
    let decoded = image::load_from_memory(&jpeg).expect("decode");
    assert_eq!(decoded.width(), w);
    assert_eq!(decoded.height(), h);
}
```

- [ ] **Step 2: Verify test passes**

Run: `cargo test --test jpeg_encode_test`
Expected: 2 passed.

- [ ] **Step 3: Commit**

```bash
git add tests/jpeg_encode_test.rs
git commit -m "test: jpeg encode smoke"
```

---

## Task 14: Vision capture pipeline

**Files:**
- Modify: `src/vision/capture.rs`
- Modify: `src/main.rs`

Capture uses the render-target Image asset. Bevy 0.18 ships with `RenderAssets<Image>` and direct GPU→CPU readback support via `extract_resource` and async buffers, but the simplest pattern is to read back directly from the `Assets<Image>` on the main world after a frame — the data is cloned to CPU by Bevy each frame when the image asset is used as a target with proper flags.

- [ ] **Step 1: Implement capture resources + system**

Replace `src/vision/capture.rs` contents with:

```rust
use bevy::prelude::*;

use crate::vision::camera::{FpvTarget, FPV_HEIGHT, FPV_WIDTH};
use crate::vision::encode::{encode_jpeg, overlay_crosshair};

/// Set `requested = true` when you want the next frame's FPV output captured.
/// The capture system will read back, encode to JPEG, store in `CapturedFrame`,
/// then clear the flag.
#[derive(Resource, Default)]
pub struct CaptureRequested {
    pub requested: bool,
}

/// Most recent captured JPEG frame (with crosshair overlay). Swapped each capture.
#[derive(Resource, Default)]
pub struct CapturedFrame {
    pub jpeg: Option<Vec<u8>>,
}

/// Per-frame: if capture is requested and the image asset's data is populated,
/// grab it, overlay the crosshair, JPEG-encode, and stash in CapturedFrame.
pub fn vision_capture_system(
    mut requested: ResMut<CaptureRequested>,
    target: Option<Res<FpvTarget>>,
    images: Res<Assets<Image>>,
    mut captured: ResMut<CapturedFrame>,
) {
    if !requested.requested { return; }
    let Some(target) = target else { return; };
    let Some(image) = images.get(&target.0) else { return; };

    // The `data` field on Image is `Option<Vec<u8>>`; it's populated after a frame
    // has rendered into the target.
    let Some(data) = image.data.as_ref() else { return; };

    // Clone the bytes and overlay crosshair; JPEG-encode.
    let mut rgba = data.clone();
    overlay_crosshair(&mut rgba, FPV_WIDTH, FPV_HEIGHT);
    match encode_jpeg(&rgba, FPV_WIDTH, FPV_HEIGHT) {
        Ok(jpeg) => {
            captured.jpeg = Some(jpeg);
        }
        Err(e) => {
            eprintln!("[vision] jpeg encode failed: {}", e);
            captured.jpeg = None;
        }
    }
    requested.requested = false;
}
```

Note: Bevy 0.18's `Image::data` is populated via the render graph when the image is used as a render target with `COPY_SRC` usage. Our camera's `RenderTarget` flag was set to include `COPY_SRC` in Task 11. If in practice `data` remains `None` on the main world, we'll need to plumb an async buffer — document that path in a comment and iterate. For the plan we proceed with this simpler approach.

- [ ] **Step 2: Register the resources and system in main.rs**

In `src/main.rs`, before `App::new()` is OK but after. Inside the app builder, add:
```rust
.insert_resource(vision::capture::CaptureRequested::default())
.insert_resource(vision::capture::CapturedFrame::default())
```

Add `vision::capture::vision_capture_system` to the Update tuple (after `fpv_camera_pitch_update_system`):

```rust
.add_systems(Update, (
    ui::camera::orbit_camera_system,
    ui::keyboard_harness::arrow_keys_drive_character,
    npc::motor::pitch_apply_system,
    vision::camera::fpv_camera_pitch_update_system,
    vision::capture::vision_capture_system,
    npc::motor::motor_system,
    npc::motor::rotate_held_apply_system,
    physics::arm_motor::arm_motor_system,
    brain_schedule_system,
    brain_poll_system,
    ui::debug_overlay::update_overlay,
).chain())
```

- [ ] **Step 3: Verify build**

Run: `cargo build && cargo test`
Expected: compiles. All tests pass.

- [ ] **Step 4: Commit**

```bash
git add src/vision/capture.rs src/main.rs
git commit -m "feat: vision capture — CaptureRequested/CapturedFrame + system"
```

---

## Task 15: LlmProvider trait — ChatOutput + image parameter

**Files:**
- Modify: `src/llm/provider.rs`

- [ ] **Step 1: Update the trait and MockLlmProvider**

Replace the ENTIRE contents of `src/llm/provider.rs` with:

```rust
use async_trait::async_trait;
use serde_json::Value;

#[derive(Debug, thiserror::Error)]
pub enum LlmError {
    #[error("network error: {0}")]
    Network(String),
    #[error("invalid response: {0}")]
    InvalidResponse(String),
    #[error("timeout")]
    Timeout,
    #[error("provider error: {0}")]
    Other(String),
}

/// Result of a single chat call.
pub struct ChatOutput {
    pub action: Value,              // grammar-constrained action JSON
    pub thinking: Option<String>,   // Gemma's reasoning trace, if the provider supports it
}

#[async_trait]
pub trait LlmProvider: Send + Sync {
    /// `image`, if Some, is JPEG bytes sent to the multimodal endpoint.
    async fn chat(
        &self,
        system: &str,
        user: &str,
        schema: &Value,
        image: Option<&[u8]>,
    ) -> Result<ChatOutput, LlmError>;
}

pub struct MockLlmProvider {
    pub responses: tokio::sync::Mutex<std::collections::VecDeque<Result<Value, LlmError>>>,
}

impl MockLlmProvider {
    pub fn new(responses: Vec<Result<Value, LlmError>>) -> Self {
        Self {
            responses: tokio::sync::Mutex::new(responses.into()),
        }
    }
}

#[async_trait]
impl LlmProvider for MockLlmProvider {
    async fn chat(
        &self,
        _system: &str,
        _user: &str,
        _schema: &Value,
        _image: Option<&[u8]>,
    ) -> Result<ChatOutput, LlmError> {
        let mut q = self.responses.lock().await;
        q.pop_front()
            .unwrap_or_else(|| Err(LlmError::Other("mock exhausted".into())))
            .map(|action| ChatOutput { action, thinking: None })
    }
}
```

- [ ] **Step 2: Verify build**

Run: `cargo build 2>&1 | tail -10`
Expected: `ollama.rs` will fail to compile because its `chat` signature doesn't match. We fix it in the next task.

- [ ] **Step 3: Commit (broken build — acknowledged)**

```bash
git add src/llm/provider.rs
git commit -m "feat: LlmProvider returns ChatOutput; accepts Option<&[u8]> image"
```

---

## Task 16: OllamaProvider — think mode + image handling

**Files:**
- Modify: `src/llm/ollama.rs`

- [ ] **Step 1: Replace the whole file**

Replace the ENTIRE contents of `src/llm/ollama.rs` with:

```rust
use crate::llm::provider::{ChatOutput, LlmError, LlmProvider};
use async_trait::async_trait;
use base64::Engine;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::time::Duration;

const TIMEOUT: Duration = Duration::from_secs(15);

pub struct OllamaProvider {
    pub url: String,
    pub model: String,
    client: reqwest::Client,
}

impl OllamaProvider {
    pub fn new(url: impl Into<String>, model: impl Into<String>) -> Self {
        let client = reqwest::Client::builder()
            .timeout(TIMEOUT)
            .build()
            .expect("reqwest client");
        Self { url: url.into(), model: model.into(), client }
    }

    pub fn check_reachable_blocking(url: &str) -> Result<(), String> {
        let rt = tokio::runtime::Runtime::new().map_err(|e| e.to_string())?;
        rt.block_on(async {
            let client = reqwest::Client::builder()
                .timeout(Duration::from_secs(3))
                .build()
                .map_err(|e| e.to_string())?;
            let resp = client
                .get(format!("{}/api/tags", url))
                .send()
                .await
                .map_err(|e| format!("Ollama unreachable at {}: {}", url, e))?;
            if resp.status().is_success() {
                Ok(())
            } else {
                Err(format!("Ollama responded with HTTP {}", resp.status()))
            }
        })
    }
}

#[derive(Serialize)]
struct ChatRequest<'a> {
    model: &'a str,
    messages: Vec<Message>,
    format: &'a Value,
    stream: bool,
    think: bool,
}

#[derive(Serialize)]
struct Message {
    role: String,
    content: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    images: Vec<String>,  // base64 strings
}

#[derive(Deserialize)]
struct ChatResponse {
    message: MessageOwned,
}

#[derive(Deserialize)]
struct MessageOwned {
    #[allow(dead_code)]
    role: String,
    content: String,
    #[serde(default)]
    thinking: Option<String>,
}

#[async_trait]
impl LlmProvider for OllamaProvider {
    async fn chat(
        &self,
        system: &str,
        user: &str,
        schema: &Value,
        image: Option<&[u8]>,
    ) -> Result<ChatOutput, LlmError> {
        let mut user_msg = Message {
            role: "user".into(),
            content: user.to_string(),
            images: Vec::new(),
        };
        if let Some(bytes) = image {
            let b64 = base64::engine::general_purpose::STANDARD.encode(bytes);
            user_msg.images.push(b64);
        }

        let body = ChatRequest {
            model: &self.model,
            messages: vec![
                Message { role: "system".into(), content: system.to_string(), images: Vec::new() },
                user_msg,
            ],
            format: schema,
            stream: false,
            think: true,
        };

        let resp = self
            .client
            .post(format!("{}/api/chat", self.url))
            .json(&body)
            .send()
            .await
            .map_err(|e| {
                if e.is_timeout() { LlmError::Timeout } else { LlmError::Network(e.to_string()) }
            })?;
        if !resp.status().is_success() {
            return Err(LlmError::Other(format!("HTTP {}", resp.status())));
        }
        let parsed: ChatResponse = resp
            .json()
            .await
            .map_err(|e| LlmError::InvalidResponse(e.to_string()))?;
        let action: Value = serde_json::from_str(&parsed.message.content)
            .map_err(|e| LlmError::InvalidResponse(format!("content not JSON: {}", e)))?;
        Ok(ChatOutput { action, thinking: parsed.message.thinking })
    }
}
```

- [ ] **Step 2: Verify build**

Run: `cargo build 2>&1 | tail -5`
Expected: the new brain.rs call-site still uses the old chat signature, so compilation will fail in brain.rs. Fix in the next task.

- [ ] **Step 3: Commit (broken build — acknowledged)**

```bash
git add src/llm/ollama.rs
git commit -m "feat: OllamaProvider — think: true + base64 image + thinking field"
```

---

## Task 17: Brain wiring — vision capture + thinking storage

**Files:**
- Modify: `src/npc/brain.rs`
- Modify: `src/npc/components.rs`

- [ ] **Step 1: Add `last_thinking` field to `Brain`**

In `src/npc/components.rs`, modify `Brain` to include a new field:

```rust
#[derive(Component, Debug)]
pub struct Brain {
    pub time_to_next_tick: Duration,
    pub tick_interval: Duration,
    pub pending: bool,
    pub last_action_summary: Option<String>,
    pub last_prompt_preview: Option<String>,
    pub last_thinking: Option<String>,
}

impl Brain {
    pub fn new(interval: Duration, stagger: Duration) -> Self {
        Self {
            time_to_next_tick: stagger,
            tick_interval: interval,
            pending: false,
            last_action_summary: None,
            last_prompt_preview: None,
            last_thinking: None,
        }
    }
}
```

- [ ] **Step 2: Rewrite `brain.rs` to request captures + pass image + store thinking**

Replace the ENTIRE contents of `src/npc/brain.rs` with:

```rust
use std::sync::Arc;
use std::time::Duration;

use bevy::prelude::*;
use bevy::tasks::{IoTaskPool, Task};
use futures_lite::future;
use serde_json::Value;

use crate::cli::AppConfig;
use crate::llm::ollama::OllamaProvider;
use crate::llm::provider::{ChatOutput, LlmError, LlmProvider};
use crate::npc::actions::{dispatch_action, npc_action_schema, NpcAction};
use crate::npc::components::{
    Brain, Character, EventBuffer, EventKind, Goal, HeldObject, Intent, Named,
};
use crate::npc::perception::build_prompt_embodied;
use crate::vision::capture::{CaptureRequested, CapturedFrame};

#[derive(Component)]
pub struct PendingLlmCall(pub Task<LlmCallOutcome>);

pub struct LlmCallOutcome {
    pub result: Result<(NpcAction, Option<String>), LlmError>,
}

#[derive(Resource, Clone)]
pub struct ProviderHandle(pub Arc<dyn LlmProvider>);

pub fn init_provider(mut commands: Commands, config: Res<AppConfig>) {
    if !config.autonomous { return; }
    let provider = OllamaProvider::new(config.ollama_url.clone(), config.model.clone());
    commands.insert_resource(ProviderHandle(Arc::new(provider)));
}

pub fn brain_schedule_system(
    time: Res<Time>,
    provider: Option<Res<ProviderHandle>>,
    mut capture_req: ResMut<CaptureRequested>,
    captured: Res<CapturedFrame>,
    mut commands: Commands,
    named_q: Query<(Entity, &Named)>,
    mut brains: Query<
        (Entity, &Named, &mut Brain, &Goal, &HeldObject, &EventBuffer),
        (With<Character>, Without<PendingLlmCall>),
    >,
) {
    let Some(provider) = provider else { return; };
    let delta = time.delta();

    let name_of = |e: Entity| -> Option<String> {
        named_q.iter().find(|(ent, _)| *ent == e).map(|(_, n)| n.0.clone())
    };

    for (entity, self_name, mut brain, goal, held, events) in brains.iter_mut() {
        if brain.pending { continue; }
        brain.time_to_next_tick = brain.time_to_next_tick.saturating_sub(delta);
        if !brain.time_to_next_tick.is_zero() { continue; }

        // Kick off a vision capture (will be ready within a frame or two).
        capture_req.requested = true;

        // Build the stripped prompt.
        let holding_name = held.0.and_then(name_of);
        let prompt = build_prompt_embodied(
            &self_name.0,
            "You are curious and methodical.",
            &goal.0,
            holding_name.as_deref(),
            events,
        );
        brain.last_prompt_preview = Some(prompt.lines().take(2).collect::<Vec<_>>().join(" | "));

        let provider_arc = provider.0.clone();
        let schema = npc_action_schema();
        let prompt_owned = prompt.clone();
        let system_prompt =
            "You control an NPC in a physics sandbox. You see the room from your point of view \
             in the attached image. The small + at the center is where your arm will aim when \
             you grab. Choose ONE action per turn."
                .to_string();
        // Clone whatever JPEG is currently cached. If None, we send text-only this tick.
        let image = captured.jpeg.clone();

        let task = IoTaskPool::get().spawn(async move {
            std::thread::spawn(move || {
                let rt = match tokio::runtime::Runtime::new() {
                    Ok(rt) => rt,
                    Err(e) => {
                        return LlmCallOutcome {
                            result: Err(LlmError::Other(format!("tokio rt init: {}", e))),
                        };
                    }
                };
                let res = rt.block_on(provider_arc.chat(
                    &system_prompt, &prompt_owned, &schema, image.as_deref(),
                ));
                let result = res.and_then(|out: ChatOutput| {
                    serde_json::from_value::<NpcAction>(out.action)
                        .map(|action| (action, out.thinking))
                        .map_err(|e| LlmError::InvalidResponse(e.to_string()))
                });
                LlmCallOutcome { result }
            })
            .join()
            .unwrap_or_else(|_| LlmCallOutcome {
                result: Err(LlmError::Other("tokio runtime thread panicked".into())),
            })
        });

        commands.entity(entity).insert(PendingLlmCall(task));
        brain.pending = true;
        brain.time_to_next_tick = brain.tick_interval;
    }
}

pub fn event_text_for_action(a: &NpcAction) -> String {
    match a {
        NpcAction::WalkForward { meters } => format!("decided: walk_forward {:.2}m", meters),
        NpcAction::Turn { degrees }       => format!("decided: turn {:.0}°", degrees),
        NpcAction::Pitch { degrees }      => format!("decided: pitch {:.0}°", degrees),
        NpcAction::Grab                   => "decided: grab".into(),
        NpcAction::Drop                   => "decided: drop".into(),
        NpcAction::Place                  => "decided: place".into(),
        NpcAction::RotateHeld { degrees } => format!("decided: rotate_held {:.0}°", degrees),
        NpcAction::Wait                   => "decided: wait".into(),
    }
}

pub fn default_stagger(npc_index: usize) -> Duration {
    Duration::from_millis(500u64.saturating_mul(npc_index as u64))
}

pub fn brain_poll_system(
    mut commands: Commands,
    mut chars: Query<(Entity, &mut Brain, &mut Intent, &mut EventBuffer, &mut PendingLlmCall), With<Character>>,
) {
    for (entity, mut brain, mut intent, mut events, mut task) in chars.iter_mut() {
        let Some(outcome) = future::block_on(future::poll_once(&mut task.0)) else { continue; };

        brain.pending = false;
        commands.entity(entity).remove::<PendingLlmCall>();

        match outcome.result {
            Ok((action, thinking)) => {
                brain.last_thinking = thinking;
                let summary = dispatch_action(&action, &mut intent);
                events.push(EventKind::ActionStarted(summary));
                brain.last_action_summary = Some(event_text_for_action(&action));
            }
            Err(e) => {
                let reason = format!("llm error: {}", e);
                events.push(EventKind::ActionFailed(reason.clone()));
                brain.last_action_summary = Some(reason);
                *intent = Intent::Idle;
            }
        }
    }
}

// Unused Value import silencer (kept for future schema tinkering).
#[allow(dead_code)]
fn _unused_value_ref() -> Value { Value::Null }
```

Note: `build_prompt_embodied` is a new function we add in Task 18's prompt strip.

- [ ] **Step 3: Temporary stub for `build_prompt_embodied`**

So the build succeeds now, add a stub to `src/npc/perception.rs`. Prepend this to the existing file:

```rust
use crate::npc::components::EventBuffer;

/// Stripped prompt for Phase 3. Vision carries spatial info; text carries identity +
/// state + recent events.
pub fn build_prompt_embodied(
    name: &str,
    personality: &str,
    goal: &str,
    is_holding: Option<&str>,
    _events: &EventBuffer,
) -> String {
    let _ = (name, personality, goal, is_holding);
    "stub".to_string()
}
```

Task 18 replaces this stub with the real implementation.

- [ ] **Step 4: Verify build**

Run: `cargo build && cargo test`
Expected: compiles; tests pass (except autonomy-dependent ones we don't run).

- [ ] **Step 5: Commit**

```bash
git add src/npc/brain.rs src/npc/components.rs src/npc/perception.rs
git commit -m "feat: brain wires capture + image + thinking; stub prompt"
```

---

## Task 18: Strip perception prompt

**Files:**
- Modify: `src/npc/perception.rs`
- Delete: `tests/perception_test.rs`

- [ ] **Step 1: Delete the obsolete perception test**

The existing `tests/perception_test.rs` references `build_prompt`, `EntitySnapshot`, `select_salient`, and `describe_relative_xz`, all of which we're removing in Step 2. Delete the test file first so the build remains green.

```bash
git rm tests/perception_test.rs
```

- [ ] **Step 2: Replace perception.rs with the stripped builder**

Replace the ENTIRE contents of `src/npc/perception.rs` with:

```rust
use crate::npc::components::{EventBuffer, EventKind};

/// Stripped prompt for Phase 3. Vision carries spatial info; text carries identity +
/// state + recent events + action list. Deterministic.
pub fn build_prompt_embodied(
    name: &str,
    personality: &str,
    goal: &str,
    is_holding: Option<&str>,
    events: &EventBuffer,
) -> String {
    let mut out = String::new();

    // Identity
    out.push_str(&format!("You are {}.\n", name));
    if !personality.is_empty() {
        out.push_str(&format!("{}\n", personality));
    }
    if !goal.is_empty() {
        out.push_str(&format!("Your goal: {}\n", goal));
    }
    out.push('\n');

    // Self state
    out.push_str("You are standing. ");
    match is_holding {
        Some(name) => out.push_str(&format!("You are holding {}.\n", name)),
        None => out.push_str("Your hands are empty.\n"),
    }
    out.push('\n');

    // Events
    if events.events.is_empty() {
        out.push_str("Recent events: (none)\n");
    } else {
        out.push_str("Recent events:\n");
        for ev in events.events.iter() {
            let tag = match ev {
                EventKind::ActionStarted(_)   => "-",
                EventKind::ActionCompleted(_) => "+",
                EventKind::ActionFailed(_)    => "!",
                EventKind::Observation(_)     => ".",
            };
            out.push_str(&format!("{} {}\n", tag, ev.as_text()));
        }
    }
    out.push('\n');

    out.push_str(
        "You can see the room in the attached image. The small + at the center is where \
         your arm will aim when you grab. Choose ONE action as JSON:\n  \
         {\"action\":\"walk_forward\",\"meters\":<number>}  (negative = backward, clamped ±3m)\n  \
         {\"action\":\"turn\",\"degrees\":<number>}          (positive = right, clamped ±180°)\n  \
         {\"action\":\"pitch\",\"degrees\":<number>}         (positive = up, accumulating, clamped ±60°)\n  \
         {\"action\":\"grab\"}                                (attach closest in-reach object to hand)\n  \
         {\"action\":\"drop\"}                                (release held)\n  \
         {\"action\":\"place\"}                               (lower held, release on contact)\n  \
         {\"action\":\"rotate_held\",\"degrees\":<number>}   (rotate held on Y)\n  \
         {\"action\":\"wait\"}",
    );

    out
}
```

- [ ] **Step 3: Verify build**

Run: `cargo build && cargo test`
Expected: compiles; perception tests are gone (−15 test count), remaining tests pass.

- [ ] **Step 4: Commit**

```bash
git add src/npc/perception.rs tests/perception_test.rs
git commit -m "feat: stripped embodied prompt; delete obsolete perception tests"
```

---

## Task 19: Debug overlay — show thinking with T toggle

**Files:**
- Modify: `src/ui/debug_overlay.rs`
- Modify: `src/main.rs`

- [ ] **Step 1: Update the overlay to render thinking**

Replace the ENTIRE contents of `src/ui/debug_overlay.rs` with:

```rust
use bevy::prelude::*;

use crate::npc::components::{Brain, Goal, Named};

#[derive(Component)]
pub struct DebugOverlayText;

/// When true, overlay shows the full `last_thinking` trace. Toggled by the `T` key.
#[derive(Resource, Default)]
pub struct OverlayExpanded(pub bool);

const THINKING_PREVIEW_CHARS: usize = 200;

pub fn spawn_overlay(mut commands: Commands) {
    commands.spawn((
        Text::new("(waiting for brain…)"),
        TextFont { font_size: 14.0, ..default() },
        TextColor(Color::srgb(0.9, 0.9, 0.9)),
        Node {
            position_type: PositionType::Absolute,
            bottom: Val::Px(10.0),
            left: Val::Px(10.0),
            max_width: Val::Px(640.0),
            ..default()
        },
        DebugOverlayText,
    ));
}

pub fn toggle_overlay_expansion_system(
    keys: Res<ButtonInput<KeyCode>>,
    mut expanded: ResMut<OverlayExpanded>,
) {
    if keys.just_pressed(KeyCode::KeyT) {
        expanded.0 = !expanded.0;
    }
}

pub fn update_overlay(
    brains: Query<(&Named, &Brain, &Goal)>,
    mut labels: Query<&mut Text, With<DebugOverlayText>>,
    expanded: Res<OverlayExpanded>,
) {
    let Ok(mut text) = labels.single_mut() else { return; };
    let mut lines: Vec<String> = Vec::new();
    for (name, brain, goal) in brains.iter() {
        lines.push(name.0.clone());
        lines.push(format!("  goal: {}", goal.0));
        lines.push(format!("  last: {}", brain.last_action_summary.as_deref().unwrap_or("-")));
        if let Some(thinking) = &brain.last_thinking {
            let trimmed = thinking.trim();
            if expanded.0 {
                lines.push(String::new());
                lines.push("thinking (T to collapse):".into());
                for line in trimmed.lines() {
                    lines.push(format!("  {}", line));
                }
            } else {
                let preview: String = trimmed.chars().take(THINKING_PREVIEW_CHARS).collect();
                let ellip = if trimmed.chars().count() > THINKING_PREVIEW_CHARS { "…" } else { "" };
                lines.push(format!("  think: {}{} (T to expand)", preview, ellip));
            }
        } else {
            lines.push("  think: -".into());
        }
    }
    if lines.is_empty() {
        text.0 = "(no autonomous NPCs — run with --autonomous)".into();
    } else {
        text.0 = lines.join("\n");
    }
}
```

- [ ] **Step 2: Register the new resource + toggle system**

In `src/main.rs`:

Add `.insert_resource(ui::debug_overlay::OverlayExpanded::default())` to the App builder.

Add `ui::debug_overlay::toggle_overlay_expansion_system` to the Update tuple (before `update_overlay`).

Final Update tuple becomes:
```rust
.add_systems(Update, (
    ui::camera::orbit_camera_system,
    ui::keyboard_harness::arrow_keys_drive_character,
    npc::motor::pitch_apply_system,
    vision::camera::fpv_camera_pitch_update_system,
    vision::capture::vision_capture_system,
    npc::motor::motor_system,
    npc::motor::rotate_held_apply_system,
    physics::arm_motor::arm_motor_system,
    brain_schedule_system,
    brain_poll_system,
    ui::debug_overlay::toggle_overlay_expansion_system,
    ui::debug_overlay::update_overlay,
).chain())
```

- [ ] **Step 3: Verify build**

Run: `cargo build && cargo test`
Expected: compiles; all tests pass.

- [ ] **Step 4: Commit**

```bash
git add src/ui/debug_overlay.rs src/main.rs
git commit -m "feat: overlay shows thinking trace with T toggle"
```

---

## Task 20: Delete obsolete modules + tests

**Files:**
- Delete: `src/npc/motor_fsm.rs`
- Delete: `src/npc/steering.rs`
- Delete: `tests/fsm_test.rs`
- Delete: `tests/steering_test.rs`
- Delete: `tests/entity_lookup_test.rs`
- Modify: `src/npc/mod.rs`
- Modify: `src/npc/components.rs`
- Modify: `src/npc/motor.rs`
- Modify: `src/physics/character.rs`
- Modify: `src/npc/actions.rs`

- [ ] **Step 1: Remove old modules from `src/npc/mod.rs`**

Current content includes `pub mod motor_fsm;` and `pub mod steering;`. Remove both lines. Final content:

```rust
pub mod actions;
pub mod arm_fsm;
pub mod brain;
pub mod components;
pub mod embodied_math;
pub mod ik;
pub mod locomotion_fsm;
pub mod motor;
pub mod perception;
```

- [ ] **Step 2: Delete the obsolete source files**

```bash
git rm src/npc/motor_fsm.rs
git rm src/npc/steering.rs
git rm tests/fsm_test.rs
git rm tests/steering_test.rs
git rm tests/entity_lookup_test.rs
```

(`tests/perception_test.rs` was already deleted in Task 18.)

- [ ] **Step 3: Remove `MotorState` from components.rs**

`MotorState` is still referenced by the stub in `motor.rs` (via the old bridge) and the keyboard harness. Safe to remove now that Task 9 handles locomotion via `LocomotionState`.

First, in `src/npc/motor.rs`, remove the `MotorState` import and the `MotorState` query field + the bridge assignment. The remaining Task-9 content uses `LocomotionState` for everything. The old stubbed use of `motor_state` as a bridge is no longer needed since keyboard_harness no longer reads it.

Concretely in `src/npc/motor.rs`, in the `use crate::npc::components::{...}` line, remove `MotorState`. In the `chars: Query<...>` tuple, remove `&mut MotorState,`. In the `for` destructuring, remove `mut motor_state,`. Remove the lines that assign `*motor_state = ...`.

Then in `src/physics/character.rs`, remove `MotorState` from the imports line (top of file) and remove `MotorState::default(),` from the body spawn tuple.

Then in `src/npc/components.rs`, delete these lines:

```rust
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub enum MotorState {
    Idle,
    Walking,
    Reaching,
    Gripping,
    Holding,
}

impl Default for MotorState {
    fn default() -> Self { MotorState::Idle }
}
```

- [ ] **Step 4: Remove `find_entity_by_name` from actions.rs**

No call site remains after Task 5 and Task 17. Open `src/npc/actions.rs` and delete these lines:

```rust
// Retain the tiny pure helper used by the old grab-by-name flow; it's harmless and
// some downstream code may still touch it during the migration. We'll evaluate
// removing it in the cleanup task.
#[allow(dead_code)]
pub fn find_entity_by_name(pairs: &[(Entity, &str)], name: &str) -> Option<Entity> {
    pairs.iter().find(|(_, n)| *n == name).map(|(e, _)| *e)
}

// Silence the unused import warning for Vec3 (kept for a potential re-add in Phase 4).
const _UNUSED_VEC3: fn() -> Vec3 = || Vec3::ZERO;
```

Also remove these now-unused imports at the top of `src/npc/actions.rs`:
```rust
use bevy::math::Vec3;
use bevy::prelude::Entity;
```

- [ ] **Step 5: Verify build + tests**

Run: `cargo build && cargo test`
Expected: compiles. Remaining: `embodied_math_test` (12) + `locomotion_fsm_test` (8) + `arm_fsm_test` (9) + `ik_test` (3) + `crosshair_test` (2) + `jpeg_encode_test` (2) + lib `actions` (~9) = ~45.

- [ ] **Step 6: Commit**

```bash
git add -A
git commit -m "chore: delete motor_fsm, steering, stale tests; retire MotorState; remove find_entity_by_name"
```

---

## Task 21: CLI default — think_interval 3.0 → 7.0

**Files:**
- Modify: `src/cli.rs`

- [ ] **Step 1: Change the default**

In `src/cli.rs`, change the `Cli` struct's `think_interval_secs`:

```rust
#[arg(long, default_value_t = 7.0)]
pub think_interval_secs: f32,
```

- [ ] **Step 2: Verify**

Run: `cargo build && ./target/debug/npc_sandbox --help | grep think`
Expected: help text shows `[default: 7]`.

- [ ] **Step 3: Commit**

```bash
git add src/cli.rs
git commit -m "chore: default think_interval_secs 3.0 → 7.0 for vision + thinking"
```

---

## Task 22: Embodied manual keyboard controls

**Files:**
- Modify: `src/ui/keyboard_harness.rs`
- Modify: `src/main.rs`

Testing-without-LLM path: the user drives Alice with WASDQZEF directly through the same `Intent` pipeline the LLM uses.

- [ ] **Step 1: Replace keyboard_harness**

Replace the ENTIRE contents of `src/ui/keyboard_harness.rs` with:

```rust
use bevy::prelude::*;

use crate::npc::components::{Character, Intent};

/// Hold-to-move embodied manual controls.
/// W/S: walk forward/backward (issued every frame while held)
/// A/D: turn left/right
/// Q/Z: pitch up/down (one-shot per key press)
/// E: grab, R: drop, F: place (one-shot)
pub fn embodied_manual_controls(
    keys: Res<ButtonInput<KeyCode>>,
    mut q: Query<&mut Intent, With<Character>>,
) {
    // Determine the "most recent" intent we want to emit this frame.
    // Priority: one-shots first, then continuous.
    let mut one_shot: Option<Intent> = None;
    if keys.just_pressed(KeyCode::KeyQ) {
        one_shot = Some(Intent::Pitch { degrees: 10.0 });
    } else if keys.just_pressed(KeyCode::KeyZ) {
        one_shot = Some(Intent::Pitch { degrees: -10.0 });
    } else if keys.just_pressed(KeyCode::KeyE) {
        one_shot = Some(Intent::Grab);
    } else if keys.just_pressed(KeyCode::KeyR) {
        one_shot = Some(Intent::Drop);
    } else if keys.just_pressed(KeyCode::KeyF) {
        one_shot = Some(Intent::Place);
    }

    let mut continuous: Option<Intent> = None;
    if keys.pressed(KeyCode::KeyW) {
        continuous = Some(Intent::WalkForward { meters: 0.5 });
    } else if keys.pressed(KeyCode::KeyS) {
        continuous = Some(Intent::WalkForward { meters: -0.5 });
    } else if keys.pressed(KeyCode::KeyA) {
        continuous = Some(Intent::Turn { degrees: -15.0 });
    } else if keys.pressed(KeyCode::KeyD) {
        continuous = Some(Intent::Turn { degrees: 15.0 });
    }

    let to_emit = one_shot.or(continuous);
    if let Some(intent) = to_emit {
        for mut existing in q.iter_mut() {
            if matches!(*existing, Intent::Idle) {
                *existing = intent.clone();
            }
        }
    }
}
```

Note: the continuous actions (W/A/S/D) fire `walk_forward 0.5m` or `turn 15°` *whenever Intent is Idle*, creating a stream of short actions. The motor completes each before the next fires because of the `Intent::Idle` gate.

- [ ] **Step 2: Swap the system registration in main.rs**

In `src/main.rs`, replace `ui::keyboard_harness::arrow_keys_drive_character` with `ui::keyboard_harness::embodied_manual_controls` in the Update tuple.

- [ ] **Step 3: Verify**

Run: `cargo build && cargo test`
Expected: compiles, tests pass.

Quick sanity: `timeout 2 ./target/debug/npc_sandbox` opens a window, closes after 2s. No panic.

- [ ] **Step 4: Commit**

```bash
git add src/ui/keyboard_harness.rs src/main.rs
git commit -m "feat: embodied manual controls (WASDQZEF)"
```

---

## Task 23: Final smoke test — manual + autonomous

**Files:** none (verification only)

- [ ] **Step 1: Manual mode sanity**

Run: `cargo run`

- [ ] Press `W` — Alice should walk forward.
- [ ] Press `A` — Alice should turn left; FPV camera turns with her.
- [ ] Press `D` — Alice turns right.
- [ ] Press `Q` — Alice's head pitches up (camera tilts up).
- [ ] Press `Z` — Alice's head pitches down.
- [ ] Approach a block, pitch toward it, press `E` — arm extends, block should attach if close.
- [ ] Press `R` — block drops.
- [ ] Grab a block, press `F` — block lowers to ground.
- [ ] Close window cleanly.

If any of these fail visibly, note the failure and iterate before moving to autonomous mode.

- [ ] **Step 2: Autonomous mode sanity**

Ensure Ollama is running with `gemma4:e4b` pulled.

Run: `cargo run -- --autonomous`

- [ ] `[ollama] reachable at http://localhost:11434` prints at startup.
- [ ] Within ~7s, the overlay shows a thinking preview and a "last: decided: …" line.
- [ ] Alice performs embodied actions (turning, walking) according to Gemma's choices.
- [ ] Press `T` — overlay expands to show full thinking trace.
- [ ] Press `T` again — overlay collapses.
- [ ] At least once in ~2 minutes Alice should grab a block via vision-aimed `grab`.

If grab never succeeds: check the overlay for "grab: nothing in reach" failures. Gemma may be issuing grabs when the crosshair isn't aimed at a block. This is expected on first runs — we can iterate on the prompt or add grabbable-entity labels in a follow-up.

- [ ] **Step 3: Failure modes**

Stop Ollama:
```bash
pkill ollama
```

- [ ] Overlay `last: llm error: …` appears.
- [ ] Alice goes `Idle`.
- [ ] No crash.

Restart Ollama; Alice recovers on next tick.

- [ ] **Step 4: All tests pass**

Run: `cargo test`
Expected: all suites pass (~45 tests).

- [ ] **Step 5: Tag phase completion**

```bash
git commit --allow-empty -m "chore: phase 3 complete — embodied FPV NPC control"
git tag phase-3
```

---

## Summary

After Phase 3 you have:

- 8 embodied actions (`walk_forward`, `turn`, `pitch`, `grab`, `drop`, `place`, `rotate_held`, `wait`) driving a body that can rotate around Y.
- `HeadPitch` component + parented FPV camera that reflects head tilt.
- Two parallel FSMs (`LocomotionState`, `ArmState`) replacing Phase 2's conflated `MotorState`.
- Offscreen 512×512 FPV render target, JPEG encoded with crosshair overlay, sent to Ollama multimodal.
- `LlmProvider` trait returns `ChatOutput { action, thinking }`; `OllamaProvider` runs with `think: true`.
- Debug overlay shows Gemma's thinking trace with `T` toggle.
- Stripped text prompt (identity + state + events); vision carries spatial reasoning.
- Manual keyboard controls (WASDQZEF) exercise the same pipeline as the LLM.

**Out of scope, to be planned as Phase 4+:**

- Second NPC + `say` action + speech routing.
- Sub-decimeter precision placement + planning layer (GOAP).
- Scene generation, user chat input, drag-and-poke.
- Left arm control, ragdoll dynamics, stumble reflex.
- Entity-label overlay on grabbables (if Gemma struggles to recognize colors).
- Minimap inset in FPV image.
