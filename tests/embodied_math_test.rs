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
fn head_forward_body_rotated_right_points_positive_x() {
    // Codebase convention: right turn = yaw decreases, i.e. Quat::from_rotation_y(-π/2).
    // In Bevy/glam, that rotation applied to -Z produces +X (the body's original right side).
    let body = Quat::from_rotation_y(-FRAC_PI_2);
    let fwd = head_forward(body, 0.0);
    assert!(approx(fwd, Vec3::X), "got {:?}", fwd);
}

#[test]
fn head_forward_pitched_down_tilts_y_negative() {
    let fwd = head_forward(Quat::IDENTITY, -FRAC_PI_2);
    // Looking straight down: forward becomes world -Y.
    assert!((fwd - Vec3::NEG_Y).length() < 1e-3, "got {:?}", fwd);
}

#[test]
fn shoulder_world_zero_rotation_is_local_offset() {
    let body_pos = Vec3::ZERO;
    let shoulder = shoulder_world(body_pos, Quat::IDENTITY);
    assert!(approx(shoulder, Vec3::new(0.35, 0.4, 0.0)));
}

#[test]
fn shoulder_world_body_rotated_right_swings_shoulder_to_positive_z() {
    // After a right turn by 90° (body yaw = -π/2), local +X rotates to world +Z, so the
    // right shoulder (local +0.35 X) lands at world +0.35 Z.
    let body = Quat::from_rotation_y(-FRAC_PI_2);
    let shoulder = shoulder_world(Vec3::ZERO, body);
    assert!(approx(shoulder, Vec3::new(0.0, 0.4, 0.35)), "got {:?}", shoulder);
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
    // 1.0 rad ≈ 57.3° is under the 60° limit; adding 10° would push past it → clamp to limit.
    assert_eq!(clamp_head_pitch(1.0, 10.0_f32.to_radians(), limit), limit);
    assert_eq!(clamp_head_pitch(-1.0, -10.0_f32.to_radians(), limit), -limit);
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
    let current = Vec3::new(0.0, 0.0, 0.6); // moved backward (opposite of forward)
    let forward = Vec3::NEG_Z;
    let (traveled, done) = walk_progress(start, current, -0.5, forward);
    // signed_dir = -NEG_Z = +Z, delta dot +Z = 0.6 → traveled 0.6, done vs |−0.5| = 0.5.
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
    // Right turn: yaw decreases from 0 to -π/2. Target +90° (right). Expected turned ≈ 90°.
    let start = 0.0;
    let current = -FRAC_PI_2;
    let (turned, done) = turn_progress(start, current, 90.0);
    assert!((turned - 90.0).abs() < 1e-2, "got {}", turned);
    assert!(done);
}

#[test]
fn turn_progress_wraps_around_pi() {
    // Start near +π, end just past -π — shortest path is a small left turn
    // (yaw INCREASED by 0.2 rad, crossing through ±π). Target -15° (left turn).
    let start = std::f32::consts::PI - 0.1;
    let current = -std::f32::consts::PI + 0.1;
    let (turned, _done) = turn_progress(start, current, -15.0);
    // Real rotation ≈ 0.2 rad ≈ 11.5°, left direction (yaw increased).
    assert!(turned < 20.0 && turned > 8.0, "got {}", turned);
}
