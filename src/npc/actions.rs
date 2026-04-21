use bevy::prelude::Entity;

/// Linear lookup over (entity, name) pairs. Case-sensitive, exact match.
/// Returns the first match or None.
///
/// We accept a slice of pairs rather than a Query so this fn is testable
/// outside Bevy; the Bevy-side wrapper builds the pair list from a query.
pub fn find_entity_by_name(pairs: &[(Entity, &str)], name: &str) -> Option<Entity> {
    pairs.iter().find(|(_, n)| *n == name).map(|(e, _)| *e)
}
