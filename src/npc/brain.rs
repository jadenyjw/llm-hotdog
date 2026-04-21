use std::sync::Arc;
use std::time::Duration;

use bevy::prelude::*;
use bevy::tasks::{IoTaskPool, Task};
use futures_lite::future;

use crate::cli::AppConfig;
use crate::llm::ollama::OllamaProvider;
use crate::llm::provider::{ChatOutput, LlmError, LlmProvider};
use crate::npc::actions::{dispatch_action, npc_action_schema, NpcAction};
use crate::npc::components::{
    Brain, Character, EventBuffer, EventKind, Goal, HeldObject, Intent, MemoryBuffer, Named,
};
use crate::npc::perception::build_prompt_embodied;
use crate::vision::capture::{CaptureRequested, CapturedFrame};

#[derive(Component)]
pub struct PendingLlmCall(pub Task<LlmCallOutcome>);

pub struct LlmCallOutcome {
    pub result: Result<(NpcAction, Option<String>), LlmError>,
}

#[derive(Resource, Clone)]
pub struct ProviderHandle(pub Arc<dyn LlmProvider>);

pub fn init_provider(mut commands: Commands, config: Res<AppConfig>) {
    if !config.autonomous { return; }
    let provider = OllamaProvider::new(config.ollama_url.clone(), config.model.clone());
    commands.insert_resource(ProviderHandle(Arc::new(provider)));
}

pub fn brain_schedule_system(
    time: Res<Time>,
    provider: Option<Res<ProviderHandle>>,
    mut capture_req: ResMut<CaptureRequested>,
    captured: Res<CapturedFrame>,
    mut commands: Commands,
    named_q: Query<(Entity, &Named)>,
    mut brains: Query<
        (Entity, &Named, &mut Brain, &Goal, &HeldObject, &EventBuffer, &MemoryBuffer, &Intent),
        (With<Character>, Without<PendingLlmCall>),
    >,
) {
    let Some(provider) = provider else { return; };
    let delta = time.delta();

    let name_of = |e: Entity| -> Option<String> {
        named_q.iter().find(|(ent, _)| *ent == e).map(|(_, n)| n.0.clone())
    };

    for (entity, self_name, mut brain, goal, held, events, memory, intent) in brains.iter_mut() {
        if brain.pending { continue; }

        let is_idle = matches!(*intent, Intent::Idle);
        let just_became_idle = is_idle && !brain.prev_intent_idle;
        brain.prev_intent_idle = is_idle;

        // If the timer already expired while an action was still running and that action
        // has just completed, the previously-captured image is stale (taken up to several
        // seconds ago). Push the timer forward by the pre-arm window and clear pre_armed
        // so the screenshot gets re-requested and lands before we fire.
        if just_became_idle && brain.time_to_next_tick.is_zero() {
            brain.time_to_next_tick = Duration::from_millis(250);
            brain.pre_armed = false;
        }

        brain.time_to_next_tick = brain.time_to_next_tick.saturating_sub(delta);

        // Pre-arm a capture ~250ms before the LLM call fires, so by the time we read
        // `captured.jpeg` the GPU readback has had several frames to complete. Without
        // this, the image we read is always from the PREVIOUS tick (~think_interval old).
        // `pre_armed` gates this to one request per tick window; it's reset below on fire.
        if !brain.pre_armed && brain.time_to_next_tick <= Duration::from_millis(250) {
            capture_req.requested = true;
            brain.pre_armed = true;
        }

        if !brain.time_to_next_tick.is_zero() { continue; }

        // Serialize ticks behind the motor: if the previous action is still running
        // (walking, turning, reaching, placing…), wait for Intent to return to Idle
        // before firing the next LLM call. Timer stays at 0 so we fire the frame
        // the motor clears Intent — plus the re-arm window above when that moment
        // arrives after the timer already expired.
        if !is_idle { continue; }

        let holding_name = held.0.and_then(name_of);
        let image = captured.jpeg.clone();
        let has_image = image.is_some();
        let prompt = build_prompt_embodied(
            &self_name.0,
            "You are curious and methodical.",
            &goal.0,
            holding_name.as_deref(),
            events,
            memory,
            has_image,
        );
        brain.last_prompt_preview = Some(prompt.lines().take(2).collect::<Vec<_>>().join(" | "));

        let provider_arc = provider.0.clone();
        let schema = npc_action_schema();
        let prompt_owned = prompt.clone();
        let system_prompt = if has_image {
            "You control an NPC in a physics sandbox. You see the room from your point of \
             view in the attached image. The small + marks your gaze direction. Your right \
             arm reaches out in front of you to grab nearby objects. Choose ONE action per turn."
                .to_string()
        } else {
            "You control an NPC in a physics sandbox. Choose ONE action per turn."
                .to_string()
        };

        let task = IoTaskPool::get().spawn(async move {
            std::thread::spawn(move || {
                let rt = match tokio::runtime::Runtime::new() {
                    Ok(rt) => rt,
                    Err(e) => {
                        return LlmCallOutcome {
                            result: Err(LlmError::Other(format!("tokio rt init: {}", e))),
                        };
                    }
                };
                let res = rt.block_on(provider_arc.chat(
                    &system_prompt, &prompt_owned, &schema, image.as_deref(),
                ));
                let result = res.and_then(|out: ChatOutput| {
                    serde_json::from_value::<NpcAction>(out.action)
                        .map(|action| (action, out.thinking))
                        .map_err(|e| LlmError::InvalidResponse(e.to_string()))
                });
                LlmCallOutcome { result }
            })
            .join()
            .unwrap_or_else(|_| LlmCallOutcome {
                result: Err(LlmError::Other("tokio runtime thread panicked".into())),
            })
        });

        commands.entity(entity).insert(PendingLlmCall(task));
        brain.pending = true;
        brain.pre_armed = false;
        brain.time_to_next_tick = brain.tick_interval;
    }
}

pub fn event_text_for_action(a: &NpcAction) -> String {
    match a {
        NpcAction::WalkForward { meters } => format!("decided: walk_forward {:.2}m", meters),
        NpcAction::Turn { degrees }       => format!("decided: turn {:.0}°", degrees),
        NpcAction::Pitch { degrees }      => format!("decided: pitch {:.0}°", degrees),
        NpcAction::Grab                   => "decided: grab".into(),
        NpcAction::Drop                   => "decided: drop".into(),
        NpcAction::Place                  => "decided: place".into(),
        NpcAction::RotateHeld { degrees } => format!("decided: rotate_held {:.0}°", degrees),
        NpcAction::Remember { note }      => format!("decided: remember \"{}\"", note),
        NpcAction::Wait                   => "decided: wait".into(),
    }
}

pub fn default_stagger(npc_index: usize) -> Duration {
    Duration::from_millis(500u64.saturating_mul(npc_index as u64))
}

pub fn brain_poll_system(
    mut commands: Commands,
    mut chars: Query<
        (Entity, &mut Brain, &mut Intent, &mut EventBuffer, &mut MemoryBuffer, &mut PendingLlmCall),
        With<Character>,
    >,
) {
    for (entity, mut brain, mut intent, mut events, mut memory, mut task) in chars.iter_mut() {
        let Some(outcome) = future::block_on(future::poll_once(&mut task.0)) else { continue; };

        brain.pending = false;
        commands.entity(entity).remove::<PendingLlmCall>();

        match outcome.result {
            Ok((action, thinking)) => {
                brain.last_thinking = thinking;
                if let NpcAction::Remember { note } = &action {
                    memory.push(note.clone());
                }
                let summary = dispatch_action(&action, &mut intent);
                events.push(EventKind::ActionStarted(summary));
                brain.last_action_summary = Some(event_text_for_action(&action));
            }
            Err(e) => {
                let reason = format!("llm error: {}", e);
                events.push(EventKind::ActionFailed(reason.clone()));
                brain.last_action_summary = Some(reason);
                *intent = Intent::Idle;
            }
        }
    }
}
