use bevy::prelude::*;
use std::collections::VecDeque;
use std::time::Duration;

#[derive(Component)]
pub struct Character {
    pub name: String,
    pub max_speed: f32,
    pub max_turn_rate: f32,
}

/// Head pitch in radians. Positive = looking up. Clamped to ±π/3 at the system level.
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct HeadPitch(pub f32);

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

/// Low-level embodied intent. One at a time per character; dispatched from NpcAction.
#[derive(Component, Clone, Debug, Default)]
pub enum Intent {
    #[default]
    Idle,
    WalkForward { meters: f32 },
    Turn { degrees: f32 },
    Pitch { degrees: f32 },
    Grab,
    Drop,
    Place,
    RotateHeld { degrees: f32 },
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

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum LocomotionState {
    #[default]
    Idle,
    Walking,
    Turning,
}

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ArmState {
    #[default]
    Empty,
    Reaching,
    Gripping,
    Holding,
    Placing,
}

/// Per-action scratch state: start conditions + timers. Reset when entering a new state.
#[derive(Component, Clone, Debug, Default)]
pub struct ActionProgress {
    pub walk_start: Option<Vec3>,
    pub walk_target_meters: f32,
    pub walk_blocked_for: f32,
    pub turn_start_yaw: Option<f32>,
    pub turn_target_degrees: f32,
    pub reach_elapsed: f32,
    pub place_elapsed: f32,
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

/// Natural-language goal the NPC is currently pursuing. Mutated by Brain via LLM calls.
#[derive(Component, Clone, Debug, Default)]
pub struct Goal(pub String);

/// Categorized event for the NPC's rolling buffer.
#[derive(Clone, Debug)]
pub enum EventKind {
    ActionStarted(String),   // "you started walking to blue_block"
    ActionCompleted(String), // "you arrived at blue_block"
    ActionFailed(String),    // "you couldn't reach blue_block"
    Observation(String),     // "blue_block moved"
}

impl EventKind {
    pub fn as_text(&self) -> &str {
        match self {
            EventKind::ActionStarted(s)
            | EventKind::ActionCompleted(s)
            | EventKind::ActionFailed(s)
            | EventKind::Observation(s) => s,
        }
    }
}

/// Rolling ring buffer; spec says 6 entries.
#[derive(Component, Clone, Debug, Default)]
pub struct EventBuffer {
    pub events: VecDeque<EventKind>,
}

impl EventBuffer {
    pub const CAPACITY: usize = 6;

    pub fn push(&mut self, ev: EventKind) {
        if self.events.len() == Self::CAPACITY {
            self.events.pop_front();
        }
        self.events.push_back(ev);
    }
}

/// Strategic brain: tracks when to next invoke the LLM.
#[derive(Component, Debug)]
pub struct Brain {
    /// Time remaining until the next scheduled LLM tick.
    pub time_to_next_tick: Duration,
    /// The interval between ticks (taken from AppConfig at spawn time).
    pub tick_interval: Duration,
    /// True when an LLM call is currently in flight — prevents double-dispatch.
    pub pending: bool,
    /// Last action the LLM returned, for overlay display.
    pub last_action_summary: Option<String>,
    /// Last perception prompt (trimmed), for overlay / debug.
    pub last_prompt_preview: Option<String>,
}

impl Brain {
    pub fn new(interval: Duration, stagger: Duration) -> Self {
        Self {
            time_to_next_tick: stagger,
            tick_interval: interval,
            pending: false,
            last_action_summary: None,
            last_prompt_preview: None,
        }
    }
}
