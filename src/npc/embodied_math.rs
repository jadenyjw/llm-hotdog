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
/// Convention: positive `target_degrees` means a right turn (yaw decreases),
/// which matches the body yaw convention used by the motor system.
pub fn turn_progress(
    start_yaw: f32,
    current_yaw: f32,
    target_degrees: f32,
) -> (f32, bool) {
    // Shortest signed angular delta in (-π, π] via atan2 identity.
    let raw = start_yaw - current_yaw;
    let delta = f32::atan2(raw.sin(), raw.cos());
    // Positive-degrees target → yaw decreased (right turn) → positive delta is progress.
    let signed_delta_deg = delta.to_degrees() * target_degrees.signum();
    let turned = signed_delta_deg.max(0.0);
    let done = turned >= target_degrees.abs();
    (turned, done)
}
