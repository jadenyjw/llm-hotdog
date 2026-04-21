use crate::npc::components::{EventBuffer, EventKind, MemoryBuffer};

/// Static system prompt sent on every turn. Describes the world, embodiment,
/// event-log legend, notes semantics, decision discipline, and JSON output
/// shape. Kept static so Ollama's prefix cache can reuse it across ticks; all
/// per-turn state lives in `build_prompt_embodied`.
pub const SYSTEM_PROMPT: &str = "\
You control an embodied NPC in a small physics sandbox. Each turn you receive a \
first-person snapshot (when available), a short description of your state, a rolling \
log of recent events, and your persistent notes. You choose ONE action; the simulator \
executes it and calls you again on the next tick.

Embodiment
- The + in the image marks your gaze (head) direction. Your body walks along its own \
forward axis, which is not necessarily where you're looking. Pitching your head does \
not change where walking takes you.
- Your right arm reaches ~0.6 m forward. `grab` attaches the closest object inside \
that reach. `place` lowers the held object until it contacts something, then releases. \
`drop` releases immediately.
- Pitch accumulates across turns, clamped ±60°. Turn is applied once per call, clamped \
±180°. Walk is clamped ±3 m (negative = backward).

Event log legend
  -  action you started
  +  action that completed
  !  action that failed (stuck, out of reach, bumped, etc.)
  .  passive observation
Events are ordered oldest → newest.

Notes
`remember` saves a short string (≤200 chars) to a persistent notes buffer shown on \
every future turn. It does not change the world. Use it for landmarks, plans, or \
facts you'd lose when the 6-entry event log scrolls.

Decision discipline
- If your last action failed, change something (angle, distance, approach) before \
retrying.
- If you walked or turned and the scene looks unchanged, you're likely blocked by \
geometry — turn before walking again.
- Prefer `wait` over repeating an action you don't expect to make progress.

Output
Return exactly one JSON object of these shapes:
  {\"action\":\"walk_forward\",\"meters\":<number>}
  {\"action\":\"turn\",\"degrees\":<number>}         (positive = right)
  {\"action\":\"pitch\",\"degrees\":<number>}        (positive = up; accumulates)
  {\"action\":\"grab\"}
  {\"action\":\"drop\"}
  {\"action\":\"place\"}
  {\"action\":\"rotate_held\",\"degrees\":<number>}  (Y-axis, positive = right)
  {\"action\":\"remember\",\"note\":\"<string>\"}
  {\"action\":\"wait\"}
No prose, no code fences.";

/// Per-turn prompt: identity, goal, current holding state, rolling event log,
/// persistent notes, and (only when absent) a no-visual notice. All invariant
/// world-rules live in `SYSTEM_PROMPT`.
pub fn build_prompt_embodied(
    name: &str,
    personality: &str,
    goal: &str,
    is_holding: Option<&str>,
    events: &EventBuffer,
    memory: &MemoryBuffer,
    has_image: bool,
) -> String {
    let mut out = String::new();

    out.push_str(&format!("You are {}.\n", name));
    if !personality.is_empty() {
        out.push_str(&format!("{}\n", personality));
    }
    if !goal.is_empty() {
        out.push_str(&format!("Your goal: {}\n", goal));
    }
    out.push('\n');

    out.push_str("You are standing. ");
    match is_holding {
        Some(name) => out.push_str(&format!("You are holding {}.\n", name)),
        None => out.push_str("Your hands are empty.\n"),
    }
    out.push('\n');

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

    if memory.notes.is_empty() {
        out.push_str("Your notes to self: (none yet — use `remember` to save short reminders)\n");
    } else {
        out.push_str("Your notes to self:\n");
        for note in memory.notes.iter() {
            out.push_str(&format!("- {}\n", note));
        }
    }

    if !has_image {
        out.push('\n');
        out.push_str("You have no visual input this turn; act based on events and notes.");
    }

    out
}
