use bevy::prelude::*;
use bevy_rapier3d::prelude::*;

use crate::npc::components::{ArmLink, ArmSegment, ArmSide, ArmTarget, HeadPitch};
use crate::npc::embodied_math::shoulder_world;
use crate::npc::ik::solve_two_bone_ik;
use crate::physics::character::{LOWER_ARM_LEN, UPPER_ARM_LEN};

pub fn arm_motor_system(
    bodies: Query<(Entity, &Transform, &ArmTarget, &HeadPitch)>,
    mut arms: Query<(&ArmLink, &Transform, &mut Velocity)>,
) {
    for (body, body_tf, target, _head_pitch) in bodies.iter() {
        let Some(hand_target) = target.hand_target else { continue; };

        let shoulder = shoulder_world(body_tf.translation, body_tf.rotation);
        // Pole direction hint: body-right + world-up so the elbow bends sensibly.
        let body_right = body_tf.rotation * Vec3::X;
        let body_up = Vec3::Y;
        let pole_dir = (body_right + body_up).normalize();

        let ik = solve_two_bone_ik(shoulder, hand_target, UPPER_ARM_LEN, LOWER_ARM_LEN, pole_dir);
        if !ik.reachable { continue; }

        let upper_mid_target = (shoulder + ik.elbow) * 0.5;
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
            vel.linvel = vel.linvel.lerp(desired, 0.25);
        }
    }
}
