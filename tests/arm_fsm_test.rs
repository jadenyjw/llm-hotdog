use npc_sandbox::npc::arm_fsm::{transition_arm, ArmInput};
use npc_sandbox::npc::components::{ArmState, Intent};

fn input(intent: Intent, proximity_hit: bool, reach_timeout: bool, place_contact: bool, place_timeout: bool) -> ArmInput {
    ArmInput { intent, proximity_hit, reach_timeout, place_contact, place_timeout }
}

#[test]
fn empty_with_grab_enters_reaching() {
    let s = transition_arm(ArmState::Empty, &input(Intent::Grab, false, false, false, false));
    assert_eq!(s, ArmState::Reaching);
}

#[test]
fn reaching_with_proximity_hit_enters_gripping() {
    let s = transition_arm(ArmState::Reaching, &input(Intent::Grab, true, false, false, false));
    assert_eq!(s, ArmState::Gripping);
}

#[test]
fn reaching_timeout_returns_to_empty() {
    let s = transition_arm(ArmState::Reaching, &input(Intent::Grab, false, true, false, false));
    assert_eq!(s, ArmState::Empty);
}

#[test]
fn gripping_always_advances_to_holding() {
    for intent in [Intent::Idle, Intent::Grab, Intent::WalkForward { meters: 1.0 }] {
        let s = transition_arm(ArmState::Gripping, &input(intent, false, false, false, false));
        assert_eq!(s, ArmState::Holding);
    }
}

#[test]
fn holding_with_drop_empties() {
    let s = transition_arm(ArmState::Holding, &input(Intent::Drop, false, false, false, false));
    assert_eq!(s, ArmState::Empty);
}

#[test]
fn holding_with_place_enters_placing() {
    let s = transition_arm(ArmState::Holding, &input(Intent::Place, false, false, false, false));
    assert_eq!(s, ArmState::Placing);
}

#[test]
fn placing_contact_returns_to_empty() {
    let s = transition_arm(ArmState::Placing, &input(Intent::Place, false, false, true, false));
    assert_eq!(s, ArmState::Empty);
}

#[test]
fn placing_timeout_returns_to_empty() {
    let s = transition_arm(ArmState::Placing, &input(Intent::Place, false, false, false, true));
    assert_eq!(s, ArmState::Empty);
}

#[test]
fn locomotion_intents_do_not_disturb_holding() {
    let s = transition_arm(
        ArmState::Holding,
        &input(Intent::WalkForward { meters: 1.0 }, false, false, false, false),
    );
    assert_eq!(s, ArmState::Holding);
}
