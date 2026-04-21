use std::sync::Arc;
use std::time::Duration;

use bevy::prelude::*;
use bevy::tasks::{IoTaskPool, Task};
use bevy_rapier3d::prelude::Velocity;
use futures_lite::future;
use serde_json::Value;

use crate::cli::AppConfig;
use crate::llm::ollama::OllamaProvider;
use crate::llm::provider::{LlmError, LlmProvider};
use crate::npc::actions::{dispatch_action, npc_action_schema, NpcAction};
use crate::npc::components::{
    Brain, Character, EventBuffer, EventKind, Goal, HeldObject, Intent, Named,
};
use crate::npc::perception::{build_prompt, EntitySnapshot, NpcPerception};

/// Component that holds an in-flight LLM task for an NPC.
/// Inserted by `brain_schedule_system`, consumed by `brain_poll_system`.
#[derive(Component)]
pub struct PendingLlmCall(pub Task<LlmCallOutcome>);

/// Outcome of a single LLM call, carried out of the async task.
pub struct LlmCallOutcome {
    pub prompt_preview: String,
    pub result: Result<NpcAction, LlmError>,
}

/// Shared provider handle — cloned into async tasks.
#[derive(Resource, Clone)]
pub struct ProviderHandle(pub Arc<dyn LlmProvider>);

/// Startup system: if autonomous mode is on, instantiate the Ollama provider as a resource.
pub fn init_provider(mut commands: Commands, config: Res<AppConfig>) {
    if !config.autonomous { return; }
    let provider = OllamaProvider::new(config.ollama_url.clone(), config.model.clone());
    commands.insert_resource(ProviderHandle(Arc::new(provider)));
}

/// Per-frame: tick down Brain timers; when one fires and nothing is pending,
/// build the perception prompt, snapshot the world, and spawn an LLM task.
pub fn brain_schedule_system(
    time: Res<Time>,
    provider: Option<Res<ProviderHandle>>,
    mut commands: Commands,
    named_q: Query<(Entity, &Named, &Transform, Option<&Velocity>)>,
    mut brains: Query<
        (Entity, &Named, &mut Brain, &Transform, &Goal, &HeldObject, &EventBuffer),
        (With<Character>, Without<PendingLlmCall>),
    >,
) {
    let Some(provider) = provider else { return; };
    let delta = time.delta();

    // Snapshot all named entities once (cheap — ~10 entities) and share across all NPCs.
    let snapshots: Vec<EntitySnapshot> = named_q
        .iter()
        .map(|(_, name, tf, vel)| EntitySnapshot {
            name: name.0.clone(),
            position: tf.translation,
            velocity: vel.map(|v| v.linvel).unwrap_or(Vec3::ZERO),
            goal_tagged: false, // Phase 2: no goal tagging; see Phase 3 goal_zones
        })
        .collect();

    // Pair entity → held-name for perception self-state.
    let name_of = |e: Entity| -> Option<String> {
        named_q.iter().find(|(ent, _, _, _)| *ent == e).map(|(_, n, _, _)| n.0.clone())
    };

    for (entity, self_name, mut brain, tf, goal, held, events) in brains.iter_mut() {
        if brain.pending { continue; }
        brain.time_to_next_tick = brain.time_to_next_tick.saturating_sub(delta);
        if !brain.time_to_next_tick.is_zero() { continue; }

        // Build perception.
        let holding_name = held.0.and_then(name_of);
        let perception = NpcPerception {
            name: &self_name.0,
            personality: "You are curious and methodical.",
            goal: &goal.0,
            position: tf.translation,
            is_holding: holding_name.as_deref(),
            events,
            entities: &snapshots,
        };
        let prompt = build_prompt(&perception);
        brain.last_prompt_preview = Some(prompt.lines().take(3).collect::<Vec<_>>().join(" | "));

        // Spawn async task.
        let provider_arc = provider.0.clone();
        let schema = npc_action_schema();
        let prompt_owned = prompt.clone();
        let system_prompt = "You control an NPC in a physics sandbox. Choose ONE action per turn. \
Only entities whose names end in '_block' can be grabbed. 'table' is a surface and \
'red_mat' is a floor zone — you can walk_to them but not grab them. Your hand must be \
near a block for grab to succeed; if the action buffer shows you just attempted a grab \
that did not complete, try waiting or walking closer before grabbing again.".to_string();
        let preview = prompt_owned.clone();

        let task = IoTaskPool::get().spawn(async move {
            // Bridge to tokio: reqwest's timeout uses tokio::time, which panics without a
            // tokio runtime in scope. Bevy's IoTaskPool runs a non-tokio executor, so we
            // dispatch to a dedicated thread that owns its own runtime and join on it.
            std::thread::spawn(move || {
                let rt = match tokio::runtime::Runtime::new() {
                    Ok(rt) => rt,
                    Err(e) => {
                        return LlmCallOutcome {
                            prompt_preview: preview,
                            result: Err(LlmError::Other(format!("tokio rt init: {}", e))),
                        };
                    }
                };
                let result = rt.block_on(provider_arc.chat(&system_prompt, &prompt_owned, &schema));
                let action_result: Result<NpcAction, LlmError> = result.and_then(|v: Value| {
                    serde_json::from_value::<NpcAction>(v)
                        .map_err(|e| LlmError::InvalidResponse(e.to_string()))
                });
                LlmCallOutcome { prompt_preview: preview, result: action_result }
            })
            .join()
            .unwrap_or_else(|_| LlmCallOutcome {
                prompt_preview: String::new(),
                result: Err(LlmError::Other("tokio runtime thread panicked".into())),
            })
        });

        commands.entity(entity).insert(PendingLlmCall(task));
        brain.pending = true;
        // Reset timer so even if polling is delayed, we don't stack tasks.
        brain.time_to_next_tick = brain.tick_interval;
    }
}

/// Helper used by the poll system in Task 14 — declared here so both systems see it.
pub fn event_text_for_action(a: &NpcAction) -> String {
    match a {
        NpcAction::WalkTo { target } => format!("decided: walk to {}", target),
        NpcAction::Grab { target }   => format!("decided: grab {}", target),
        NpcAction::Drop              => "decided: drop".into(),
        NpcAction::Wait              => "decided: wait".into(),
    }
}

/// Public convenience for tests and external wiring.
pub fn default_stagger(npc_index: usize) -> Duration {
    Duration::from_millis(500u64.saturating_mul(npc_index as u64))
}

/// Per-frame: poll pending LLM calls; on completion, dispatch action & append event.
pub fn brain_poll_system(
    mut commands: Commands,
    named_q: Query<(Entity, &Named, &Transform)>,
    mut chars: Query<(Entity, &mut Brain, &mut Intent, &mut EventBuffer, &mut PendingLlmCall), With<Character>>,
) {
    // Snapshot (entity, name) pairs for the dispatcher.
    let name_pairs: Vec<(Entity, String)> = named_q
        .iter()
        .map(|(e, n, _)| (e, n.0.clone()))
        .collect();
    let position_pairs: Vec<(Entity, Transform)> = named_q
        .iter()
        .map(|(e, _, t)| (e, *t))
        .collect();

    for (entity, mut brain, mut intent, mut events, mut task) in chars.iter_mut() {
        let Some(outcome) = future::block_on(future::poll_once(&mut task.0)) else { continue; };

        brain.pending = false;
        commands.entity(entity).remove::<PendingLlmCall>();

        match outcome.result {
            Ok(action) => {
                // Borrow-safe adaptation: pass slices of &str refs.
                let name_slice: Vec<(Entity, &str)> =
                    name_pairs.iter().map(|(e, n)| (*e, n.as_str())).collect();
                match dispatch_action(&action, &name_slice, &position_pairs, &mut intent) {
                    Ok(summary) => {
                        events.push(EventKind::ActionStarted(summary));
                        brain.last_action_summary = Some(event_text_for_action(&action));
                    }
                    Err(reason) => {
                        events.push(EventKind::ActionFailed(reason.clone()));
                        brain.last_action_summary = Some(format!("failed: {}", reason));
                        *intent = Intent::Idle;
                    }
                }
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
