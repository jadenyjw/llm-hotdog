use crate::npc::components::{EventBuffer, EventKind};

/// Stripped prompt for Phase 3. Vision carries spatial info; text carries identity +
/// state + recent events + action list. Deterministic.
///
/// `has_image` controls whether the prompt references the attached FPV image. When
/// false (e.g. capture not yet producing bytes), the vision language is omitted so
/// the model isn't told about an image that wasn't actually sent.
pub fn build_prompt_embodied(
    name: &str,
    personality: &str,
    goal: &str,
    is_holding: Option<&str>,
    events: &EventBuffer,
    has_image: bool,
) -> String {
    let mut out = String::new();

    // Identity
    out.push_str(&format!("You are {}.\n", name));
    if !personality.is_empty() {
        out.push_str(&format!("{}\n", personality));
    }
    if !goal.is_empty() {
        out.push_str(&format!("Your goal: {}\n", goal));
    }
    out.push('\n');

    // Self state
    out.push_str("You are standing. ");
    match is_holding {
        Some(name) => out.push_str(&format!("You are holding {}.\n", name)),
        None => out.push_str("Your hands are empty.\n"),
    }
    out.push('\n');

    // Events
    if events.events.is_empty() {
        out.push_str("Recent events: (none)\n");
    } else {
        out.push_str("Recent events:\n");
        for ev in events.events.iter() {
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

    if has_image {
        out.push_str(
            "You can see the room in the attached image. The small + at the center is where \
             your arm will aim when you grab. ",
        );
    } else {
        out.push_str(
            "You have no visual input this turn; act based on the recent events above. ",
        );
    }
    out.push_str(
        "Choose ONE action as JSON:\n  \
         {\"action\":\"walk_forward\",\"meters\":<number>}  (negative = backward, clamped ±3m)\n  \
         {\"action\":\"turn\",\"degrees\":<number>}          (positive = right, clamped ±180°)\n  \
         {\"action\":\"pitch\",\"degrees\":<number>}         (positive = up, accumulating, clamped ±60°)\n  \
         {\"action\":\"grab\"}                                (attach closest in-reach object to hand)\n  \
         {\"action\":\"drop\"}                                (release held)\n  \
         {\"action\":\"place\"}                               (lower held, release on contact)\n  \
         {\"action\":\"rotate_held\",\"degrees\":<number>}   (rotate held on Y)\n  \
         {\"action\":\"wait\"}",
    );

    out
}
