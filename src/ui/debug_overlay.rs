use bevy::prelude::*;

use crate::npc::components::{Brain, Goal, Named};

#[derive(Component)]
pub struct DebugOverlayText;

pub fn spawn_overlay(mut commands: Commands) {
    commands.spawn((
        Text::new("(waiting for brain…)"),
        TextFont { font_size: 14.0, ..default() },
        TextColor(Color::srgb(0.9, 0.9, 0.9)),
        Node {
            position_type: PositionType::Absolute,
            bottom: Val::Px(10.0),
            left: Val::Px(10.0),
            max_width: Val::Px(520.0),
            ..default()
        },
        DebugOverlayText,
    ));
}

pub fn update_overlay(
    brains: Query<(&Named, &Brain, &Goal)>,
    mut labels: Query<&mut Text, With<DebugOverlayText>>,
) {
    let Ok(mut text) = labels.single_mut() else { return; };
    let mut lines: Vec<String> = Vec::new();
    for (name, brain, goal) in brains.iter() {
        lines.push(format!("{}", name.0));
        lines.push(format!("  goal: {}", goal.0));
        lines.push(format!("  last: {}", brain.last_action_summary.as_deref().unwrap_or("-")));
        if let Some(p) = &brain.last_prompt_preview {
            lines.push(format!("  see: {}", p));
        }
    }
    if lines.is_empty() {
        text.0 = "(no autonomous NPCs — run with --autonomous)".into();
    } else {
        text.0 = lines.join("\n");
    }
}
