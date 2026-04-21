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

pub fn right_click_sets_grab_intent(
    mouse: Res<ButtonInput<MouseButton>>,
    windows: Query<&Window>,
    cameras: Query<(&Camera, &GlobalTransform)>,
    rapier: ReadRapierContext,
    chars: Query<Entity, With<Character>>,
    mut intents: Query<&mut Intent>,
) {
    if !mouse.just_pressed(MouseButton::Right) { return; }
    let Ok(window) = windows.single() else { return; };
    let Some(cursor) = window.cursor_position() else { return; };
    let Ok((camera, cam_tf)) = cameras.single() else { return; };
    let Ok(ray) = camera.viewport_to_world(cam_tf, cursor) else { return; };
    let Ok(ctx) = rapier.single() else { return; };

    let Some((hit_entity, _toi)) = ctx.cast_ray(
        ray.origin,
        *ray.direction,
        100.0,
        true,
        QueryFilter::default(),
    ) else { return; };

    if chars.get(hit_entity).is_ok() { return; }

    for ch in chars.iter() {
        if let Ok(mut intent) = intents.get_mut(ch) {
            *intent = Intent::Grab { target: hit_entity };
        }
    }
}

pub fn q_issues_drop(
    keys: Res<ButtonInput<KeyCode>>,
    mut intents: Query<&mut Intent, With<Character>>,
) {
    if !keys.just_pressed(KeyCode::KeyQ) { return; }
    for mut intent in intents.iter_mut() {
        *intent = Intent::Drop;
    }
}
