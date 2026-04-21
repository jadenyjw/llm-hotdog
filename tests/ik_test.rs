use npc_sandbox::npc::ik::{solve_two_bone_ik, IkResult};
use bevy::math::Vec3;

#[test]
fn reaches_target_within_range() {
    let shoulder = Vec3::new(0.0, 1.5, 0.0);
    let target = Vec3::new(0.8, 1.5, 0.0);
    let pole = Vec3::new(0.0, 0.0, 1.0);

    let IkResult { elbow, reachable } = solve_two_bone_ik(shoulder, target, 0.5, 0.5, pole);

    assert!(reachable, "target within sum of bone lengths should be reachable");
    assert!(elbow.z > 0.0, "elbow should bend toward pole");
    assert!((shoulder.distance(elbow) - 0.5).abs() < 0.01);
}

#[test]
fn unreachable_target_returns_reachable_false() {
    let shoulder = Vec3::ZERO;
    let target = Vec3::new(5.0, 0.0, 0.0);
    let pole = Vec3::Y;

    let IkResult { reachable, .. } = solve_two_bone_ik(shoulder, target, 0.5, 0.5, pole);

    assert!(!reachable);
}

#[test]
fn fully_extended_when_at_max_reach() {
    let shoulder = Vec3::ZERO;
    let target = Vec3::new(1.0, 0.0, 0.0);
    let pole = Vec3::Y;

    let IkResult { elbow, reachable } = solve_two_bone_ik(shoulder, target, 0.5, 0.5, pole);
    assert!(reachable);
    assert!((elbow - Vec3::new(0.5, 0.0, 0.0)).length() < 0.02);
}
