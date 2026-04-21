use bevy::prelude::Entity;
use npc_sandbox::npc::actions::find_entity_by_name;

#[test]
fn finds_existing_name() {
    let e1 = Entity::from_bits(1);
    let e2 = Entity::from_bits(2);
    let pairs = vec![(e1, "alice"), (e2, "blue_block")];
    assert_eq!(find_entity_by_name(&pairs, "blue_block"), Some(e2));
    assert_eq!(find_entity_by_name(&pairs, "alice"), Some(e1));
}

#[test]
fn missing_name_returns_none() {
    let e1 = Entity::from_bits(1);
    let pairs = vec![(e1, "alice")];
    assert_eq!(find_entity_by_name(&pairs, "bob"), None);
}

#[test]
fn empty_list_returns_none() {
    let pairs: Vec<(Entity, &str)> = vec![];
    assert_eq!(find_entity_by_name(&pairs, "anything"), None);
}

#[test]
fn case_sensitive() {
    let e1 = Entity::from_bits(1);
    let pairs = vec![(e1, "Alice")];
    assert_eq!(find_entity_by_name(&pairs, "alice"), None);
    assert_eq!(find_entity_by_name(&pairs, "Alice"), Some(e1));
}
