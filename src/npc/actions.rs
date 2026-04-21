use bevy::prelude::Entity;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::npc::components::Intent;

// Retained through migration; removed in Task 20. Used by entity_lookup_test during the
// transition period.
#[allow(dead_code)]
pub fn find_entity_by_name(pairs: &[(Entity, &str)], name: &str) -> Option<Entity> {
    pairs.iter().find(|(_, n)| *n == name).map(|(e, _)| *e)
}

const MAX_WALK_METERS: f32 = 3.0;
const MAX_TURN_DEGREES: f32 = 180.0;
const MAX_PITCH_DEGREES: f32 = 60.0;
const MAX_ROTATE_HELD_DEGREES: f32 = 180.0;

/// Action the LLM returns each tick. Serde-tagged on the `action` field with snake_case.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum NpcAction {
    WalkForward { meters: f32 },
    Turn { degrees: f32 },
    Pitch { degrees: f32 },
    Grab,
    Drop,
    Place,
    RotateHeld { degrees: f32 },
    Wait,
}

/// JSON schema used in Ollama's `format` field to constrain output.
pub fn npc_action_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "action": {
                "type": "string",
                "enum": ["walk_forward","turn","pitch","grab","drop","place","rotate_held","wait"]
            },
            "meters":  {"type": "number"},
            "degrees": {"type": "number"}
        },
        "required": ["action"],
        "allOf": [
            {"if": {"properties": {"action": {"const": "walk_forward"}}}, "then": {"required": ["action","meters"]}},
            {"if": {"properties": {"action": {"const": "turn"}}},         "then": {"required": ["action","degrees"]}},
            {"if": {"properties": {"action": {"const": "pitch"}}},        "then": {"required": ["action","degrees"]}},
            {"if": {"properties": {"action": {"const": "rotate_held"}}},  "then": {"required": ["action","degrees"]}}
        ]
    })
}

/// Translate a chosen NpcAction into an Intent with out-of-range values clamped.
/// Returns a short textual summary for the event buffer.
pub fn dispatch_action(action: &NpcAction, intent: &mut Intent) -> String {
    match action {
        NpcAction::WalkForward { meters } => {
            let m = meters.clamp(-MAX_WALK_METERS, MAX_WALK_METERS);
            *intent = Intent::WalkForward { meters: m };
            format!("walking forward {:.2}m", m)
        }
        NpcAction::Turn { degrees } => {
            let d = degrees.clamp(-MAX_TURN_DEGREES, MAX_TURN_DEGREES);
            *intent = Intent::Turn { degrees: d };
            format!("turning {:.0}°", d)
        }
        NpcAction::Pitch { degrees } => {
            let d = degrees.clamp(-MAX_PITCH_DEGREES, MAX_PITCH_DEGREES);
            *intent = Intent::Pitch { degrees: d };
            format!("pitch {:.0}°", d)
        }
        NpcAction::Grab => {
            *intent = Intent::Grab;
            "grabbing".into()
        }
        NpcAction::Drop => {
            *intent = Intent::Drop;
            "dropping".into()
        }
        NpcAction::Place => {
            *intent = Intent::Place;
            "placing".into()
        }
        NpcAction::RotateHeld { degrees } => {
            let d = degrees.clamp(-MAX_ROTATE_HELD_DEGREES, MAX_ROTATE_HELD_DEGREES);
            *intent = Intent::RotateHeld { degrees: d };
            format!("rotating held {:.0}°", d)
        }
        NpcAction::Wait => {
            *intent = Intent::Idle;
            "waiting".into()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_walk_forward() {
        let a = NpcAction::WalkForward { meters: 1.5 };
        let s = serde_json::to_string(&a).unwrap();
        assert_eq!(s, r#"{"action":"walk_forward","meters":1.5}"#);
        assert_eq!(serde_json::from_str::<NpcAction>(&s).unwrap(), a);
    }

    #[test]
    fn roundtrip_turn() {
        let a = NpcAction::Turn { degrees: -45.0 };
        let s = serde_json::to_string(&a).unwrap();
        assert_eq!(s, r#"{"action":"turn","degrees":-45.0}"#);
        assert_eq!(serde_json::from_str::<NpcAction>(&s).unwrap(), a);
    }

    #[test]
    fn roundtrip_pitch() {
        let a = NpcAction::Pitch { degrees: 15.0 };
        let s = serde_json::to_string(&a).unwrap();
        assert_eq!(serde_json::from_str::<NpcAction>(&s).unwrap(), a);
        assert!(s.contains(r#""action":"pitch""#));
    }

    #[test]
    fn roundtrip_grab_drop_place_wait() {
        for a in [NpcAction::Grab, NpcAction::Drop, NpcAction::Place, NpcAction::Wait] {
            let s = serde_json::to_string(&a).unwrap();
            let back: NpcAction = serde_json::from_str(&s).unwrap();
            assert_eq!(a, back);
        }
    }

    #[test]
    fn roundtrip_rotate_held() {
        let a = NpcAction::RotateHeld { degrees: 90.0 };
        let s = serde_json::to_string(&a).unwrap();
        assert_eq!(s, r#"{"action":"rotate_held","degrees":90.0}"#);
        assert_eq!(serde_json::from_str::<NpcAction>(&s).unwrap(), a);
    }

    #[test]
    fn schema_lists_all_eight_actions() {
        let schema = npc_action_schema();
        let variants = &schema["properties"]["action"]["enum"];
        let names = ["walk_forward","turn","pitch","grab","drop","place","rotate_held","wait"];
        for name in names {
            assert!(variants.as_array().unwrap().iter().any(|v| v == name), "missing {}", name);
        }
    }

    #[test]
    fn dispatch_clamps_walk_forward() {
        let mut intent = Intent::Idle;
        dispatch_action(&NpcAction::WalkForward { meters: 100.0 }, &mut intent);
        match intent {
            Intent::WalkForward { meters } => assert!((meters - 3.0).abs() < 1e-4),
            _ => panic!("expected WalkForward"),
        }
    }

    #[test]
    fn dispatch_wait_sets_idle() {
        let mut intent = Intent::Grab;
        dispatch_action(&NpcAction::Wait, &mut intent);
        assert!(matches!(intent, Intent::Idle));
    }

    #[test]
    fn dispatch_grab_sets_grab_intent() {
        let mut intent = Intent::Idle;
        dispatch_action(&NpcAction::Grab, &mut intent);
        assert!(matches!(intent, Intent::Grab));
    }
}
