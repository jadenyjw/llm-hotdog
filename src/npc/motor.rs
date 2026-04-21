use bevy::prelude::*;
use bevy_rapier3d::prelude::*;

use crate::npc::components::{Character, HeldObject, Intent, MotorState};
use crate::npc::motor_fsm::{transition, FsmInput, FsmIntent};
use crate::npc::steering::seek;

/// Distance below which a WalkTo intent counts as arrived.
const ARRIVAL_EPSILON: f32 = 0.15;
/// Braking radius for arrival slowdown.
const BRAKE_RADIUS: f32 = 1.0;

pub fn motor_system(
    mut q: Query<(
        &Character,
        &Intent,
        &mut MotorState,
        &Transform,
        &mut Velocity,
        &HeldObject,
    )>,
) {
    for (ch, intent, mut state, tf, mut vel, _held) in q.iter_mut() {
        let (arrived, walk_target) = match intent {
            Intent::WalkTo { target, stop_within } => {
                let flat = Vec3::new(target.x - tf.translation.x, 0.0, target.z - tf.translation.z);
                (flat.length() < (stop_within + ARRIVAL_EPSILON), Some(*target))
            }
            _ => (false, None),
        };

        let fsm_intent = match intent {
            Intent::Idle => FsmIntent::Idle,
            Intent::WalkTo { .. } => FsmIntent::WalkTo,
            Intent::Grab { .. } => FsmIntent::Grab,
            Intent::Drop => FsmIntent::Drop,
        };

        let next = transition(*state, &FsmInput {
            intent: fsm_intent,
            arrived,
            in_reach: false,
            contact: false,
        });
        *state = next;

        if matches!(*state, MotorState::Walking) {
            if let Some(target) = walk_target {
                let desired = seek(tf.translation, target, ch.max_speed, BRAKE_RADIUS);
                vel.linvel.x = desired.x;
                vel.linvel.z = desired.z;
            }
        } else if matches!(*state, MotorState::Idle) {
            vel.linvel.x *= 0.5;
            vel.linvel.z *= 0.5;
        }
    }
}
