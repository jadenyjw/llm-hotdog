use bevy::math::Vec3;
use crate::npc::components::{EventBuffer, EventKind};

/// Max entities to include in a prompt. Design spec says ~12.
pub const MAX_SALIENT: usize = 12;
/// Distance cap for stationary entities.
pub const DISTANCE_CAP: f32 = 8.0;
/// Velocity threshold above which an entity is considered "moving".
pub const MOVING_THRESHOLD: f32 = 0.1;

#[derive(Debug, Clone)]
pub struct EntitySnapshot {
    pub name: String,
    pub position: Vec3,
    pub velocity: Vec3,
    pub goal_tagged: bool,
}

/// Select up to MAX_SALIENT entities most worth mentioning to the NPC.
/// Rule: include if (distance ≤ 8m) OR (velocity magnitude > 0.1 m/s) OR (goal_tagged).
/// Sort: moving entities first, then by ascending distance.
pub fn select_salient(npc_pos: Vec3, entities: &[EntitySnapshot]) -> Vec<EntitySnapshot> {
    let mut filtered: Vec<EntitySnapshot> = entities
        .iter()
        .filter(|e| {
            let dist = e.position.distance(npc_pos);
            let moving = e.velocity.length() > MOVING_THRESHOLD;
            dist <= DISTANCE_CAP || moving || e.goal_tagged
        })
        .cloned()
        .collect();

    filtered.sort_by(|a, b| {
        let a_moving = a.velocity.length() > MOVING_THRESHOLD;
        let b_moving = b.velocity.length() > MOVING_THRESHOLD;
        match (a_moving, b_moving) {
            (true, false) => std::cmp::Ordering::Less,
            (false, true) => std::cmp::Ordering::Greater,
            _ => {
                let da = a.position.distance(npc_pos);
                let db = b.position.distance(npc_pos);
                da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
            }
        }
    });

    filtered.truncate(MAX_SALIENT);
    filtered
}

/// Describe a position relative to the NPC's facing using only XZ plane.
/// Convention: +X = right, +Z = forward (Bevy's default camera/forward convention
/// for this project — NPC faces +Z at rest). Y is ignored.
pub fn describe_relative_xz(rel: Vec3) -> String {
    let x = rel.x;
    let z = rel.z;
    let dist = (x * x + z * z).sqrt();

    let fb = if z > 0.5 { "front" } else if z < -0.5 { "behind" } else { "" };
    let lr = if x > 0.5 { "right" } else if x < -0.5 { "left" } else { "" };

    let direction = match (fb, lr) {
        ("front", "right") => "front-right".to_string(),
        ("front", "left")  => "front-left".to_string(),
        ("behind", "right") => "behind-right".to_string(),
        ("behind", "left")  => "behind-left".to_string(),
        ("front", "")       => "in front".to_string(),
        ("behind", "")      => "behind".to_string(),
        ("", "right")       => "to your right".to_string(),
        ("", "left")        => "to your left".to_string(),
        _                   => "right here".to_string(),
    };

    let dist_str = if (dist - dist.round()).abs() < 0.05 {
        format!("{}m", dist.round() as i32)
    } else {
        format!("{:.1}m", dist)
    };

    match direction.as_str() {
        "in front" | "behind" => format!("{} {} of you", dist_str, direction),
        "right here"          => "right next to you".into(),
        _                     => format!("{} {}", dist_str, direction),
    }
}

/// Per-NPC inputs to the perception builder. Assembled from Bevy queries
/// on the Bevy side; pure data so the builder stays testable.
#[derive(Debug, Clone)]
pub struct NpcPerception<'a> {
    pub name: &'a str,
    pub personality: &'a str,
    pub goal: &'a str,
    pub position: Vec3,
    pub is_holding: Option<&'a str>,  // name of held entity, if any
    pub events: &'a EventBuffer,
    pub entities: &'a [EntitySnapshot],
}

/// Build the full prompt string. Deterministic: same inputs → same output.
pub fn build_prompt(p: &NpcPerception) -> String {
    let mut out = String::new();

    // Identity
    out.push_str(&format!("You are {}.\n", p.name));
    if !p.personality.is_empty() {
        out.push_str(&format!("{}\n", p.personality));
    }
    if !p.goal.is_empty() {
        out.push_str(&format!("Your goal: {}\n", p.goal));
    }
    out.push('\n');

    // Self state
    out.push_str("You are standing. ");
    match p.is_holding {
        Some(name) => out.push_str(&format!("You are holding {}.\n", name)),
        None => out.push_str("Your hands are empty.\n"),
    }
    out.push('\n');

    // Salient entities
    let salient = select_salient(p.position, p.entities);
    if salient.is_empty() {
        out.push_str("You see nothing notable around you.\n");
    } else {
        out.push_str("Around you:\n");
        for e in &salient {
            let rel = e.position - p.position;
            out.push_str(&format!(
                "- {} ({})\n",
                e.name,
                describe_relative_xz(rel),
            ));
        }
    }
    out.push('\n');

    // Events
    if p.events.events.is_empty() {
        out.push_str("Recent events: (none)\n");
    } else {
        out.push_str("Recent events:\n");
        for ev in p.events.events.iter() {
            let tag = match ev {
                EventKind::ActionStarted(_)   => "-",
                EventKind::ActionCompleted(_) => "+",
                EventKind::ActionFailed(_)    => "!",
                EventKind::Observation(_)     => ".",
            };
            out.push_str(&format!("{} {}\n", tag, ev.as_text()));
        }
    }
    out.push('\n');

    // Instructions (the schema itself is passed separately to the LLM via format)
    out.push_str(
        "Respond with ONE action as JSON. Valid actions:\n\
         - {\"action\":\"walk_to\",\"target\":\"<name>\"}\n\
         - {\"action\":\"grab\",\"target\":\"<name>\"}\n\
         - {\"action\":\"drop\"}\n\
         - {\"action\":\"wait\"}\n\
         Choose the action that best pursues your goal.",
    );

    out
}
