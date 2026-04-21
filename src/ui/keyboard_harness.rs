use bevy::prelude::*;
use bevy_rapier3d::prelude::*;

use crate::npc::components::{Character, Intent, MotorState};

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

pub fn left_click_sets_walk_intent(
    mouse: Res<ButtonInput<MouseButton>>,
    windows: Query<&Window>,
    cameras: Query<(&Camera, &GlobalTransform)>,
    rapier: ReadRapierContext,
    mut chars: Query<&mut Intent, With<Character>>,
) {
    if !mouse.just_pressed(MouseButton::Left) { return; }

    let Ok(window) = windows.single() else { return; };
    let Some(cursor) = window.cursor_position() else { return; };
    let Ok((camera, cam_tf)) = cameras.single() else { return; };
    let Ok(ray) = camera.viewport_to_world(cam_tf, cursor) else { return; };

    let Ok(ctx) = rapier.single() else { return; };

    let Some((_entity, toi)) = ctx.cast_ray(
        ray.origin,
        *ray.direction,
        100.0,
        true,
        QueryFilter::default(),
    ) else { return; };

    let hit = ray.origin + *ray.direction * toi;

    for mut intent in chars.iter_mut() {
        *intent = Intent::WalkTo { target: hit, stop_within: 0.2 };
    }
}
