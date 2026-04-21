use crate::npc::components::{ArmState, Intent};

pub struct ArmInput {
    pub intent: Intent,
    pub proximity_hit: bool,
    pub reach_timeout: bool,
    pub place_contact: bool,
    pub place_timeout: bool,
}

pub fn transition_arm(state: ArmState, input: &ArmInput) -> ArmState {
    use ArmState as S;
    use Intent as I;
    match (&state, &input.intent) {
        (S::Empty, I::Grab) => S::Reaching,
        (S::Empty, _) => S::Empty,

        (S::Reaching, _) if input.proximity_hit => S::Gripping,
        (S::Reaching, _) if input.reach_timeout => S::Empty,
        (S::Reaching, _) => S::Reaching,

        (S::Gripping, _) => S::Holding,

        (S::Holding, I::Drop) => S::Empty,
        (S::Holding, I::Place) => S::Placing,
        (S::Holding, _) => S::Holding,

        (S::Placing, _) if input.place_contact || input.place_timeout => S::Empty,
        (S::Placing, _) => S::Placing,
    }
}
