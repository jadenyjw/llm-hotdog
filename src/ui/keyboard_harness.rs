use bevy::prelude::*;

use crate::npc::components::{Character, Intent};

/// Hold-to-move embodied manual controls.
/// W/S: walk forward/backward (issued every frame while held, gated by Intent::Idle)
/// A/D: turn left/right
/// Q/Z: pitch up/down (one-shot per key press)
/// E: grab, R: drop, F: place (one-shot)
pub fn embodied_manual_controls(
    keys: Res<ButtonInput<KeyCode>>,
    mut q: Query<&mut Intent, With<Character>>,
) {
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
