use crate::npc::components::MotorState;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FsmIntent {
    Idle,
    WalkTo,
    Grab,
    Drop,
}

pub struct FsmInput {
    pub intent: FsmIntent,
    pub arrived: bool,
    pub in_reach: bool,
    pub contact: bool,
}

pub fn transition(state: MotorState, input: &FsmInput) -> MotorState {
    use FsmIntent as I;
    use MotorState as S;
    match (state, input.intent) {
        (_, I::Drop) => S::Idle,

        (S::Idle, I::WalkTo) => if input.arrived { S::Idle } else { S::Walking },
        (S::Idle, I::Grab) => S::Reaching,
        (S::Idle, I::Idle) => S::Idle,

        (S::Walking, I::WalkTo) => if input.arrived { S::Idle } else { S::Walking },
        (S::Walking, I::Idle) => S::Idle,
        (S::Walking, I::Grab) => S::Reaching,

        (S::Reaching, I::Grab) => {
            if input.in_reach && input.contact {
                S::Gripping
            } else {
                S::Reaching
            }
        }
        (S::Reaching, I::Idle) => S::Idle,
        (S::Reaching, I::WalkTo) => S::Walking,

        (S::Gripping, I::Grab) => S::Holding,
        (S::Gripping, _) => S::Holding, // advance regardless; contact already established

        (S::Holding, I::Grab) => S::Holding,
        (S::Holding, I::WalkTo) => S::Walking,
        (S::Holding, I::Idle) => S::Holding,

        // Defensive fallback — any unhandled combination returns to Idle.
        _ => S::Idle,
    }
}
