use bevy::prelude::*;
use bevy_rapier3d::prelude::*;

use crate::npc::arm_fsm::{transition_arm, ArmInput};
use crate::npc::components::{
    ActionProgress, ArmState, ArmTarget, Character, EventBuffer, EventKind, GrabRig, HeadPitch,
    HeldObject, Intent, LocomotionState, Named,
};
use crate::npc::embodied_math::{head_forward, shoulder_world, turn_progress, walk_progress};
use crate::npc::locomotion_fsm::{transition_locomotion, LocomotionInput};

pub const GRAB_PROXIMITY: f32 = 0.25;
pub const REACH_TIMEOUT_SECS: f32 = 1.5;
pub const PLACE_TIMEOUT_SECS: f32 = 3.0;
pub const WALK_MIN_PROGRESS_PER_SEC: f32 = 0.05;
pub const WALK_BLOCKED_TIMEOUT_SECS: f32 = 3.0;

pub fn motor_system(
    time: Res<Time>,
    transforms: Query<&Transform>,
    named_q: Query<(Entity, &Named)>,
    rb_q: Query<&RigidBody>,
    mut chars: Query<(
        Entity,
        &Character,
        &mut Intent,
        &mut LocomotionState,
        &mut ArmState,
        &mut ActionProgress,
        &Transform,
        &mut Velocity,
        &mut ArmTarget,
        &mut HeldObject,
        &GrabRig,
        &mut EventBuffer,
        &HeadPitch,
    )>,
    mut commands: Commands,
) {
    let dt = time.delta_secs();

    for (
        _entity, ch, mut intent, mut loco_state, mut arm_state, mut progress,
        tf, mut vel, mut arm_target, mut held, rig, mut events, head_pitch,
    ) in chars.iter_mut()
    {
        // === Instantaneous intents handled first and cleared ===
        let current = intent.clone();
        match current {
            Intent::Pitch { .. } => {
                // Applied by pitch_apply_system before us; clear here.
                *intent = Intent::Idle;
            }
            Intent::RotateHeld { degrees } => {
                if *arm_state == ArmState::Holding {
                    if let Some(held_e) = held.0 {
                        let mut d = degrees;
                        let snap = 45.0_f32;
                        let rem = d.rem_euclid(snap);
                        if rem.abs() < 5.0 {
                            d -= rem;
                        } else if (snap - rem).abs() < 5.0 {
                            d += snap - rem;
                        }
                        commands.entity(held_e).insert(HeldRotationDelta(d.to_radians()));
                    }
                }
                *intent = Intent::Idle;
            }
            _ => {}
        }

        // === Locomotion update ===
        // 1. Initialize scratch state on a new or updated locomotion intent. Re-init if
        // the target changes mid-motion (e.g. LLM issues a shorter/different walk) so
        // we don't carry over stale progress from a previous action.
        let current = intent.clone();
        match current {
            Intent::WalkForward { meters } => {
                let fresh = progress.walk_start.is_none()
                    || (progress.walk_target_meters - meters).abs() > 1e-4;
                if fresh {
                    progress.walk_start = Some(tf.translation);
                    progress.walk_target_meters = meters;
                    progress.walk_blocked_for = 0.0;
                }
            }
            Intent::Turn { degrees } => {
                let fresh = progress.turn_prev_yaw.is_none()
                    || (progress.turn_target_degrees - degrees).abs() > 1e-4;
                if fresh {
                    let (yaw, _, _) = tf.rotation.to_euler(EulerRot::YXZ);
                    progress.turn_prev_yaw = Some(yaw);
                    progress.turn_target_degrees = degrees;
                    progress.turn_accumulated_degrees = 0.0;
                }
            }
            _ => {}
        }

        // 2. Compute progress flags.
        let forward_world = tf.rotation * Vec3::NEG_Z;
        let (walk_traveled, walk_done) = match progress.walk_start {
            Some(start) => walk_progress(start, tf.translation, progress.walk_target_meters, forward_world),
            None => (0.0, false),
        };
        if *loco_state == LocomotionState::Walking {
            let speed_along_forward = vel.linvel.dot(forward_world.normalize_or_zero()).abs();
            if speed_along_forward < WALK_MIN_PROGRESS_PER_SEC {
                progress.walk_blocked_for += dt;
            } else {
                progress.walk_blocked_for = 0.0;
            }
        } else {
            progress.walk_blocked_for = 0.0;
        }
        let walk_blocked = progress.walk_blocked_for >= WALK_BLOCKED_TIMEOUT_SECS;

        let turn_done = match progress.turn_prev_yaw {
            Some(prev) => {
                let (yaw, _, _) = tf.rotation.to_euler(EulerRot::YXZ);
                let step = turn_progress(prev, yaw, progress.turn_target_degrees);
                progress.turn_accumulated_degrees += step;
                progress.turn_prev_yaw = Some(yaw);
                progress.turn_accumulated_degrees >= progress.turn_target_degrees.abs()
            }
            None => false,
        };

        // 3. Transition locomotion.
        let loco_prev = *loco_state;
        let loco_next = transition_locomotion(
            loco_prev,
            &LocomotionInput {
                intent: intent.clone(),
                walk_done,
                turn_done,
                blocked_too_long: walk_blocked,
            },
        );
        *loco_state = loco_next;

        // 4. Emit transition events.
        if loco_prev != loco_next {
            match (loco_prev, loco_next) {
                (LocomotionState::Walking, LocomotionState::Idle) if walk_done => {
                    events.push(EventKind::ActionCompleted(format!("walked {:.2}m", walk_traveled)));
                    *intent = Intent::Idle;
                }
                (LocomotionState::Walking, LocomotionState::Idle) if walk_blocked => {
                    events.push(EventKind::ActionFailed("walked into obstacle".into()));
                    *intent = Intent::Idle;
                }
                (LocomotionState::Turning, LocomotionState::Idle) if turn_done => {
                    events.push(EventKind::ActionCompleted(format!(
                        "turned {:.0}°",
                        progress.turn_target_degrees
                    )));
                    *intent = Intent::Idle;
                }
                _ => {}
            }
            // Any transition LEAVING Walking/Turning clears that scratch, so re-entry
            // always starts fresh (e.g. Walking → Turning, Turning → Walking, etc.).
            if loco_prev == LocomotionState::Walking && loco_next != LocomotionState::Walking {
                progress.walk_start = None;
            }
            if loco_prev == LocomotionState::Turning && loco_next != LocomotionState::Turning {
                progress.turn_prev_yaw = None;
                progress.turn_accumulated_degrees = 0.0;
            }
        }

        // 6. Apply locomotion velocity/angvel based on new state.
        match *loco_state {
            LocomotionState::Walking => {
                let dir = forward_world * progress.walk_target_meters.signum();
                let planar = Vec3::new(dir.x, 0.0, dir.z).normalize_or_zero();
                vel.linvel.x = planar.x * ch.max_speed;
                vel.linvel.z = planar.z * ch.max_speed;
            }
            LocomotionState::Turning => {
                // Positive-degrees target = right turn = yaw decreasing = negative angvel.y.
                vel.angvel.y = progress.turn_target_degrees.signum() * -ch.max_turn_rate;
            }
            LocomotionState::Idle => {
                vel.linvel.x *= 0.5;
                vel.linvel.z *= 0.5;
                vel.angvel.y = 0.0;
            }
        }

        // === Arm update ===
        let arm_prev = *arm_state;

        let shoulder = shoulder_world(tf.translation, tf.rotation);
        let head_fwd = head_forward(tf.rotation, head_pitch.0);
        let reach_target = shoulder + head_fwd * 0.665; // ~95% of combined 0.7m arm

        // Find closest proximity hit for grabbable entities.
        let mut proximity_hit: Option<Entity> = None;
        if arm_prev == ArmState::Reaching {
            progress.reach_elapsed += dt;
            if let Some(hand) = rig.right_lower_arm {
                if let Ok(hand_tf) = transforms.get(hand) {
                    for (e, _name) in named_q.iter() {
                        if let Ok(rb) = rb_q.get(e) {
                            if !matches!(rb, RigidBody::Dynamic) {
                                continue;
                            }
                        } else {
                            continue;
                        }
                        if let Ok(te_tf) = transforms.get(e) {
                            if (hand_tf.translation - te_tf.translation).length() <= GRAB_PROXIMITY {
                                proximity_hit = Some(e);
                                break;
                            }
                        }
                    }
                }
            }
        } else {
            progress.reach_elapsed = 0.0;
        }
        let reach_timeout = progress.reach_elapsed >= REACH_TIMEOUT_SECS;

        // Place contact check.
        let mut place_contact = false;
        if arm_prev == ArmState::Placing {
            progress.place_elapsed += dt;
            if let Some(held_e) = held.0 {
                if let Ok(held_tf) = transforms.get(held_e) {
                    for (e, _name) in named_q.iter() {
                        if e == held_e {
                            continue;
                        }
                        if let Ok(te_tf) = transforms.get(e) {
                            let below = held_tf.translation.y - te_tf.translation.y;
                            let planar_d = Vec3::new(
                                held_tf.translation.x - te_tf.translation.x,
                                0.0,
                                held_tf.translation.z - te_tf.translation.z,
                            )
                            .length();
                            if below > 0.0 && below < 0.3 && planar_d < 0.4 {
                                place_contact = true;
                                break;
                            }
                        }
                    }
                }
            }
        } else {
            progress.place_elapsed = 0.0;
        }
        let place_timeout = progress.place_elapsed >= PLACE_TIMEOUT_SECS;

        // Transition arm.
        let arm_next = transition_arm(
            arm_prev,
            &ArmInput {
                intent: intent.clone(),
                proximity_hit: proximity_hit.is_some(),
                reach_timeout,
                place_contact,
                place_timeout,
            },
        );
        *arm_state = arm_next;

        // Emit arm events on transition.
        if arm_prev != arm_next {
            match (arm_prev, arm_next) {
                (ArmState::Empty, ArmState::Reaching) => {
                    progress.reach_elapsed = 0.0;
                }
                (ArmState::Reaching, ArmState::Gripping) => {
                    events.push(EventKind::ActionCompleted("grabbed target".into()));
                    if let Some(e) = proximity_hit {
                        held.0 = Some(e);
                        if let Some(hand) = rig.right_lower_arm {
                            let joint = FixedJointBuilder::new();
                            commands.entity(e).insert(ImpulseJoint::new(hand, joint));
                        }
                    }
                    *intent = Intent::Idle;
                }
                (ArmState::Reaching, ArmState::Empty) if reach_timeout => {
                    events.push(EventKind::ActionFailed("grab: nothing in reach".into()));
                    *intent = Intent::Idle;
                }
                (ArmState::Holding, ArmState::Placing) => {
                    progress.place_elapsed = 0.0;
                    // Detach the held joint so gravity lowers the block until contact.
                    if let Some(held_e) = held.0 {
                        commands.entity(held_e).remove::<ImpulseJoint>();
                    }
                }
                (ArmState::Placing, ArmState::Empty) => {
                    if place_contact {
                        events.push(EventKind::ActionCompleted("placed held object".into()));
                    } else {
                        events.push(EventKind::ActionFailed("dropped without placement".into()));
                    }
                    if let Some(held_e) = held.0.take() {
                        commands.entity(held_e).remove::<ImpulseJoint>();
                    }
                    *intent = Intent::Idle;
                }
                (ArmState::Holding, ArmState::Empty) => {
                    events.push(EventKind::ActionCompleted("dropped held object".into()));
                    if let Some(held_e) = held.0.take() {
                        commands.entity(held_e).remove::<ImpulseJoint>();
                    }
                    *intent = Intent::Idle;
                }
                _ => {}
            }
        }

        // Arm target for IK. `Gripping` is a one-frame transit state; keep the target
        // pointed at the grab point so the arm doesn't relax between joint attach (on
        // Reaching→Gripping) and the next frame's Holding state.
        match *arm_state {
            ArmState::Reaching
            | ArmState::Gripping
            | ArmState::Holding
            | ArmState::Placing => {
                arm_target.hand_target = Some(reach_target);
            }
            ArmState::Empty => {
                arm_target.hand_target = None;
            }
        }
    }
}

/// Scratch marker: applied by motor_system, consumed by rotate_held_apply_system.
#[derive(Component)]
pub struct HeldRotationDelta(pub f32);

/// Apply a queued rotation delta to a held body's transform.
pub fn rotate_held_apply_system(
    mut q: Query<(Entity, &mut Transform, &HeldRotationDelta)>,
    mut commands: Commands,
) {
    for (e, mut tf, d) in q.iter_mut() {
        tf.rotation = Quat::from_rotation_y(d.0) * tf.rotation;
        commands.entity(e).remove::<HeldRotationDelta>();
    }
}

/// Apply a one-shot pitch delta from an `Intent::Pitch` to the HeadPitch component.
/// Runs BEFORE `motor_system` in the Update schedule; motor_system then clears the intent.
pub fn pitch_apply_system(mut q: Query<(&Intent, &mut HeadPitch, &mut EventBuffer)>) {
    for (intent, mut pitch, mut events) in q.iter_mut() {
        if let Intent::Pitch { degrees } = intent {
            let limit = 60.0_f32.to_radians();
            let new = (pitch.0 + degrees.to_radians()).clamp(-limit, limit);
            pitch.0 = new;
            events.push(EventKind::Observation(format!(
                "head pitch → {:.0}°",
                new.to_degrees()
            )));
        }
    }
}
