use bevy::prelude::*;
use bevy_rapier3d::prelude::*;

use crate::npc::components::{
    ActionProgress, ArmLink, ArmSegment, ArmSide, ArmState, ArmTarget, Character, EventBuffer,
    GrabRig, HeadPitch, HeldObject, Intent, LocomotionState, MemoryBuffer, Named,
};

pub const CAPSULE_HALF_HEIGHT: f32 = 0.6;
pub const CAPSULE_RADIUS: f32 = 0.3;
pub const UPPER_ARM_LEN: f32 = 0.35;
pub const LOWER_ARM_LEN: f32 = 0.35;
pub const ARM_RADIUS: f32 = 0.06;

const CHARACTER_GROUP: Group = Group::GROUP_2;

pub struct CharacterEntities {
    pub body: Entity,
    pub left_upper: Entity,
    pub left_lower: Entity,
    pub right_upper: Entity,
    pub right_lower: Entity,
}

fn darken(color: Color, factor: f32) -> Color {
    let srgba = color.to_srgba();
    Color::srgb(srgba.red * factor, srgba.green * factor, srgba.blue * factor)
}

pub fn spawn_character(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    name: &str,
    color: Color,
    position: Vec3,
) -> CharacterEntities {
    let body_mesh = meshes.add(Capsule3d::new(CAPSULE_RADIUS, CAPSULE_HALF_HEIGHT * 2.0));
    let arm_mesh = meshes.add(Cylinder::new(ARM_RADIUS, UPPER_ARM_LEN));
    let body_mat = materials.add(color);
    let arm_mat = materials.add(darken(color, 0.5));

    // Body collides with the world (scenery, ground) but not its own arm segments.
    let body_groups = CollisionGroups::new(CHARACTER_GROUP, Group::ALL & !CHARACTER_GROUP);
    // Arms are kinematic visualizations: they pass through scenery so they can reach
    // over/around tables and walls. The IK motor drives their position, and grab
    // contact is detected by hand-to-target distance, not rapier narrow-phase.
    let arm_groups = CollisionGroups::new(CHARACTER_GROUP, Group::NONE);

    let body = commands
        .spawn((
            Mesh3d(body_mesh),
            MeshMaterial3d(body_mat.clone()),
            Transform::from_translation(position),
            RigidBody::Dynamic,
            Collider::capsule_y(CAPSULE_HALF_HEIGHT, CAPSULE_RADIUS),
            LockedAxes::ROTATION_LOCKED_X | LockedAxes::ROTATION_LOCKED_Z,
            Velocity::default(),
            Damping { linear_damping: 1.0, angular_damping: 4.0 },
            body_groups,
            Character {
                name: name.to_string(),
                max_speed: 2.5,
                max_turn_rate: 120.0_f32.to_radians(),
            },
            Named::new(name),
            Intent::default(),
            HeldObject::default(),
            ArmTarget::default(),
        ))
        // EventBuffer inserted separately: Bevy's bundle tuple arity caps at 15 components.
        .insert((
            EventBuffer::default(),
            HeadPitch::default(),
            LocomotionState::default(),
            ArmState::default(),
            ActionProgress::default(),
            MemoryBuffer::default(),
        ))
        .id();

    let left_upper = spawn_arm_segment(
        commands, arm_mesh.clone(), arm_mat.clone(),
        position + Vec3::new(-0.35, 0.225, 0.0),
        ArmSide::Left, ArmSegment::Upper, body, arm_groups,
    );
    let left_lower = spawn_arm_segment(
        commands, arm_mesh.clone(), arm_mat.clone(),
        position + Vec3::new(-0.35, -0.125, 0.0),
        ArmSide::Left, ArmSegment::Lower, body, arm_groups,
    );
    let right_upper = spawn_arm_segment(
        commands, arm_mesh.clone(), arm_mat.clone(),
        position + Vec3::new(0.35, 0.225, 0.0),
        ArmSide::Right, ArmSegment::Upper, body, arm_groups,
    );
    let right_lower = spawn_arm_segment(
        commands, arm_mesh.clone(), arm_mat,
        position + Vec3::new(0.35, -0.125, 0.0),
        ArmSide::Right, ArmSegment::Lower, body, arm_groups,
    );

    // Shoulders: spherical joints attaching upper arm to body.
    attach_shoulder(commands, body, left_upper, Vec3::new(-0.35, 0.4, 0.0));
    attach_shoulder(commands, body, right_upper, Vec3::new(0.35, 0.4, 0.0));
    // Elbows: revolute joints attaching lower arm to upper arm.
    attach_elbow(commands, left_upper, left_lower);
    attach_elbow(commands, right_upper, right_lower);

    commands.entity(body).insert(GrabRig {
        right_lower_arm: Some(right_lower),
    });

    CharacterEntities { body, left_upper, left_lower, right_upper, right_lower }
}

fn spawn_arm_segment(
    commands: &mut Commands,
    mesh: Handle<Mesh>,
    material: Handle<StandardMaterial>,
    position: Vec3,
    side: ArmSide,
    segment: ArmSegment,
    owner: Entity,
    groups: CollisionGroups,
) -> Entity {
    let half_len = match segment {
        ArmSegment::Upper => UPPER_ARM_LEN * 0.5,
        ArmSegment::Lower => LOWER_ARM_LEN * 0.5,
    };
    commands.spawn((
        Mesh3d(mesh),
        MeshMaterial3d(material),
        Transform::from_translation(position),
        RigidBody::Dynamic,
        Collider::cylinder(half_len, ARM_RADIUS),
        Damping { linear_damping: 0.5, angular_damping: 8.0 },
        Velocity::default(),
        groups,
        ArmLink { owner, side, segment },
    )).id()
}

fn attach_shoulder(commands: &mut Commands, body: Entity, upper: Entity, local_on_body: Vec3) {
    let joint = SphericalJointBuilder::new()
        .local_anchor1(local_on_body)
        .local_anchor2(Vec3::new(0.0, UPPER_ARM_LEN * 0.5, 0.0));
    commands.entity(upper).insert(ImpulseJoint::new(body, joint));
}

fn attach_elbow(commands: &mut Commands, upper: Entity, lower: Entity) {
    let joint = RevoluteJointBuilder::new(Vec3::X)
        .local_anchor1(Vec3::new(0.0, -UPPER_ARM_LEN * 0.5, 0.0))
        .local_anchor2(Vec3::new(0.0, LOWER_ARM_LEN * 0.5, 0.0));
    commands.entity(lower).insert(ImpulseJoint::new(upper, joint));
}
