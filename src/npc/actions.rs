use bevy::prelude::{Entity, Transform};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::npc::components::Intent;

/// Linear lookup over (entity, name) pairs. Case-sensitive, exact match.
/// Returns the first match or None.
///
/// We accept a slice of pairs rather than a Query so this fn is testable
/// outside Bevy; the Bevy-side wrapper builds the pair list from a query.
pub fn find_entity_by_name(pairs: &[(Entity, &str)], name: &str) -> Option<Entity> {
    pairs.iter().find(|(_, n)| *n == name).map(|(e, _)| *e)
}

/// Action the LLM returns each tick. Serde tagging uses the "action" field
/// with lowercase discriminants so the JSON shape matches the schema below.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum NpcAction {
    WalkTo { target: String },
    Grab { target: String },
    Drop,
    Wait,
}

/// JSON schema used in Ollama's `format` field to constrain output.
/// Returns one action object — discriminated union via `action` field.
pub fn npc_action_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "action": {
                "type": "string",
                "enum": ["walk_to", "grab", "drop", "wait"]
            },
            "target": { "type": "string" }
        },
        "required": ["action"],
        "allOf": [
            {
                "if":   { "properties": { "action": { "const": "walk_to" } } },
                "then": { "required": ["action", "target"] }
            },
            {
                "if":   { "properties": { "action": { "const": "grab" } } },
                "then": { "required": ["action", "target"] }
            }
        ]
    })
}

/// Translate a chosen NpcAction into an Intent mutation, given a name lookup.
/// Returns Ok(textual summary) on success or Err(reason) on a resolution failure
/// that should be surfaced to the LLM via EventBuffer.
pub fn dispatch_action(
    action: &NpcAction,
    lookup: &[(Entity, &str)],
    target_positions: &[(Entity, Transform)],
    intent: &mut Intent,
) -> Result<String, String> {
    match action {
        NpcAction::WalkTo { target } => {
            let Some(e) = find_entity_by_name(lookup, target) else {
                return Err(format!("no entity named {}", target));
            };
            let Some((_, tf)) = target_positions.iter().find(|(x, _)| *x == e) else {
                return Err(format!("entity {} has no position", target));
            };
            *intent = Intent::WalkTo { target: tf.translation, stop_within: 0.5 };
            Ok(format!("walking to {}", target))
        }
        NpcAction::Grab { target } => {
            let Some(e) = find_entity_by_name(lookup, target) else {
                return Err(format!("no entity named {}", target));
            };
            *intent = Intent::Grab { target: e };
            Ok(format!("grabbing {}", target))
        }
        NpcAction::Drop => {
            *intent = Intent::Drop;
            Ok("dropping held object".into())
        }
        NpcAction::Wait => {
            *intent = Intent::Idle;
            Ok("waiting".into())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn action_roundtrip_walk_to() {
        let a = NpcAction::WalkTo { target: "blue_block".into() };
        let s = serde_json::to_string(&a).unwrap();
        assert_eq!(s, r#"{"action":"walk_to","target":"blue_block"}"#);
        let back: NpcAction = serde_json::from_str(&s).unwrap();
        assert_eq!(a, back);
    }

    #[test]
    fn action_roundtrip_drop() {
        let a = NpcAction::Drop;
        let s = serde_json::to_string(&a).unwrap();
        assert_eq!(s, r#"{"action":"drop"}"#);
        let back: NpcAction = serde_json::from_str(&s).unwrap();
        assert_eq!(a, back);
    }

    #[test]
    fn action_roundtrip_wait() {
        let a = NpcAction::Wait;
        let s = serde_json::to_string(&a).unwrap();
        assert_eq!(s, r#"{"action":"wait"}"#);
    }

    #[test]
    fn schema_lists_all_actions() {
        let schema = npc_action_schema();
        let variants = &schema["properties"]["action"]["enum"];
        assert!(variants.as_array().unwrap().iter().any(|v| v == "walk_to"));
        assert!(variants.as_array().unwrap().iter().any(|v| v == "grab"));
        assert!(variants.as_array().unwrap().iter().any(|v| v == "drop"));
        assert!(variants.as_array().unwrap().iter().any(|v| v == "wait"));
    }
}

#[cfg(test)]
mod dispatch_tests {
    use super::*;
    use bevy::prelude::Entity;

    #[test]
    fn walk_to_unknown_target_returns_error() {
        let mut intent = Intent::Idle;
        let res = dispatch_action(
            &NpcAction::WalkTo { target: "ghost".into() },
            &[],
            &[],
            &mut intent,
        );
        assert!(res.is_err());
        // Intent unchanged on failure.
        assert!(matches!(intent, Intent::Idle));
    }

    #[test]
    fn walk_to_known_target_sets_intent() {
        let e = Entity::from_raw_u32(7).unwrap();
        let tf = Transform::from_xyz(1.0, 0.0, 2.0);
        let mut intent = Intent::Idle;
        let res = dispatch_action(
            &NpcAction::WalkTo { target: "target".into() },
            &[(e, "target")],
            &[(e, tf)],
            &mut intent,
        );
        assert!(res.is_ok());
        assert!(matches!(intent, Intent::WalkTo { .. }));
    }

    #[test]
    fn drop_always_sets_drop_intent() {
        let mut intent = Intent::Idle;
        dispatch_action(&NpcAction::Drop, &[], &[], &mut intent).unwrap();
        assert!(matches!(intent, Intent::Drop));
    }

    #[test]
    fn wait_sets_idle() {
        let mut intent = Intent::Drop;
        dispatch_action(&NpcAction::Wait, &[], &[], &mut intent).unwrap();
        assert!(matches!(intent, Intent::Idle));
    }
}
