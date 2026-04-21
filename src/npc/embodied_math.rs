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

/// Per-frame signed progress of a turn action, in degrees.
///
/// Returns how far the body rotated toward `target_degrees` since `prev_yaw`, as a
/// signed quantity: positive = progress, negative = regression. Caller accumulates
/// the returned step across frames and compares the running total against
/// `target_degrees.abs()` to detect completion.
///
/// The atan2 shortest-angle identity assumes `|current − prev| < π`, which holds
/// for any realistic per-frame angular velocity. Accumulating incremental steps
/// this way (rather than comparing start vs current directly) correctly handles
/// targets at exactly ±180°, where a single comparison would ambiguously flip
/// sign the moment the body crosses ±π.
///
/// Convention: positive `target_degrees` = right turn (yaw decreases).
pub fn turn_progress(prev_yaw: f32, current_yaw: f32, target_degrees: f32) -> f32 {
    let raw = current_yaw - prev_yaw;
    let step_rad = f32::atan2(raw.sin(), raw.cos());
    step_rad.to_degrees() * -target_degrees.signum()
}
