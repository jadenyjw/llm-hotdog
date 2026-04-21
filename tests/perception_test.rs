use bevy::math::Vec3;
use npc_sandbox::npc::perception::{select_salient, EntitySnapshot, MAX_SALIENT};

fn snap(name: &str, pos: Vec3, vel: Vec3, goal_tagged: bool) -> EntitySnapshot {
    EntitySnapshot { name: name.into(), position: pos, velocity: vel, goal_tagged }
}

#[test]
fn selects_nearby_and_drops_far_ones() {
    let npc_pos = Vec3::ZERO;
    let entities = vec![
        snap("near", Vec3::new(1.0, 0.0, 0.0), Vec3::ZERO, false),
        snap("far", Vec3::new(20.0, 0.0, 0.0), Vec3::ZERO, false),
    ];
    let selected = select_salient(npc_pos, &entities);
    assert_eq!(selected.len(), 1);
    assert_eq!(selected[0].name, "near");
}

#[test]
fn includes_moving_entities_even_if_far() {
    let npc_pos = Vec3::ZERO;
    let entities = vec![
        snap("far_static", Vec3::new(20.0, 0.0, 0.0), Vec3::ZERO, false),
        snap("far_moving", Vec3::new(20.0, 0.0, 0.0), Vec3::new(0.5, 0.0, 0.0), false),
    ];
    let selected = select_salient(npc_pos, &entities);
    assert_eq!(selected.len(), 1);
    assert_eq!(selected[0].name, "far_moving");
}

#[test]
fn includes_goal_tagged_even_if_far_and_static() {
    let npc_pos = Vec3::ZERO;
    let entities = vec![
        snap("far_goal", Vec3::new(20.0, 0.0, 0.0), Vec3::ZERO, true),
    ];
    let selected = select_salient(npc_pos, &entities);
    assert_eq!(selected.len(), 1);
    assert_eq!(selected[0].name, "far_goal");
}

#[test]
fn caps_at_max_salient() {
    let npc_pos = Vec3::ZERO;
    let entities: Vec<_> = (0..(MAX_SALIENT as i32 + 5))
        .map(|i| snap(&format!("e{}", i), Vec3::new(i as f32 * 0.1, 0.0, 0.0), Vec3::ZERO, false))
        .collect();
    let selected = select_salient(npc_pos, &entities);
    assert_eq!(selected.len(), MAX_SALIENT);
}

#[test]
fn moving_entities_lifted_to_top() {
    let npc_pos = Vec3::ZERO;
    let entities = vec![
        snap("near_static", Vec3::new(1.0, 0.0, 0.0), Vec3::ZERO, false),
        snap("far_moving", Vec3::new(5.0, 0.0, 0.0), Vec3::new(0.5, 0.0, 0.0), false),
    ];
    let selected = select_salient(npc_pos, &entities);
    assert_eq!(selected[0].name, "far_moving");
    assert_eq!(selected[1].name, "near_static");
}

use npc_sandbox::npc::perception::describe_relative_xz;

#[test]
fn describes_directly_in_front() {
    let s = describe_relative_xz(Vec3::new(0.0, 0.0, 2.0));
    assert!(s.contains("in front"));
    assert!(s.contains("2m") || s.contains("2.0m"));
}

#[test]
fn describes_to_the_right() {
    let s = describe_relative_xz(Vec3::new(3.0, 0.0, 0.0));
    assert!(s.contains("right"));
}

#[test]
fn describes_to_the_left() {
    let s = describe_relative_xz(Vec3::new(-3.0, 0.0, 0.0));
    assert!(s.contains("left"));
}

#[test]
fn describes_behind() {
    let s = describe_relative_xz(Vec3::new(0.0, 0.0, -2.0));
    assert!(s.contains("behind"));
}

#[test]
fn describes_diagonals() {
    let s = describe_relative_xz(Vec3::new(2.0, 0.0, 2.0));
    assert!(s.contains("front-right") || (s.contains("front") && s.contains("right")));
}

#[test]
fn ignores_y_axis() {
    let s1 = describe_relative_xz(Vec3::new(0.0, 0.0, 2.0));
    let s2 = describe_relative_xz(Vec3::new(0.0, 5.0, 2.0));
    assert_eq!(s1, s2);
}
