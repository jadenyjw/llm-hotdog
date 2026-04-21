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
        let desired = dir * ch.max_speed;
        // Preserve vertical velocity (gravity, jumps) and only drive horizontal.
        vel.linvel.x = desired.x;
        vel.linvel.z = desired.z;
    }
}
