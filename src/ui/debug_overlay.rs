use bevy::prelude::*;

use crate::npc::components::{Brain, Goal, Named};

#[derive(Component)]
pub struct DebugOverlayText;

/// When true, overlay shows the full `last_thinking` trace. Toggled by the `T` key.
#[derive(Resource, Default)]
pub struct OverlayExpanded(pub bool);

const THINKING_PREVIEW_CHARS: usize = 200;

pub fn spawn_overlay(mut commands: Commands) {
    commands.spawn((
        Text::new("(waiting for brain…)"),
        TextFont { font_size: 14.0, ..default() },
        TextColor(Color::srgb(0.9, 0.9, 0.9)),
        Node {
            position_type: PositionType::Absolute,
            bottom: Val::Px(10.0),
            left: Val::Px(10.0),
            max_width: Val::Px(640.0),
            ..default()
        },
        DebugOverlayText,
    ));
}

pub fn toggle_overlay_expansion_system(
    keys: Res<ButtonInput<KeyCode>>,
    mut expanded: ResMut<OverlayExpanded>,
) {
    if keys.just_pressed(KeyCode::KeyT) {
        expanded.0 = !expanded.0;
    }
}

pub fn update_overlay(
    brains: Query<(&Named, &Brain, &Goal)>,
    mut labels: Query<&mut Text, With<DebugOverlayText>>,
    expanded: Res<OverlayExpanded>,
) {
    let Ok(mut text) = labels.single_mut() else { return; };
    let mut lines: Vec<String> = Vec::new();
    for (name, brain, goal) in brains.iter() {
        lines.push(name.0.clone());
        lines.push(format!("  goal: {}", goal.0));
        lines.push(format!("  last: {}", brain.last_action_summary.as_deref().unwrap_or("-")));
        if let Some(thinking) = &brain.last_thinking {
            let trimmed = thinking.trim();
            if expanded.0 {
                lines.push(String::new());
                lines.push("thinking (T to collapse):".into());
                for line in trimmed.lines() {
                    lines.push(format!("  {}", line));
                }
            } else {
                let preview: String = trimmed.chars().take(THINKING_PREVIEW_CHARS).collect();
                let ellip = if trimmed.chars().count() > THINKING_PREVIEW_CHARS { "…" } else { "" };
                lines.push(format!("  think: {}{} (T to expand)", preview, ellip));
            }
        } else {
            lines.push("  think: -".into());
        }
    }
    if lines.is_empty() {
        text.0 = "(no autonomous NPCs — run with --autonomous)".into();
    } else {
        text.0 = lines.join("\n");
    }
}
