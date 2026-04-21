use crate::npc::components::{Intent, LocomotionState};

/// Per-frame input to the locomotion transition.
pub struct LocomotionInput {
    pub intent: Intent,
    pub walk_done: bool,
    pub turn_done: bool,
    pub blocked_too_long: bool,
}

/// Pure transition. `Intent` decides which locomotion action is desired;
/// progress flags decide when we're done. Arm-only intents leave locomotion alone.
pub fn transition_locomotion(
    state: LocomotionState,
    input: &LocomotionInput,
) -> LocomotionState {
    use Intent as I;
    use LocomotionState as S;
    match (&state, &input.intent) {
        (S::Idle, I::WalkForward { .. }) => S::Walking,
        (S::Turning, I::WalkForward { .. }) => S::Walking,
        (S::Idle, I::Turn { .. }) => S::Turning,
        (S::Walking, I::Turn { .. }) => S::Turning,
        (S::Walking, I::WalkForward { .. }) if input.walk_done || input.blocked_too_long => S::Idle,
        (S::Walking, I::WalkForward { .. }) => S::Walking,
        (S::Turning, I::Turn { .. }) if input.turn_done => S::Idle,
        (S::Turning, I::Turn { .. }) => S::Turning,
        // Intent::Idle is an explicit cancel (keyboard release, LLM `wait`).
        (S::Walking, I::Idle) => S::Idle,
        (S::Turning, I::Idle) => S::Idle,
        (S::Walking, _) => S::Walking,
        (S::Turning, _) => S::Turning,
        (S::Idle, _) => S::Idle,
    }
}
