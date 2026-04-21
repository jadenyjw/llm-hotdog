use npc_sandbox::npc::steering::seek;
use bevy::math::Vec3;

#[test]
fn seek_full_speed_when_far() {
    let pos = Vec3::ZERO;
    let target = Vec3::new(10.0, 0.0, 0.0);
    let v = seek(pos, target, 3.0, 1.0);
    assert!((v.length() - 3.0).abs() < 0.01);
    assert!(v.x > 2.9);
}

#[test]
fn seek_slows_inside_braking_radius() {
    let pos = Vec3::ZERO;
    let target = Vec3::new(0.5, 0.0, 0.0); // half of braking radius 1.0
    let v = seek(pos, target, 3.0, 1.0);
    assert!(v.length() < 3.0);
    assert!(v.length() > 0.5);
}

#[test]
fn seek_zero_at_target() {
    let pos = Vec3::new(1.0, 0.0, 0.0);
    let target = Vec3::new(1.0, 0.0, 0.0);
    let v = seek(pos, target, 3.0, 1.0);
    assert!(v.length() < 0.01);
}

#[test]
fn seek_ignores_vertical_axis() {
    let pos = Vec3::new(0.0, 2.0, 0.0);
    let target = Vec3::new(5.0, 0.0, 0.0);
    let v = seek(pos, target, 3.0, 1.0);
    assert!(v.y.abs() < 0.01, "y should be zero; character walks on floor");
}
