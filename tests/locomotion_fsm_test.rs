use npc_sandbox::npc::components::{Intent, LocomotionState};
use npc_sandbox::npc::locomotion_fsm::{transition_locomotion, LocomotionInput};

fn input(intent: Intent, walk_done: bool, turn_done: bool, blocked: bool) -> LocomotionInput {
    LocomotionInput { intent, walk_done, turn_done, blocked_too_long: blocked }
}

#[test]
fn idle_with_walk_forward_enters_walking() {
    let s = transition_locomotion(
        LocomotionState::Idle,
        &input(Intent::WalkForward { meters: 1.0 }, false, false, false),
    );
    assert_eq!(s, LocomotionState::Walking);
}

#[test]
fn idle_with_turn_enters_turning() {
    let s = transition_locomotion(
        LocomotionState::Idle,
        &input(Intent::Turn { degrees: 90.0 }, false, false, false),
    );
    assert_eq!(s, LocomotionState::Turning);
}

#[test]
fn walking_done_returns_to_idle() {
    let s = transition_locomotion(
        LocomotionState::Walking,
        &input(Intent::WalkForward { meters: 1.0 }, true, false, false),
    );
    assert_eq!(s, LocomotionState::Idle);
}

#[test]
fn walking_blocked_returns_to_idle() {
    let s = transition_locomotion(
        LocomotionState::Walking,
        &input(Intent::WalkForward { meters: 1.0 }, false, false, true),
    );
    assert_eq!(s, LocomotionState::Idle);
}

#[test]
fn walking_with_new_turn_intent_flips_to_turning() {
    let s = transition_locomotion(
        LocomotionState::Walking,
        &input(Intent::Turn { degrees: 45.0 }, false, false, false),
    );
    assert_eq!(s, LocomotionState::Turning);
}

#[test]
fn turning_done_returns_to_idle() {
    let s = transition_locomotion(
        LocomotionState::Turning,
        &input(Intent::Turn { degrees: 45.0 }, false, true, false),
    );
    assert_eq!(s, LocomotionState::Idle);
}

#[test]
fn arm_only_intents_do_not_affect_locomotion_in_idle() {
    for intent in [Intent::Grab, Intent::Drop, Intent::Place, Intent::Idle] {
        let s = transition_locomotion(
            LocomotionState::Idle,
            &input(intent, false, false, false),
        );
        assert_eq!(s, LocomotionState::Idle);
    }
}

#[test]
fn arm_only_intents_keep_walking_until_done() {
    let s = transition_locomotion(
        LocomotionState::Walking,
        &input(Intent::Grab, false, false, false),
    );
    assert_eq!(s, LocomotionState::Walking);
}

#[test]
fn idle_intent_cancels_walking() {
    let s = transition_locomotion(
        LocomotionState::Walking,
        &input(Intent::Idle, false, false, false),
    );
    assert_eq!(s, LocomotionState::Idle);
}

#[test]
fn idle_intent_cancels_turning() {
    let s = transition_locomotion(
        LocomotionState::Turning,
        &input(Intent::Idle, false, false, false),
    );
    assert_eq!(s, LocomotionState::Idle);
}
