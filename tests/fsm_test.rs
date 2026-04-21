use npc_sandbox::npc::components::MotorState;
use npc_sandbox::npc::motor_fsm::{transition, FsmInput, FsmIntent};

#[test]
fn idle_to_walking_when_walk_intent() {
    let next = transition(MotorState::Idle, &FsmInput {
        intent: FsmIntent::WalkTo,
        arrived: false,
        in_reach: false,
        contact: false,
    });
    assert_eq!(next, MotorState::Walking);
}

#[test]
fn walking_to_idle_on_arrival() {
    let next = transition(MotorState::Walking, &FsmInput {
        intent: FsmIntent::Idle,
        arrived: true,
        in_reach: false,
        contact: false,
    });
    assert_eq!(next, MotorState::Idle);
}

#[test]
fn grab_starts_reaching() {
    let next = transition(MotorState::Idle, &FsmInput {
        intent: FsmIntent::Grab,
        arrived: false,
        in_reach: false,
        contact: false,
    });
    assert_eq!(next, MotorState::Reaching);
}

#[test]
fn reaching_to_gripping_on_contact() {
    let next = transition(MotorState::Reaching, &FsmInput {
        intent: FsmIntent::Grab,
        arrived: false,
        in_reach: true,
        contact: true,
    });
    assert_eq!(next, MotorState::Gripping);
}

#[test]
fn gripping_to_holding_next_tick() {
    let next = transition(MotorState::Gripping, &FsmInput {
        intent: FsmIntent::Grab,
        arrived: false,
        in_reach: true,
        contact: true,
    });
    assert_eq!(next, MotorState::Holding);
}

#[test]
fn drop_intent_from_holding_returns_idle() {
    let next = transition(MotorState::Holding, &FsmInput {
        intent: FsmIntent::Drop,
        arrived: false,
        in_reach: false,
        contact: false,
    });
    assert_eq!(next, MotorState::Idle);
}

#[test]
fn reaching_fails_back_to_idle_if_intent_cleared() {
    let next = transition(MotorState::Reaching, &FsmInput {
        intent: FsmIntent::Idle,
        arrived: false,
        in_reach: false,
        contact: false,
    });
    assert_eq!(next, MotorState::Idle);
}
