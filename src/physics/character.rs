use bevy::prelude::*;
use bevy_rapier3d::prelude::*;

use crate::npc::components::{Character, HeldObject, Intent, MotorState};

pub const CAPSULE_HALF_HEIGHT: f32 = 0.6;
pub const CAPSULE_RADIUS: f32 = 0.3;

pub fn spawn_character(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    name: &str,
    color: Color,
    position: Vec3,
) -> Entity {
    let mesh = meshes.add(Capsule3d::new(CAPSULE_RADIUS, CAPSULE_HALF_HEIGHT * 2.0));
    let material = materials.add(color);

    commands
        .spawn((
            Mesh3d(mesh),
            MeshMaterial3d(material),
            Transform::from_translation(position),
            RigidBody::Dynamic,
            Collider::capsule_y(CAPSULE_HALF_HEIGHT, CAPSULE_RADIUS),
            // Lock Y rotation so the capsule doesn't spin on its own axis;
            // leave X and Z free so it can tip over.
            LockedAxes::ROTATION_LOCKED_Y,
            Velocity::default(),
            Damping { linear_damping: 1.0, angular_damping: 4.0 },
            Character {
                name: name.to_string(),
                max_speed: 2.5,
            },
            Intent::default(),
            MotorState::default(),
            HeldObject::default(),
        ))
        .id()
}
