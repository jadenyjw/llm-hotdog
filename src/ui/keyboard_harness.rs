use bevy::prelude::*;
use bevy_rapier3d::prelude::*;

use crate::npc::components::{Character, MotorState};

pub fn arrow_keys_drive_character(
    keys: Res<ButtonInput<KeyCode>>,
    mut q: Query<(&Character, &MotorState, &mut Velocity)>,
) {
    let mut dir = Vec3::ZERO;
    if keys.pressed(KeyCode::ArrowUp) { dir.z -= 1.0; }
    if keys.pressed(KeyCode::ArrowDown) { dir.z += 1.0; }
    if keys.pressed(KeyCode::ArrowLeft) { dir.x -= 1.0; }
    if keys.pressed(KeyCode::ArrowRight) { dir.x += 1.0; }

    let dir = dir.normalize_or_zero();

    for (ch, state, mut vel) in q.iter_mut() {
        if !matches!(state, MotorState::Idle) {
            continue;
        }
        vel.linvel.x = dir.x * ch.max_speed;
        vel.linvel.z = dir.z * ch.max_speed;
    }
}
