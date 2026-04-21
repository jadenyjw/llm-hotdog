use bevy::prelude::*;

#[derive(Component)]
pub struct Character {
    pub name: String,
    pub max_speed: f32,
}

#[derive(Component)]
pub struct ArmLink {
    pub owner: Entity,
    pub side: ArmSide,
    pub segment: ArmSegment,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ArmSide { Left, Right }

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ArmSegment { Upper, Lower }

#[derive(Component, Clone, Debug)]
pub enum Intent {
    Idle,
    WalkTo { target: Vec3, stop_within: f32 },
    Grab { target: Entity },
    Drop,
}

impl Default for Intent {
    fn default() -> Self { Intent::Idle }
}

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub enum MotorState {
    Idle,
    Walking,
    Reaching,
    Gripping,
    Holding,
}

impl Default for MotorState {
    fn default() -> Self { MotorState::Idle }
}

#[derive(Component, Default)]
pub struct HeldObject(pub Option<Entity>);

#[derive(Component, Default)]
pub struct ArmTarget {
    pub hand_target: Option<Vec3>, // world-space target for the hand (end of lower arm)
}

#[derive(Component, Default)]
pub struct GrabRig {
    pub right_lower_arm: Option<Entity>,
}

/// Human-readable identifier used in prompts and action targets.
/// Must be unique in the scene; no spaces (underscore_snake_case).
#[derive(Component, Clone, Debug)]
pub struct Named(pub String);

impl Named {
    pub fn new(name: impl Into<String>) -> Self { Self(name.into()) }
}
