use bevy::prelude::*;
use bevy_rapier3d::prelude::*;

use crate::npc::components::{ArmTarget, Character, EventBuffer, EventKind, GrabRig, HeldObject, Intent, MotorState};
use crate::npc::motor_fsm::{transition, FsmInput, FsmIntent};
use crate::npc::steering::seek;

const ARRIVAL_EPSILON: f32 = 0.15;
const BRAKE_RADIUS: f32 = 1.0;
/// Maximum planar distance at which a grab is allowed to proceed into Gripping.
const REACH_RANGE: f32 = 0.9;
/// Distance from hand (lower-arm midpoint) to target at which contact is declared.
const GRAB_PROXIMITY: f32 = 0.25;

pub fn motor_system(
    transforms: Query<&Transform>,
    mut chars: Query<(
        Entity,
        &Character,
        &Intent,
        &mut MotorState,
        &Transform,
        &mut Velocity,
        &mut ArmTarget,
        &mut HeldObject,
        &GrabRig,
        &mut EventBuffer,
    )>,
    mut commands: Commands,
) {
    for (_entity, ch, intent, mut state, tf, mut vel, mut arm_target, mut held, rig, mut events)
        in chars.iter_mut()
    {
        let fsm_intent = match intent {
            Intent::Idle => FsmIntent::Idle,
            Intent::WalkTo { .. } => FsmIntent::WalkTo,
            Intent::Grab { .. } => FsmIntent::Grab,
            Intent::Drop => FsmIntent::Drop,
        };

        let arrived = match intent {
            Intent::WalkTo { target, stop_within } => {
                let flat = Vec3::new(target.x - tf.translation.x, 0.0, target.z - tf.translation.z);
                flat.length() < (stop_within + ARRIVAL_EPSILON)
            }
            _ => false,
        };

        let target_entity = match intent {
            Intent::Grab { target } => Some(*target),
            _ => None,
        };

        let (in_reach, contact) = if let Some(te) = target_entity {
            if let Ok(te_tf) = transforms.get(te) {
                let planar = Vec3::new(
                    te_tf.translation.x - tf.translation.x,
                    0.0,
                    te_tf.translation.z - tf.translation.z,
                );
                let in_reach = planar.length() < REACH_RANGE;
                // Proximity check: the rapier narrow-phase contact_pair is flaky when the
                // joint-chain arm oscillates around a small target. Treat hand-within-0.25m
                // of the target as contact — more forgiving and deterministic.
                let contact = if let Some(hand) = rig.right_lower_arm {
                    match transforms.get(hand) {
                        Ok(hand_tf) => (hand_tf.translation - te_tf.translation).length() < GRAB_PROXIMITY,
                        Err(_) => false,
                    }
                } else { false };
                (in_reach, contact)
            } else { (false, false) }
        } else { (false, false) };

        let prev = *state;
        let next = transition(*state, &FsmInput { intent: fsm_intent, arrived, in_reach, contact });
        *state = next;

        if prev != next {
            let completion = if prev == MotorState::Walking && next == MotorState::Idle && arrived {
                Some("arrived at target")
            } else if prev == MotorState::Reaching && next == MotorState::Gripping {
                Some("grabbed target")
            } else if prev == MotorState::Holding && next == MotorState::Idle {
                Some("dropped held object")
            } else {
                None
            };
            match completion {
                Some(msg) => events.push(EventKind::ActionCompleted(msg.into())),
                None => events.push(EventKind::Observation(format!("state: {:?} -> {:?}", prev, next))),
            }
        }

        match *state {
            MotorState::Walking => {
                let walk_target = match intent {
                    Intent::WalkTo { target, .. } => Some(*target),
                    Intent::Grab { target } => transforms.get(*target).ok().map(|t| t.translation),
                    _ => None,
                };
                if let Some(t) = walk_target {
                    let desired = seek(tf.translation, t, ch.max_speed, BRAKE_RADIUS);
                    vel.linvel.x = desired.x;
                    vel.linvel.z = desired.z;
                }
                arm_target.hand_target = None;
            }
            MotorState::Reaching => {
                if let Some(te) = target_entity {
                    if let Ok(te_tf) = transforms.get(te) {
                        arm_target.hand_target = Some(te_tf.translation);
                        if !in_reach {
                            let desired = seek(tf.translation, te_tf.translation, ch.max_speed, BRAKE_RADIUS);
                            vel.linvel.x = desired.x;
                            vel.linvel.z = desired.z;
                        } else {
                            vel.linvel.x *= 0.3;
                            vel.linvel.z *= 0.3;
                        }
                    }
                }
            }
            MotorState::Gripping => {
                if prev != MotorState::Gripping {
                    if let (Some(hand), Some(te)) = (rig.right_lower_arm, target_entity) {
                        let joint = FixedJointBuilder::new();
                        commands.entity(te).insert(ImpulseJoint::new(hand, joint));
                        held.0 = Some(te);
                    }
                }
            }
            MotorState::Holding => {
                if let Some(held_e) = held.0 {
                    if let Ok(t) = transforms.get(held_e) {
                        arm_target.hand_target = Some(t.translation);
                    }
                }
            }
            MotorState::Idle => {
                vel.linvel.x *= 0.5;
                vel.linvel.z *= 0.5;
                arm_target.hand_target = None;
                if prev == MotorState::Holding {
                    if let Some(held_e) = held.0.take() {
                        commands.entity(held_e).remove::<ImpulseJoint>();
                    }
                }
            }
        }
    }
}
