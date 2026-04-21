use bevy::prelude::Entity;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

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
