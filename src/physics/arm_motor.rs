use bevy::prelude::*;
use bevy_rapier3d::prelude::*;

use crate::npc::components::{ArmLink, ArmSegment, ArmSide, ArmTarget};
use crate::npc::ik::solve_two_bone_ik;
use crate::physics::character::{LOWER_ARM_LEN, UPPER_ARM_LEN};

/// Drives arm segments toward the IK solution by setting their linear velocity.
/// Joints will constrain them to remain attached.
pub fn arm_motor_system(
    bodies: Query<(Entity, &Transform, &ArmTarget)>,
    mut arms: Query<(&ArmLink, &Transform, &mut Velocity)>,
) {
    for (body, body_tf, target) in bodies.iter() {
        let Some(hand_target) = target.hand_target else { continue; };

        // Right shoulder as IK origin (Phase 1: only right arm reaches).
        let shoulder_world = body_tf.translation + Vec3::new(0.35, 0.4, 0.0);
        let pole = body_tf.translation + Vec3::new(1.0, 0.0, 1.0);
        let ik = solve_two_bone_ik(shoulder_world, hand_target, UPPER_ARM_LEN, LOWER_ARM_LEN, pole - shoulder_world);
        if !ik.reachable { continue; }

        let upper_mid_target = (shoulder_world + ik.elbow) * 0.5;
        let lower_mid_target = (ik.elbow + hand_target) * 0.5;

        for (link, arm_tf, mut vel) in arms.iter_mut() {
            if link.owner != body || link.side != ArmSide::Right { continue; }
            let target = match link.segment {
                ArmSegment::Upper => upper_mid_target,
                ArmSegment::Lower => lower_mid_target,
            };
            let delta = target - arm_tf.translation;
            let max_v = 3.0;
            let mut desired = delta * 4.0;
            if desired.length() > max_v {
                desired = desired.normalize() * max_v;
            }
            // Low-pass filter to absorb controller jumpiness; keeps joints from fighting it.
            vel.linvel = vel.linvel.lerp(desired, 0.25);
        }
    }
}
