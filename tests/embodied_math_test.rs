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
fn turn_progress_zero_delta_is_zero_step() {
    let step = turn_progress(0.0, 0.0, 90.0);
    assert!(step.abs() < 1e-4);
}

#[test]
fn turn_progress_right_turn_step_is_positive() {
    // Right turn: yaw decreases from 0 to -π/2. Target +90° (right).
    // Per-frame (or whole) step from prev=0 to current=-π/2 should report +90°.
    let step = turn_progress(0.0, -FRAC_PI_2, 90.0);
    assert!((step - 90.0).abs() < 1e-2, "got {}", step);
}

#[test]
fn turn_progress_left_turn_step_is_positive() {
    // Left turn target: prev=0, current=+π/2 (yaw increased). Target -90° (left).
    // Progress toward a negative target from a positive yaw delta → positive step.
    let step = turn_progress(0.0, FRAC_PI_2, -90.0);
    assert!((step - 90.0).abs() < 1e-2, "got {}", step);
}

#[test]
fn turn_progress_wraps_across_pi() {
    // Prev just below +π, current just past -π — shortest path is a small left turn
    // (yaw INCREASED by 0.2 rad across the wrap). Target -15° (left) → progress +11.5°.
    let prev = std::f32::consts::PI - 0.1;
    let current = -std::f32::consts::PI + 0.1;
    let step = turn_progress(prev, current, -15.0);
    assert!((step - 11.5).abs() < 1.0, "got {}", step);
}

#[test]
fn turn_progress_accumulates_past_exact_180_via_overshoot() {
    // The bug this test guards: when a Turn {degrees: 180} right turn pushes yaw past
    // −π and wraps to +π − ε, a start-vs-current comparison flips sign and reports
    // zero progress, so the turn spins forever. The incremental accumulator must
    // keep adding ~2°/frame across the wrap so completion fires cleanly.
    let target = 180.0_f32;
    let step_rad = 2.0_f32.to_radians(); // 2° right-turn per frame
    let mut yaw = 0.0_f32;
    let mut acc = 0.0_f32;
    // 95 frames × 2°/frame = 190° — a comfortable overshoot past 180°. The yaw
    // trajectory passes through −π exactly on frame 90 and wraps to +π from frame
    // 91 onward, exercising the wraparound case the old implementation hit.
    for _ in 0..95 {
        let raw = yaw - step_rad;
        // Emulate Bevy's to_euler normalization to (−π, π].
        let new_yaw = f32::atan2(raw.sin(), raw.cos());
        acc += turn_progress(yaw, new_yaw, target);
        yaw = new_yaw;
    }
    assert!(acc >= 180.0, "accumulator must complete past 180°, got {}", acc);
    assert!(acc < 200.0, "should not overcount, got {}", acc);
}
