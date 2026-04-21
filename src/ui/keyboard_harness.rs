use bevy::prelude::*;

use crate::npc::components::{Character, HeadPitch, Intent};

/// Hold-to-move embodied manual controls.
/// W/S: walk forward/backward (issued while held; released clears intent)
/// A/D: turn left/right (same)
/// Q/Z: pitch up/down (one-shot per key press, directly mutates HeadPitch so it
///       works even while walking — does NOT go through Intent)
/// E: grab, R: drop, F: place (one-shot, via Intent)
///
/// Large meters/degrees on continuous actions avoid the 1-frame velocity dip that would
/// happen if the motor completed a short walk mid-hold; release cleanly resets to Idle.
pub fn embodied_manual_controls(
    keys: Res<ButtonInput<KeyCode>>,
    mut chars: Query<(&mut Intent, &mut HeadPitch), With<Character>>,
) {
    // Pitch delta (radians) — applied directly to HeadPitch so locomotion isn't interrupted.
    const PITCH_STEP_DEG: f32 = 15.0;
    const PITCH_LIMIT_DEG: f32 = 60.0;
    let mut pitch_delta = 0.0_f32;
    if keys.just_pressed(KeyCode::KeyQ) { pitch_delta += PITCH_STEP_DEG.to_radians(); }
    if keys.just_pressed(KeyCode::KeyZ) { pitch_delta -= PITCH_STEP_DEG.to_radians(); }

    // One-shot intent actions (grab/drop/place).
    let mut one_shot: Option<Intent> = None;
    if keys.just_pressed(KeyCode::KeyE) {
        one_shot = Some(Intent::Grab);
    } else if keys.just_pressed(KeyCode::KeyR) {
        one_shot = Some(Intent::Drop);
    } else if keys.just_pressed(KeyCode::KeyF) {
        one_shot = Some(Intent::Place);
    }

    let mut continuous: Option<Intent> = None;
    if keys.pressed(KeyCode::KeyW) {
        continuous = Some(Intent::WalkForward { meters: 3.0 });
    } else if keys.pressed(KeyCode::KeyS) {
        continuous = Some(Intent::WalkForward { meters: -3.0 });
    } else if keys.pressed(KeyCode::KeyA) {
        continuous = Some(Intent::Turn { degrees: -180.0 });
    } else if keys.pressed(KeyCode::KeyD) {
        continuous = Some(Intent::Turn { degrees: 180.0 });
    }

    let walk_released = keys.just_released(KeyCode::KeyW) || keys.just_released(KeyCode::KeyS);
    let turn_released = keys.just_released(KeyCode::KeyA) || keys.just_released(KeyCode::KeyD);

    let to_emit = one_shot.or(continuous);
    let limit = PITCH_LIMIT_DEG.to_radians();
    for (mut existing, mut pitch) in chars.iter_mut() {
        if pitch_delta != 0.0 {
            pitch.0 = (pitch.0 + pitch_delta).clamp(-limit, limit);
        }
        if walk_released && matches!(*existing, Intent::WalkForward { .. }) {
            *existing = Intent::Idle;
        }
        if turn_released && matches!(*existing, Intent::Turn { .. }) {
            *existing = Intent::Idle;
        }
        if let Some(intent) = &to_emit {
            if matches!(*existing, Intent::Idle) {
                *existing = intent.clone();
            }
        }
    }
}
