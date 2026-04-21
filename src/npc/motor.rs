// Motor system — stubbed during migration. Real embodied behavior lands in Tasks 7-12.
use bevy::prelude::*;
use bevy_rapier3d::prelude::*;

use crate::npc::components::{ArmTarget, Character, EventBuffer, GrabRig, HeldObject, Intent, MotorState};

/// Stub: accept any Intent, consume it, reset to Idle. Does not move Alice.
pub fn motor_system(
    mut chars: Query<(
        &Character,
        &mut Intent,
        &mut MotorState,
        &mut Velocity,
        &mut ArmTarget,
        &mut HeldObject,
        &GrabRig,
        &mut EventBuffer,
    )>,
) {
    for (_ch, mut intent, mut state, _vel, mut arm_target, _held, _rig, _events) in chars.iter_mut() {
        if !matches!(*intent, Intent::Idle) {
            *intent = Intent::Idle;
        }
        *state = MotorState::Idle;
        arm_target.hand_target = None;
    }
}
