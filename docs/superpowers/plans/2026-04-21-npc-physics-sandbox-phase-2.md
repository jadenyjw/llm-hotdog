# NPC Physics Sandbox — Phase 2: Autonomous NPC Brain

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Attach a local-LLM brain (Gemma 4 via Ollama) to Alice so she chooses her own actions — `walk_to`, `grab`, `drop`, `wait` — without mouse input. User watches her autonomous behavior in the existing hand-authored scene. One NPC only; second NPC and speech come in Phase 3.

**Architecture:** A per-NPC `Brain` component schedules async LLM calls via Bevy's `IoTaskPool`. A pure `perception::build_prompt(..)` assembles a string from world state + event buffer. `OllamaProvider` posts to `/api/chat` with a grammar-constrained JSON schema so the model can only return a valid `NpcAction`. The action is dispatched to Phase 1's `Intent` / motor FSM. Manual mouse controls stay wired — autonomy is an additive CLI flag.

**Tech Stack:** Rust 2021, bevy 0.18, bevy_rapier3d 0.33 (carryover from Phase 1). New deps: `reqwest` (HTTP), `tokio` (rt for reqwest), `async-trait`, `serde` + `serde_json`, `futures-lite`, `clap` (CLI).

**Source spec:** [docs/superpowers/specs/2026-04-21-npc-physics-sandbox-design.md](../specs/2026-04-21-npc-physics-sandbox-design.md). Phase 2 covers build-order items 3–5 from that spec (LLM provider trait + Ollama integration, perception builder, wire perception → LLM → action dispatch).

**Note on TDD scope:** Pure functions (entity lookup, salient-entity filter, direction descriptor, perception builder) get real unit tests with snapshot-style assertions on string output. Async and ECS systems are verified by running the binary with Ollama live and observing Alice's behavior — subagent-level automated tests would be high-effort and low-value at prototype stage.

**Prerequisite:** Ollama installed and running (`ollama serve`), `gemma4:e4b` pulled (`ollama pull gemma4:e4b`). Startup code will check reachability but fail gracefully.

---

## File Structure

New files:
```
src/
  llm/
    mod.rs                — pub mod provider, ollama;
    provider.rs           — LlmProvider trait, LlmError, MockLlmProvider
    ollama.rs             — OllamaProvider (reqwest)
  npc/
    brain.rs              — Brain component + scheduler + async task polling
    perception.rs         — build_prompt + salient-entity filter + direction helpers
    actions.rs            — NpcAction enum, JSON schema, action → Intent dispatcher
  ui/
    debug_overlay.rs      — bottom-left text: goal, last action, last state
tests/
  perception_test.rs      — pure perception builder tests
  entity_lookup_test.rs   — Named entity lookup tests
```

Modified files:
- `Cargo.toml` — new deps + CLI feature
- `src/lib.rs` — expose `llm` module
- `src/main.rs` — CLI parsing, autonomous-mode wiring, system registration
- `src/npc/mod.rs` — expose `brain`, `perception`, `actions`
- `src/npc/components.rs` — add `Named`, `Goal`, `EventBuffer`, `EventKind`
- `src/scene/hand_authored.rs` — attach `Named` to all entities the LLM can reference
- `src/physics/character.rs` — attach `Named` to spawned character
- `src/ui/mod.rs` — expose `debug_overlay`
- `src/npc/motor.rs` — emit motor-state-change events into `EventBuffer`

Pure math and string-assembly modules (`perception`, `actions`) stay free of Bevy types where possible so tests don't spin up an `App`.

---

## Task 1: Add Cargo dependencies

**Files:**
- Modify: `Cargo.toml`

- [ ] **Step 1: Add deps to Cargo.toml**

Replace the `[dependencies]` section in `Cargo.toml` with:

```toml
[dependencies]
bevy = "0.18"
bevy_rapier3d = "0.33"

# LLM/HTTP
reqwest = { version = "0.12", default-features = false, features = ["json", "rustls-tls"] }
tokio = { version = "1", features = ["rt", "rt-multi-thread", "macros"] }
async-trait = "0.1"

# Serialization
serde = { version = "1", features = ["derive"] }
serde_json = "1"

# Async glue
futures-lite = "2"

# CLI
clap = { version = "4", features = ["derive"] }
```

Keep the existing `[lib]`, `[[bin]]`, and `[profile.dev]` sections untouched.

- [ ] **Step 2: Verify build**

Run: `cargo build`
Expected: dependency resolution + compilation succeeds. First pull of reqwest/tokio may take a minute.

- [ ] **Step 3: Commit**

```bash
git add Cargo.toml
git commit -m "chore: add reqwest, tokio, async-trait, serde, clap for phase 2"
```

---

## Task 2: CLI args and AppConfig resource

**Files:**
- Create: `src/cli.rs`
- Modify: `src/main.rs`

A `clap` parser reads `--autonomous`, `--ollama-url`, `--model`. Values live in an `AppConfig` Bevy Resource so any system can read them.

- [ ] **Step 1: Create src/cli.rs**

```rust
use bevy::prelude::*;
use clap::Parser;

#[derive(Parser, Debug, Clone)]
#[command(version, about = "NPC Physics Sandbox")]
pub struct Cli {
    /// Enable autonomous LLM-driven NPC behavior. When off, only manual mouse controls work.
    #[arg(long, default_value_t = false)]
    pub autonomous: bool,

    /// Ollama endpoint.
    #[arg(long, default_value = "http://localhost:11434")]
    pub ollama_url: String,

    /// Model tag (must be pulled in Ollama).
    #[arg(long, default_value = "gemma4:e4b")]
    pub model: String,

    /// Seconds between per-NPC LLM ticks (staggered starting offset = index * 0.5s).
    #[arg(long, default_value_t = 3.0)]
    pub think_interval_secs: f32,
}

#[derive(Resource, Clone, Debug)]
pub struct AppConfig {
    pub autonomous: bool,
    pub ollama_url: String,
    pub model: String,
    pub think_interval_secs: f32,
}

impl From<Cli> for AppConfig {
    fn from(cli: Cli) -> Self {
        Self {
            autonomous: cli.autonomous,
            ollama_url: cli.ollama_url,
            model: cli.model,
            think_interval_secs: cli.think_interval_secs,
        }
    }
}
```

- [ ] **Step 2: Expose from lib.rs and parse in main.rs**

Modify `src/lib.rs` — add `pub mod cli;` at the top (alphabetical order: after `pub mod` declarations, whatever is cleanest).

Modify `src/main.rs` — at the very top of `main()`, before `App::new()`:

```rust
use clap::Parser;
use npc_sandbox::cli::{AppConfig, Cli};

fn main() {
    let cli = Cli::parse();
    let config = AppConfig::from(cli);

    App::new()
        .insert_resource(config)
        // ... (rest unchanged)
```

Keep all existing `use` imports and plugin registrations.

- [ ] **Step 3: Verify**

Run: `cargo build && ./target/debug/npc_sandbox --help`
Expected: help text lists `--autonomous`, `--ollama-url`, `--model`, `--think-interval-secs`.

Also run: `cargo run` (no flags) — the existing manual-control behavior must be unchanged.

- [ ] **Step 4: Commit**

```bash
git add Cargo.toml src/cli.rs src/lib.rs src/main.rs
git commit -m "feat: CLI args and AppConfig resource"
```

---

## Task 3: Named component + scene entity tagging

**Files:**
- Modify: `src/npc/components.rs`
- Modify: `src/scene/hand_authored.rs`
- Modify: `src/physics/character.rs`

Every entity the LLM can reference needs a stable string name. Perception translates entity IDs into names; actions translate names back into entities.

- [ ] **Step 1: Add Named component**

Append to `src/npc/components.rs`:

```rust
/// Human-readable identifier used in prompts and action targets.
/// Must be unique in the scene; no spaces (underscore_snake_case).
#[derive(Component, Clone, Debug)]
pub struct Named(pub String);

impl Named {
    pub fn new(name: impl Into<String>) -> Self { Self(name.into()) }
}
```

- [ ] **Step 2: Tag character spawn**

Modify `src/physics/character.rs`. Update the import:

```rust
use crate::npc::components::{
    ArmLink, ArmSegment, ArmSide, ArmTarget, Character, GrabRig, HeldObject, Intent, MotorState, Named,
};
```

Inside `spawn_character`, add `Named::new(name)` to the body's spawn tuple — place it next to the existing `Character { ... }` line. The function signature already takes `name: &str`.

- [ ] **Step 3: Tag scene entities**

Modify `src/scene/hand_authored.rs`. Import `Named`:

```rust
use crate::npc::components::Named;
```

Give each grabbable block a distinct name and tag the goal mat and table. Replace the block loop and add names to the table + mat:

```rust
// Table top
commands.spawn((
    Mesh3d(meshes.add(Cuboid::new(2.0, 0.1, 1.0))),
    MeshMaterial3d(table_top_mat),
    Transform::from_xyz(3.0, 1.0, 0.0),
    RigidBody::Fixed,
    Collider::cuboid(1.0, 0.05, 0.5),
    Named::new("table"),
));

// (legs — no Named, not LLM-referenceable)

// Blocks
let blocks = [
    (Color::srgb(0.2, 0.4, 0.9), "blue_block"),
    (Color::srgb(0.9, 0.2, 0.2), "red_block"),
    (Color::srgb(0.2, 0.9, 0.2), "green_block"),
    (Color::srgb(0.9, 0.9, 0.2), "yellow_block"),
];
for (i, (color, name)) in blocks.iter().enumerate() {
    let x = 3.0 + (i as f32 - 1.5) * 0.35;
    commands.spawn((
        Mesh3d(meshes.add(Cuboid::new(0.2, 0.2, 0.2))),
        MeshMaterial3d(materials.add(*color)),
        Transform::from_xyz(x, 1.2, 0.0),
        RigidBody::Dynamic,
        Collider::cuboid(0.1, 0.1, 0.1),
        Velocity::default(),
        Named::new(*name),
    ));
}

// Goal mat
commands.spawn((
    Mesh3d(meshes.add(Cuboid::new(1.0, 0.01, 1.0))),
    MeshMaterial3d(materials.add(Color::srgb(0.8, 0.1, 0.1))),
    Transform::from_xyz(-2.0, 0.005, 0.0),
    Named::new("red_mat"),
));
```

- [ ] **Step 4: Verify**

Run: `cargo build && cargo test`
Expected: builds; 14 pre-existing tests still pass.

- [ ] **Step 5: Commit**

```bash
git add src/npc/components.rs src/scene/hand_authored.rs src/physics/character.rs
git commit -m "feat: Named component and scene/character entity tagging"
```

---

## Task 4: Named entity lookup helper (pure, TDD)

**Files:**
- Create: `src/npc/actions.rs` (the lookup lives here alongside action dispatch later)
- Modify: `src/npc/mod.rs`
- Create: `tests/entity_lookup_test.rs`

Pure helper: given a list of `(Entity, &str)` pairs and a lookup name, return `Option<Entity>`. Keeping it pure means we can test without an `App`.

- [ ] **Step 1: Write failing tests**

Create `tests/entity_lookup_test.rs`:

```rust
use bevy::prelude::Entity;
use npc_sandbox::npc::actions::find_entity_by_name;

#[test]
fn finds_existing_name() {
    let e1 = Entity::from_raw(1);
    let e2 = Entity::from_raw(2);
    let pairs = vec![(e1, "alice"), (e2, "blue_block")];
    assert_eq!(find_entity_by_name(&pairs, "blue_block"), Some(e2));
    assert_eq!(find_entity_by_name(&pairs, "alice"), Some(e1));
}

#[test]
fn missing_name_returns_none() {
    let e1 = Entity::from_raw(1);
    let pairs = vec![(e1, "alice")];
    assert_eq!(find_entity_by_name(&pairs, "bob"), None);
}

#[test]
fn empty_list_returns_none() {
    let pairs: Vec<(Entity, &str)> = vec![];
    assert_eq!(find_entity_by_name(&pairs, "anything"), None);
}

#[test]
fn case_sensitive() {
    let e1 = Entity::from_raw(1);
    let pairs = vec![(e1, "Alice")];
    assert_eq!(find_entity_by_name(&pairs, "alice"), None);
    assert_eq!(find_entity_by_name(&pairs, "Alice"), Some(e1));
}
```

- [ ] **Step 2: Run to verify failure**

Run: `cargo test --test entity_lookup_test`
Expected: compile error (`npc_sandbox::npc::actions` module missing).

- [ ] **Step 3: Implement**

Create `src/npc/actions.rs`:

```rust
use bevy::prelude::Entity;

/// Linear lookup over (entity, name) pairs. Case-sensitive, exact match.
/// Returns the first match or None.
///
/// We accept a slice of pairs rather than a Query so this fn is testable
/// outside Bevy; the Bevy-side wrapper builds the pair list from a query.
pub fn find_entity_by_name(pairs: &[(Entity, &str)], name: &str) -> Option<Entity> {
    pairs.iter().find(|(_, n)| *n == name).map(|(e, _)| *e)
}
```

- [ ] **Step 4: Expose**

Modify `src/npc/mod.rs` — add `pub mod actions;` in alphabetical order.

- [ ] **Step 5: Verify**

Run: `cargo test --test entity_lookup_test`
Expected: 4/4 pass.

- [ ] **Step 6: Commit**

```bash
git add src/npc/actions.rs src/npc/mod.rs tests/entity_lookup_test.rs
git commit -m "feat: entity-name lookup helper (pure, TDD)"
```

---

## Task 5: Goal, EventBuffer, Brain components

**Files:**
- Modify: `src/npc/components.rs`

Type plumbing. No systems yet.

- [ ] **Step 1: Append component definitions**

Append to `src/npc/components.rs`:

```rust
use std::collections::VecDeque;
use std::time::Duration;

/// Natural-language goal the NPC is currently pursuing. Mutated by Brain via LLM calls.
#[derive(Component, Clone, Debug, Default)]
pub struct Goal(pub String);

/// Categorized event for the NPC's rolling buffer.
#[derive(Clone, Debug)]
pub enum EventKind {
    ActionStarted(String),   // "you started walking to blue_block"
    ActionCompleted(String), // "you arrived at blue_block"
    ActionFailed(String),    // "you couldn't reach blue_block"
    Observation(String),     // "blue_block moved"
}

impl EventKind {
    pub fn as_text(&self) -> &str {
        match self {
            EventKind::ActionStarted(s)
            | EventKind::ActionCompleted(s)
            | EventKind::ActionFailed(s)
            | EventKind::Observation(s) => s,
        }
    }
}

/// Rolling ring buffer; spec says 6 entries.
#[derive(Component, Clone, Debug, Default)]
pub struct EventBuffer {
    pub events: VecDeque<EventKind>,
}

impl EventBuffer {
    pub const CAPACITY: usize = 6;

    pub fn push(&mut self, ev: EventKind) {
        if self.events.len() == Self::CAPACITY {
            self.events.pop_front();
        }
        self.events.push_back(ev);
    }
}

/// Strategic brain: tracks when to next invoke the LLM.
#[derive(Component, Debug)]
pub struct Brain {
    /// Time remaining until the next scheduled LLM tick.
    pub time_to_next_tick: Duration,
    /// The interval between ticks (taken from AppConfig at spawn time).
    pub tick_interval: Duration,
    /// True when an LLM call is currently in flight — prevents double-dispatch.
    pub pending: bool,
    /// Last action the LLM returned, for overlay display.
    pub last_action_summary: Option<String>,
    /// Last perception prompt (trimmed), for overlay / debug.
    pub last_prompt_preview: Option<String>,
}

impl Brain {
    pub fn new(interval: Duration, stagger: Duration) -> Self {
        Self {
            time_to_next_tick: stagger,
            tick_interval: interval,
            pending: false,
            last_action_summary: None,
            last_prompt_preview: None,
        }
    }
}
```

- [ ] **Step 2: Verify**

Run: `cargo build`
Expected: compiles. New unused-warnings are acceptable.

- [ ] **Step 3: Commit**

```bash
git add src/npc/components.rs
git commit -m "feat: Goal, EventBuffer, EventKind, Brain components"
```

---

## Task 6: LlmProvider trait + MockLlmProvider

**Files:**
- Create: `src/llm/mod.rs`
- Create: `src/llm/provider.rs`
- Modify: `src/lib.rs`

The provider trait is async. We use `async-trait` so we can store `Box<dyn LlmProvider>`.

- [ ] **Step 1: Create src/llm/mod.rs**

```rust
pub mod provider;
pub mod ollama;
```

Note: `ollama.rs` is stubbed in the next step and filled in Task 7.

- [ ] **Step 2: Create src/llm/provider.rs**

```rust
use async_trait::async_trait;
use serde_json::Value;

#[derive(Debug, thiserror::Error)]
pub enum LlmError {
    #[error("network error: {0}")]
    Network(String),
    #[error("invalid response: {0}")]
    InvalidResponse(String),
    #[error("timeout")]
    Timeout,
    #[error("provider error: {0}")]
    Other(String),
}

#[async_trait]
pub trait LlmProvider: Send + Sync {
    /// Run a single turn. `system` is the system prompt, `user` is the user message,
    /// `schema` is a JSON schema the provider should constrain output to.
    /// Returns the parsed JSON value (NOT a string) — i.e. the model's constrained reply.
    async fn chat(
        &self,
        system: &str,
        user: &str,
        schema: &Value,
    ) -> Result<Value, LlmError>;
}

/// Test double: returns preset responses in FIFO order. If the queue runs out,
/// every subsequent call returns `LlmError::Other("mock exhausted")`.
pub struct MockLlmProvider {
    pub responses: tokio::sync::Mutex<std::collections::VecDeque<Result<Value, LlmError>>>,
}

impl MockLlmProvider {
    pub fn new(responses: Vec<Result<Value, LlmError>>) -> Self {
        Self {
            responses: tokio::sync::Mutex::new(responses.into()),
        }
    }
}

#[async_trait]
impl LlmProvider for MockLlmProvider {
    async fn chat(&self, _system: &str, _user: &str, _schema: &Value) -> Result<Value, LlmError> {
        let mut q = self.responses.lock().await;
        q.pop_front().unwrap_or_else(|| Err(LlmError::Other("mock exhausted".into())))
    }
}
```

Note: uses `thiserror` which is not yet a dep. Add it now by appending to `[dependencies]` in `Cargo.toml`:

```toml
thiserror = "1"
```

- [ ] **Step 3: Stub ollama.rs (filled in Task 7)**

Create `src/llm/ollama.rs`:

```rust
// Filled in Task 7.
```

- [ ] **Step 4: Expose**

Modify `src/lib.rs` — add `pub mod llm;` in alphabetical position.

- [ ] **Step 5: Verify**

Run: `cargo build`
Expected: compiles.

- [ ] **Step 6: Commit**

```bash
git add Cargo.toml src/llm/ src/lib.rs
git commit -m "feat: LlmProvider trait + MockLlmProvider test double"
```

---

## Task 7: OllamaProvider HTTP impl + startup reachability check

**Files:**
- Modify: `src/llm/ollama.rs`
- Modify: `src/main.rs`

`OllamaProvider::chat` posts to `POST {url}/api/chat` with `{model, messages, format, stream:false}`. `format` is the JSON schema, which Ollama uses for grammar-constrained decoding — malformed tool calls become effectively impossible.

Startup check: on app start in autonomous mode, make a blocking HTTP GET to `{url}/api/tags` (list models). If it fails, log a clear message but don't panic — the user may want to start Ollama after launching.

- [ ] **Step 1: Fill src/llm/ollama.rs**

```rust
use crate::llm::provider::{LlmError, LlmProvider};
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::time::Duration;

const TIMEOUT: Duration = Duration::from_secs(10);

pub struct OllamaProvider {
    pub url: String,
    pub model: String,
    client: reqwest::Client,
}

impl OllamaProvider {
    pub fn new(url: impl Into<String>, model: impl Into<String>) -> Self {
        let client = reqwest::Client::builder()
            .timeout(TIMEOUT)
            .build()
            .expect("reqwest client");
        Self { url: url.into(), model: model.into(), client }
    }

    /// Blocking reachability probe. Returns Ok(()) if Ollama answers `/api/tags`.
    /// Intended for a one-shot startup check — spin up a runtime to run it.
    pub fn check_reachable_blocking(url: &str) -> Result<(), String> {
        let rt = tokio::runtime::Runtime::new().map_err(|e| e.to_string())?;
        rt.block_on(async {
            let client = reqwest::Client::builder()
                .timeout(Duration::from_secs(3))
                .build()
                .map_err(|e| e.to_string())?;
            let resp = client
                .get(format!("{}/api/tags", url))
                .send()
                .await
                .map_err(|e| format!("Ollama unreachable at {}: {}", url, e))?;
            if resp.status().is_success() {
                Ok(())
            } else {
                Err(format!("Ollama responded with HTTP {}", resp.status()))
            }
        })
    }
}

#[derive(Serialize)]
struct ChatRequest<'a> {
    model: &'a str,
    messages: Vec<Message<'a>>,
    format: &'a Value,
    stream: bool,
}

#[derive(Serialize)]
struct Message<'a> {
    role: &'a str,
    content: &'a str,
}

#[derive(Deserialize)]
struct ChatResponse {
    message: MessageOwned,
}

#[derive(Deserialize)]
struct MessageOwned {
    #[allow(dead_code)]
    role: String,
    content: String,
}

#[async_trait]
impl LlmProvider for OllamaProvider {
    async fn chat(&self, system: &str, user: &str, schema: &Value) -> Result<Value, LlmError> {
        let body = ChatRequest {
            model: &self.model,
            messages: vec![
                Message { role: "system", content: system },
                Message { role: "user", content: user },
            ],
            format: schema,
            stream: false,
        };
        let resp = self
            .client
            .post(format!("{}/api/chat", self.url))
            .json(&body)
            .send()
            .await
            .map_err(|e| {
                if e.is_timeout() { LlmError::Timeout } else { LlmError::Network(e.to_string()) }
            })?;
        if !resp.status().is_success() {
            return Err(LlmError::Other(format!("HTTP {}", resp.status())));
        }
        let parsed: ChatResponse = resp
            .json()
            .await
            .map_err(|e| LlmError::InvalidResponse(e.to_string()))?;
        let value: Value = serde_json::from_str(&parsed.message.content)
            .map_err(|e| LlmError::InvalidResponse(format!("content not JSON: {}", e)))?;
        Ok(value)
    }
}
```

- [ ] **Step 2: Wire startup reachability check**

In `src/main.rs`, after `let config = AppConfig::from(cli);` but before `App::new()`, add:

```rust
use npc_sandbox::llm::ollama::OllamaProvider;

if config.autonomous {
    match OllamaProvider::check_reachable_blocking(&config.ollama_url) {
        Ok(()) => eprintln!("[ollama] reachable at {}", config.ollama_url),
        Err(e) => eprintln!(
            "[ollama] WARNING: {}. Start Ollama with `ollama serve` \
             and pull the model with `ollama pull {}`. Autonomous NPCs will emit `wait` until reachable.",
            e, config.model
        ),
    }
}
```

No panic — the sim keeps running. Brain systems will surface failures as `wait` actions.

- [ ] **Step 3: Verify**

Run `cargo build`. Expected: compiles.

Run `cargo run -- --autonomous` with Ollama NOT running. Expected: warning printed, window still opens.

Run `cargo run -- --autonomous` with Ollama running. Expected: `[ollama] reachable at http://localhost:11434`.

- [ ] **Step 4: Commit**

```bash
git add src/llm/ollama.rs src/main.rs
git commit -m "feat: OllamaProvider HTTP impl and startup reachability check"
```

---

## Task 8: NpcAction enum + JSON schema

**Files:**
- Modify: `src/npc/actions.rs`

Four Phase-2 actions: `walk_to`, `grab`, `drop`, `wait`. Each has a fixed JSON shape. Ollama's `format` field constrains the model to match the schema exactly.

- [ ] **Step 1: Append NpcAction and schema to actions.rs**

Append to `src/npc/actions.rs`:

```rust
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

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
```

Note: the conditional `required` on walk_to/grab isn't universally enforced by all JSON-schema validators — Ollama's grammar engine respects `required` on the top-level object. For robustness we treat a missing `target` as an invalid action at dispatch time (see Task 12).

- [ ] **Step 2: Quick sanity test — round-trip**

Add to the bottom of `src/npc/actions.rs`:

```rust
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
```

- [ ] **Step 3: Run tests**

Run: `cargo test --lib actions`
Expected: 4/4 pass.

- [ ] **Step 4: Commit**

```bash
git add src/npc/actions.rs
git commit -m "feat: NpcAction enum + JSON schema with round-trip tests"
```

---

## Task 9: Perception — salient entity filter (pure, TDD)

**Files:**
- Create: `src/npc/perception.rs`
- Modify: `src/npc/mod.rs`
- Create: `tests/perception_test.rs` (salient-filter tests only; builder tests added in Task 11)

Takes a slice of `EntitySnapshot` structs and filters to the most relevant, per the design spec.

- [ ] **Step 1: Write failing tests**

Create `tests/perception_test.rs`:

```rust
use bevy::math::Vec3;
use npc_sandbox::npc::perception::{select_salient, EntitySnapshot, MAX_SALIENT};

fn snap(name: &str, pos: Vec3, vel: Vec3, goal_tagged: bool) -> EntitySnapshot {
    EntitySnapshot { name: name.into(), position: pos, velocity: vel, goal_tagged }
}

#[test]
fn selects_nearby_and_drops_far_ones() {
    let npc_pos = Vec3::ZERO;
    let entities = vec![
        snap("near", Vec3::new(1.0, 0.0, 0.0), Vec3::ZERO, false),
        snap("far", Vec3::new(20.0, 0.0, 0.0), Vec3::ZERO, false),
    ];
    let selected = select_salient(npc_pos, &entities);
    assert_eq!(selected.len(), 1);
    assert_eq!(selected[0].name, "near");
}

#[test]
fn includes_moving_entities_even_if_far() {
    let npc_pos = Vec3::ZERO;
    let entities = vec![
        snap("far_static", Vec3::new(20.0, 0.0, 0.0), Vec3::ZERO, false),
        snap("far_moving", Vec3::new(20.0, 0.0, 0.0), Vec3::new(0.5, 0.0, 0.0), false),
    ];
    let selected = select_salient(npc_pos, &entities);
    assert_eq!(selected.len(), 1);
    assert_eq!(selected[0].name, "far_moving");
}

#[test]
fn includes_goal_tagged_even_if_far_and_static() {
    let npc_pos = Vec3::ZERO;
    let entities = vec![
        snap("far_goal", Vec3::new(20.0, 0.0, 0.0), Vec3::ZERO, true),
    ];
    let selected = select_salient(npc_pos, &entities);
    assert_eq!(selected.len(), 1);
    assert_eq!(selected[0].name, "far_goal");
}

#[test]
fn caps_at_max_salient() {
    let npc_pos = Vec3::ZERO;
    let entities: Vec<_> = (0..(MAX_SALIENT as i32 + 5))
        .map(|i| snap(&format!("e{}", i), Vec3::new(i as f32 * 0.1, 0.0, 0.0), Vec3::ZERO, false))
        .collect();
    let selected = select_salient(npc_pos, &entities);
    assert_eq!(selected.len(), MAX_SALIENT);
}

#[test]
fn moving_entities_lifted_to_top() {
    let npc_pos = Vec3::ZERO;
    let entities = vec![
        snap("near_static", Vec3::new(1.0, 0.0, 0.0), Vec3::ZERO, false),
        snap("far_moving", Vec3::new(5.0, 0.0, 0.0), Vec3::new(0.5, 0.0, 0.0), false),
    ];
    let selected = select_salient(npc_pos, &entities);
    // far_moving must appear before near_static because moving entities are lifted
    assert_eq!(selected[0].name, "far_moving");
    assert_eq!(selected[1].name, "near_static");
}
```

- [ ] **Step 2: Run to verify failure**

Run: `cargo test --test perception_test`
Expected: compile error (module missing).

- [ ] **Step 3: Implement the filter**

Create `src/npc/perception.rs`:

```rust
use bevy::math::Vec3;

/// Max entities to include in a prompt. Design spec says ~12.
pub const MAX_SALIENT: usize = 12;
/// Distance cap for stationary entities.
pub const DISTANCE_CAP: f32 = 8.0;
/// Velocity threshold above which an entity is considered "moving".
pub const MOVING_THRESHOLD: f32 = 0.1;

#[derive(Debug, Clone)]
pub struct EntitySnapshot {
    pub name: String,
    pub position: Vec3,
    pub velocity: Vec3,
    pub goal_tagged: bool,
}

/// Select up to MAX_SALIENT entities most worth mentioning to the NPC.
/// Rule: include if (distance ≤ 8m) OR (velocity magnitude > 0.1 m/s) OR (goal_tagged).
/// Sort: moving entities first, then by ascending distance.
pub fn select_salient(npc_pos: Vec3, entities: &[EntitySnapshot]) -> Vec<EntitySnapshot> {
    let mut filtered: Vec<EntitySnapshot> = entities
        .iter()
        .filter(|e| {
            let dist = e.position.distance(npc_pos);
            let moving = e.velocity.length() > MOVING_THRESHOLD;
            dist <= DISTANCE_CAP || moving || e.goal_tagged
        })
        .cloned()
        .collect();

    filtered.sort_by(|a, b| {
        let a_moving = a.velocity.length() > MOVING_THRESHOLD;
        let b_moving = b.velocity.length() > MOVING_THRESHOLD;
        match (a_moving, b_moving) {
            (true, false) => std::cmp::Ordering::Less,
            (false, true) => std::cmp::Ordering::Greater,
            _ => {
                let da = a.position.distance(npc_pos);
                let db = b.position.distance(npc_pos);
                da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
            }
        }
    });

    filtered.truncate(MAX_SALIENT);
    filtered
}
```

- [ ] **Step 4: Expose**

Modify `src/npc/mod.rs` — add `pub mod perception;` in alphabetical order.

- [ ] **Step 5: Run tests**

Run: `cargo test --test perception_test`
Expected: 5/5 pass.

- [ ] **Step 6: Commit**

```bash
git add src/npc/perception.rs src/npc/mod.rs tests/perception_test.rs
git commit -m "feat: salient entity filter for perception (pure, TDD)"
```

---

## Task 10: Perception — direction descriptor (pure, TDD)

**Files:**
- Modify: `src/npc/perception.rs`
- Modify: `tests/perception_test.rs`

Helper: given a relative position (from NPC-centric coords where +X=right, +Z=forward, +Y=up), produce "1.5m in front of you", "2m to your left", "0.5m behind you", etc.

- [ ] **Step 1: Append failing tests**

Append to `tests/perception_test.rs`:

```rust
use npc_sandbox::npc::perception::describe_relative_xz;

#[test]
fn describes_directly_in_front() {
    let s = describe_relative_xz(Vec3::new(0.0, 0.0, 2.0));
    assert!(s.contains("in front"));
    assert!(s.contains("2m") || s.contains("2.0m"));
}

#[test]
fn describes_to_the_right() {
    let s = describe_relative_xz(Vec3::new(3.0, 0.0, 0.0));
    assert!(s.contains("right"));
}

#[test]
fn describes_to_the_left() {
    let s = describe_relative_xz(Vec3::new(-3.0, 0.0, 0.0));
    assert!(s.contains("left"));
}

#[test]
fn describes_behind() {
    let s = describe_relative_xz(Vec3::new(0.0, 0.0, -2.0));
    assert!(s.contains("behind"));
}

#[test]
fn describes_diagonals() {
    // Forward + right — should mention both or a diagonal phrase.
    let s = describe_relative_xz(Vec3::new(2.0, 0.0, 2.0));
    assert!(s.contains("front-right") || (s.contains("front") && s.contains("right")));
}

#[test]
fn ignores_y_axis() {
    // Same XZ, different Y: description must not change.
    let s1 = describe_relative_xz(Vec3::new(0.0, 0.0, 2.0));
    let s2 = describe_relative_xz(Vec3::new(0.0, 5.0, 2.0));
    assert_eq!(s1, s2);
}
```

- [ ] **Step 2: Run tests to verify failure**

Run: `cargo test --test perception_test`
Expected: compile errors / test failures (function missing).

- [ ] **Step 3: Implement descriptor**

Append to `src/npc/perception.rs`:

```rust
/// Describe a position relative to the NPC's facing using only XZ plane.
/// Convention: +X = right, +Z = forward (Bevy's default camera/forward convention
/// for this project — NPC faces +Z at rest). Y is ignored.
pub fn describe_relative_xz(rel: Vec3) -> String {
    let x = rel.x;
    let z = rel.z;
    let dist = (x * x + z * z).sqrt();

    let fb = if z > 0.5 { "front" } else if z < -0.5 { "behind" } else { "" };
    let lr = if x > 0.5 { "right" } else if x < -0.5 { "left" } else { "" };

    let direction = match (fb, lr) {
        ("front", "right") => "front-right".to_string(),
        ("front", "left")  => "front-left".to_string(),
        ("behind", "right") => "behind-right".to_string(),
        ("behind", "left")  => "behind-left".to_string(),
        ("front", "")       => "in front".to_string(),
        ("behind", "")      => "behind".to_string(),
        ("", "right")       => "to your right".to_string(),
        ("", "left")        => "to your left".to_string(),
        _                   => "right here".to_string(),
    };

    // Round to one decimal, drop trailing .0.
    let dist_str = if (dist - dist.round()).abs() < 0.05 {
        format!("{}m", dist.round() as i32)
    } else {
        format!("{:.1}m", dist)
    };

    // "in front" / "behind" take "of you"; others are self-contained phrases.
    match direction.as_str() {
        "in front" | "behind" => format!("{} {} of you", dist_str, direction),
        "right here"          => "right next to you".into(),
        _                     => format!("{} {}", dist_str, direction),
    }
}
```

- [ ] **Step 4: Run tests**

Run: `cargo test --test perception_test`
Expected: all (5 salient + 6 direction = 11) pass.

- [ ] **Step 5: Commit**

```bash
git add src/npc/perception.rs tests/perception_test.rs
git commit -m "feat: describe_relative_xz direction helper (pure, TDD)"
```

---

## Task 11: Perception — full prompt builder

**Files:**
- Modify: `src/npc/perception.rs`
- Modify: `tests/perception_test.rs`

Assembles identity + self-state + salient entities + recent events into a prompt string. Pure function of inputs.

- [ ] **Step 1: Append types and builder to perception.rs**

Append to `src/npc/perception.rs`:

```rust
use crate::npc::components::{EventBuffer, EventKind};

/// Per-NPC inputs to the perception builder. Assembled from Bevy queries
/// on the Bevy side; pure data so the builder stays testable.
#[derive(Debug, Clone)]
pub struct NpcPerception<'a> {
    pub name: &'a str,
    pub personality: &'a str,
    pub goal: &'a str,
    pub position: Vec3,
    pub is_holding: Option<&'a str>,  // name of held entity, if any
    pub events: &'a EventBuffer,
    pub entities: &'a [EntitySnapshot],
}

/// Build the full prompt string. Deterministic: same inputs → same output.
pub fn build_prompt(p: &NpcPerception) -> String {
    let mut out = String::new();

    // Identity
    out.push_str(&format!("You are {}.\n", p.name));
    if !p.personality.is_empty() {
        out.push_str(&format!("{}\n", p.personality));
    }
    if !p.goal.is_empty() {
        out.push_str(&format!("Your goal: {}\n", p.goal));
    }
    out.push('\n');

    // Self state
    out.push_str("You are standing. ");
    match p.is_holding {
        Some(name) => out.push_str(&format!("You are holding {}.\n", name)),
        None => out.push_str("Your hands are empty.\n"),
    }
    out.push('\n');

    // Salient entities
    let salient = select_salient(p.position, p.entities);
    if salient.is_empty() {
        out.push_str("You see nothing notable around you.\n");
    } else {
        out.push_str("Around you:\n");
        for e in &salient {
            let rel = e.position - p.position;
            out.push_str(&format!(
                "- {} ({})\n",
                e.name,
                describe_relative_xz(rel),
            ));
        }
    }
    out.push('\n');

    // Events
    if p.events.events.is_empty() {
        out.push_str("Recent events: (none)\n");
    } else {
        out.push_str("Recent events:\n");
        for ev in p.events.events.iter() {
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

    // Instructions (the schema itself is passed separately to the LLM via format)
    out.push_str(
        "Respond with ONE action as JSON. Valid actions:\n\
         - {\"action\":\"walk_to\",\"target\":\"<name>\"}\n\
         - {\"action\":\"grab\",\"target\":\"<name>\"}\n\
         - {\"action\":\"drop\"}\n\
         - {\"action\":\"wait\"}\n\
         Choose the action that best pursues your goal.",
    );

    out
}
```

- [ ] **Step 2: Add snapshot-style tests**

Append to `tests/perception_test.rs`:

```rust
use npc_sandbox::npc::components::{EventBuffer, EventKind};
use npc_sandbox::npc::perception::{build_prompt, NpcPerception};

#[test]
fn prompt_contains_identity_goal_and_entities() {
    let events = EventBuffer::default();
    let entities = vec![
        EntitySnapshot {
            name: "blue_block".into(),
            position: Vec3::new(2.0, 0.0, 2.0),
            velocity: Vec3::ZERO,
            goal_tagged: false,
        },
    ];
    let p = NpcPerception {
        name: "Alice",
        personality: "You are curious.",
        goal: "explore the room",
        position: Vec3::ZERO,
        is_holding: None,
        events: &events,
        entities: &entities,
    };
    let s = build_prompt(&p);
    assert!(s.contains("You are Alice"));
    assert!(s.contains("curious"));
    assert!(s.contains("explore the room"));
    assert!(s.contains("blue_block"));
    assert!(s.contains("hands are empty"));
    assert!(s.contains("Recent events: (none)"));
    assert!(s.contains("walk_to"));
}

#[test]
fn prompt_reflects_held_object() {
    let events = EventBuffer::default();
    let p = NpcPerception {
        name: "Alice",
        personality: "",
        goal: "",
        position: Vec3::ZERO,
        is_holding: Some("red_block"),
        events: &events,
        entities: &[],
    };
    let s = build_prompt(&p);
    assert!(s.contains("holding red_block"));
}

#[test]
fn prompt_lists_recent_events() {
    let mut events = EventBuffer::default();
    events.push(EventKind::ActionStarted("walking to blue_block".into()));
    events.push(EventKind::ActionCompleted("arrived at blue_block".into()));
    let p = NpcPerception {
        name: "Alice",
        personality: "",
        goal: "",
        position: Vec3::ZERO,
        is_holding: None,
        events: &events,
        entities: &[],
    };
    let s = build_prompt(&p);
    assert!(s.contains("walking to blue_block"));
    assert!(s.contains("arrived at blue_block"));
}

#[test]
fn deterministic_same_inputs_same_output() {
    let events = EventBuffer::default();
    let entities = vec![EntitySnapshot {
        name: "block".into(),
        position: Vec3::new(1.0, 0.0, 0.0),
        velocity: Vec3::ZERO,
        goal_tagged: false,
    }];
    let p = NpcPerception {
        name: "Alice", personality: "", goal: "", position: Vec3::ZERO,
        is_holding: None, events: &events, entities: &entities,
    };
    assert_eq!(build_prompt(&p), build_prompt(&p));
}
```

- [ ] **Step 3: Run all perception tests**

Run: `cargo test --test perception_test`
Expected: 15/15 pass (5 salient + 6 direction + 4 builder).

- [ ] **Step 4: Commit**

```bash
git add src/npc/perception.rs tests/perception_test.rs
git commit -m "feat: full perception prompt builder with snapshot tests"
```

---

## Task 12: Action dispatcher

**Files:**
- Modify: `src/npc/actions.rs`

Translates `NpcAction` into a mutation of the NPC's `Intent` component. Uses `find_entity_by_name` to resolve targets. If resolution fails, the dispatcher returns an error string that the caller writes to `EventBuffer`.

- [ ] **Step 1: Append dispatcher**

Append to `src/npc/actions.rs`:

```rust
use crate::npc::components::Intent;
use bevy::math::Vec3;
use bevy::prelude::Transform;

/// Translate a chosen NpcAction into an Intent mutation, given a name lookup.
/// Returns Ok(textual summary) on success or Err(reason) on a resolution failure
/// that should be surfaced to the LLM via EventBuffer.
pub fn dispatch_action(
    action: &NpcAction,
    lookup: &[(bevy::prelude::Entity, &str)],
    target_positions: &[(bevy::prelude::Entity, Transform)],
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
mod dispatch_tests {
    use super::*;
    use bevy::prelude::{Entity, Transform};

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
        let e = Entity::from_raw(7);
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
```

- [ ] **Step 2: Run tests**

Run: `cargo test --lib actions`
Expected: 4 schema tests + 4 dispatch tests = 8/8 pass.

- [ ] **Step 3: Commit**

```bash
git add src/npc/actions.rs
git commit -m "feat: NpcAction → Intent dispatcher with tests"
```

---

## Task 13: Brain system — schedule and spawn async LLM tasks

**Files:**
- Create: `src/npc/brain.rs`
- Modify: `src/npc/mod.rs`

Per-Brain tick countdown; when it hits zero and `pending` is false, gather perception inputs, spawn an `IoTaskPool` task that invokes the provider, and store the task handle on the NPC.

Because each Brain holds an in-flight Task via a Component, the poller (next task) can read it back.

- [ ] **Step 1: Add Bevy dep on the tasks subcrate (already included via DefaultPlugins, but we need explicit use)**

Nothing to add to Cargo.toml — `bevy::tasks` is re-exported.

- [ ] **Step 2: Create src/npc/brain.rs**

```rust
use std::sync::Arc;
use std::time::Duration;

use bevy::prelude::*;
use bevy::tasks::{IoTaskPool, Task};
use bevy_rapier3d::prelude::Velocity;
use serde_json::Value;

use crate::cli::AppConfig;
use crate::llm::ollama::OllamaProvider;
use crate::llm::provider::{LlmError, LlmProvider};
use crate::npc::actions::{npc_action_schema, NpcAction};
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
        let system_prompt = "You control an NPC in a physics sandbox. Choose one action per turn.".to_string();
        let preview = prompt_owned.clone();

        let task = IoTaskPool::get().spawn(async move {
            let result = provider_arc.chat(&system_prompt, &prompt_owned, &schema).await;
            let action_result: Result<NpcAction, LlmError> = result.and_then(|v: Value| {
                serde_json::from_value::<NpcAction>(v)
                    .map_err(|e| LlmError::InvalidResponse(e.to_string()))
            });
            LlmCallOutcome { prompt_preview: preview, result: action_result }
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
```

- [ ] **Step 3: Expose**

Modify `src/npc/mod.rs` — add `pub mod brain;` in alphabetical order.

- [ ] **Step 4: Verify build (don't register systems yet — Task 14 does that)**

Run: `cargo build`
Expected: compiles.

- [ ] **Step 5: Commit**

```bash
git add src/npc/brain.rs src/npc/mod.rs
git commit -m "feat: Brain scheduler builds perception and spawns async LLM tasks"
```

---

## Task 14: Brain poll system + Intent dispatch

**Files:**
- Modify: `src/npc/brain.rs`

Completes the Brain cycle. Polls pending tasks; on completion, dispatches the action into the NPC's `Intent` and appends an event.

- [ ] **Step 1: Append poll system**

Append to `src/npc/brain.rs`:

```rust
use bevy::prelude::Transform;
use futures_lite::future;

use crate::npc::actions::dispatch_action;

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
```

- [ ] **Step 2: Verify build**

Run: `cargo build`
Expected: compiles.

- [ ] **Step 3: Commit**

```bash
git add src/npc/brain.rs
git commit -m "feat: Brain poll system dispatches actions into Intent"
```

---

## Task 15: Motor → EventBuffer wiring

**Files:**
- Modify: `src/npc/motor.rs`

Every time `MotorState` transitions, append an event. Keeps the LLM informed about success/failure of prior actions without needing a separate feedback channel.

- [ ] **Step 1: Append EventBuffer to motor_system query and emit events on transition**

In `src/npc/motor.rs`, modify `motor_system`:

1. Extend the query tuple to include `&mut EventBuffer` and `Option<&Named>` (the Named of the character; also extract `Option<&Named>` for the target via a side query).
2. Add `use crate::npc::components::{EventBuffer, EventKind, Named};`.
3. After the line `*state = next;`, detect transitions:

```rust
if prev != next {
    let target_name = match intent {
        Intent::Grab { target } => Some(*target),
        _ => None,
    };
    // We can't lookup target_name from inside the closure-friendly loop easily
    // without another query; pass the name in via the event's text when available.
    // For Phase 2, log the state transition itself.
    let msg = format!("state: {:?} -> {:?}", prev, next);
    events.push(EventKind::Observation(msg));

    // Specifically surface arrival and grab success as completions.
    if prev == MotorState::Walking && next == MotorState::Idle && arrived {
        events.push(EventKind::ActionCompleted("arrived at target".into()));
    }
    if prev == MotorState::Reaching && next == MotorState::Gripping {
        events.push(EventKind::ActionCompleted("grabbed target".into()));
    }
    if prev == MotorState::Holding && next == MotorState::Idle {
        events.push(EventKind::ActionCompleted("dropped held object".into()));
        let _ = target_name; // suppress unused; Phase 3 can log which entity
    }
}
```

Concretely, replace the entire `motor_system` signature and body in `src/npc/motor.rs` with:

```rust
pub fn motor_system(
    rapier: ReadRapierContext,
    transforms: Query<&Transform>,
    mut chars: Query<(
        Entity,
        &Character,
        &Intent,
        &mut MotorState,
        &Transform,
        &mut Velocity,
        &mut ArmTarget,
        &mut HeldObject,
        &GrabRig,
        &mut EventBuffer,
    )>,
    mut commands: Commands,
) {
    let Ok(ctx) = rapier.single() else { return; };

    for (_entity, ch, intent, mut state, tf, mut vel, mut arm_target, mut held, rig, mut events)
        in chars.iter_mut()
    {
        let fsm_intent = match intent {
            Intent::Idle => FsmIntent::Idle,
            Intent::WalkTo { .. } => FsmIntent::WalkTo,
            Intent::Grab { .. } => FsmIntent::Grab,
            Intent::Drop => FsmIntent::Drop,
        };

        let arrived = match intent {
            Intent::WalkTo { target, stop_within } => {
                let flat = Vec3::new(target.x - tf.translation.x, 0.0, target.z - tf.translation.z);
                flat.length() < (stop_within + ARRIVAL_EPSILON)
            }
            _ => false,
        };

        let target_entity = match intent {
            Intent::Grab { target } => Some(*target),
            _ => None,
        };

        let (in_reach, contact) = if let Some(te) = target_entity {
            if let Ok(te_tf) = transforms.get(te) {
                let planar = Vec3::new(
                    te_tf.translation.x - tf.translation.x,
                    0.0,
                    te_tf.translation.z - tf.translation.z,
                );
                let in_reach = planar.length() < REACH_RANGE;
                let contact = if let Some(hand) = rig.right_lower_arm {
                    ctx.contact_pair(hand, te).is_some()
                } else { false };
                (in_reach, contact)
            } else { (false, false) }
        } else { (false, false) };

        let prev = *state;
        let next = transition(*state, &FsmInput { intent: fsm_intent, arrived, in_reach, contact });
        *state = next;

        if prev != next {
            events.push(EventKind::Observation(format!("state: {:?} -> {:?}", prev, next)));
            if prev == MotorState::Walking && next == MotorState::Idle && arrived {
                events.push(EventKind::ActionCompleted("arrived at target".into()));
            }
            if prev == MotorState::Reaching && next == MotorState::Gripping {
                events.push(EventKind::ActionCompleted("grabbed target".into()));
            }
            if prev == MotorState::Holding && next == MotorState::Idle {
                events.push(EventKind::ActionCompleted("dropped held object".into()));
            }
        }

        match *state {
            MotorState::Walking => {
                let walk_target = match intent {
                    Intent::WalkTo { target, .. } => Some(*target),
                    Intent::Grab { target } => transforms.get(*target).ok().map(|t| t.translation),
                    _ => None,
                };
                if let Some(t) = walk_target {
                    let desired = seek(tf.translation, t, ch.max_speed, BRAKE_RADIUS);
                    vel.linvel.x = desired.x;
                    vel.linvel.z = desired.z;
                }
                arm_target.hand_target = None;
            }
            MotorState::Reaching => {
                if let Some(te) = target_entity {
                    if let Ok(te_tf) = transforms.get(te) {
                        arm_target.hand_target = Some(te_tf.translation);
                        if !in_reach {
                            let desired = seek(tf.translation, te_tf.translation, ch.max_speed, BRAKE_RADIUS);
                            vel.linvel.x = desired.x;
                            vel.linvel.z = desired.z;
                        } else {
                            vel.linvel.x *= 0.3;
                            vel.linvel.z *= 0.3;
                        }
                    }
                }
            }
            MotorState::Gripping => {
                if prev != MotorState::Gripping {
                    if let (Some(hand), Some(te)) = (rig.right_lower_arm, target_entity) {
                        let joint = FixedJointBuilder::new();
                        commands.entity(te).insert(ImpulseJoint::new(hand, joint));
                        held.0 = Some(te);
                    }
                }
            }
            MotorState::Holding => {
                if let Some(held_e) = held.0 {
                    if let Ok(t) = transforms.get(held_e) {
                        arm_target.hand_target = Some(t.translation);
                    }
                }
            }
            MotorState::Idle => {
                vel.linvel.x *= 0.5;
                vel.linvel.z *= 0.5;
                arm_target.hand_target = None;
                if prev == MotorState::Holding {
                    if let Some(held_e) = held.0.take() {
                        commands.entity(held_e).remove::<ImpulseJoint>();
                    }
                }
            }
        }
    }
}
```

Add `EventBuffer, EventKind` to the top-of-file import from `crate::npc::components`:

```rust
use crate::npc::components::{ArmTarget, Character, EventBuffer, EventKind, GrabRig, HeldObject, Intent, MotorState};
```

- [ ] **Step 2: Also attach default EventBuffer on character spawn**

Modify `src/physics/character.rs`. Add `EventBuffer` to the import:

```rust
use crate::npc::components::{
    ArmLink, ArmSegment, ArmSide, ArmTarget, Character, EventBuffer, GrabRig, HeldObject, Intent, MotorState, Named,
};
```

Add `EventBuffer::default(),` to the body spawn tuple next to `HeldObject::default(),`.

- [ ] **Step 3: Verify**

Run: `cargo build && cargo test`
Expected: compiles; 14 existing tests + any new ones pass.

- [ ] **Step 4: Commit**

```bash
git add src/npc/motor.rs src/physics/character.rs
git commit -m "feat: motor_system emits transition events into EventBuffer"
```

---

## Task 16: Wire autonomous mode into main.rs

**Files:**
- Modify: `src/main.rs`

Spawn Alice with a `Brain` + `Goal` when `--autonomous` is set. Register `init_provider`, `brain_schedule_system`, `brain_poll_system` as systems (they no-op when provider is absent).

- [ ] **Step 1: Register systems and conditionally attach Brain**

Modify `src/main.rs`:

1. Add imports near the top:

```rust
use std::time::Duration;
use npc_sandbox::npc::brain::{brain_poll_system, brain_schedule_system, default_stagger, init_provider};
use npc_sandbox::npc::components::{Brain, Goal};
```

2. Add `init_provider` to Startup systems, and both brain systems to Update. Update the `.add_systems(Startup, ...)` and `.add_systems(Update, ...)` blocks:

```rust
.add_systems(Startup, (
    ui::camera::spawn_camera,
    spawn_world,
    spawn_alice,
    scene::hand_authored::spawn_test_scene,
    init_provider,
    attach_brain_if_autonomous,
))
.add_systems(Update, (
    ui::camera::orbit_camera_system,
    ui::keyboard_harness::arrow_keys_drive_character,
    ui::keyboard_harness::left_click_sets_walk_intent,
    ui::keyboard_harness::right_click_sets_grab_intent,
    ui::keyboard_harness::q_issues_drop,
    npc::motor::motor_system,
    physics::arm_motor::arm_motor_system,
    brain_schedule_system,
    brain_poll_system,
))
```

3. Add the `attach_brain_if_autonomous` system below `spawn_alice`:

```rust
fn attach_brain_if_autonomous(
    config: Res<AppConfig>,
    mut commands: Commands,
    q: Query<Entity, With<Character>>,
) {
    if !config.autonomous { return; }
    for (i, e) in q.iter().enumerate() {
        commands.entity(e).insert((
            Brain::new(
                Duration::from_secs_f32(config.think_interval_secs),
                default_stagger(i),
            ),
            Goal("explore the room and move blocks around".to_string()),
        ));
    }
}
```

4. Make sure `Character` is imported where needed:

```rust
use npc_sandbox::npc::components::Character;
```

Adjust existing imports if already present.

- [ ] **Step 2: Verify manual mode still works**

Run: `cargo run` (no `--autonomous`)
Expected: existing manual controls work; Alice doesn't make autonomous decisions.

- [ ] **Step 3: Verify autonomous mode attempts LLM calls**

Start Ollama, pull the model:
```bash
ollama pull gemma4:e4b
ollama serve &
```

Run: `cargo run -- --autonomous`
Expected: `[ollama] reachable at http://localhost:11434` printed. After ~3 seconds Alice should start making moves (walking, grabbing) without any mouse input. It's OK if choices are weird — the goal is that actions actually fire.

- [ ] **Step 4: Commit**

```bash
git add src/main.rs
git commit -m "feat: wire autonomous mode to attach Brain + Goal when --autonomous set"
```

---

## Task 17: Minimal debug overlay

**Files:**
- Create: `src/ui/debug_overlay.rs`
- Modify: `src/ui/mod.rs`
- Modify: `src/main.rs`

Bottom-left text node: NPC name, goal, last action summary, last prompt preview. Refreshed once per second.

- [ ] **Step 1: Create overlay module**

Create `src/ui/debug_overlay.rs`:

```rust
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
```

Note: bevy 0.18 text component may require `Text::new(...)` vs older `Text::from_section(...)`. If the build errors on `Text::new`, switch to the current 0.18 text pattern. The intent is: one text node positioned absolute bottom-left showing multi-line status.

- [ ] **Step 2: Expose**

Modify `src/ui/mod.rs` — add `pub mod debug_overlay;`.

- [ ] **Step 3: Register in main.rs**

Add to Startup: `ui::debug_overlay::spawn_overlay`.
Add to Update: `ui::debug_overlay::update_overlay`.

- [ ] **Step 4: Verify**

Run: `cargo run -- --autonomous` (with Ollama running).
Expected: bottom-left text shows Alice's name, goal, updates every action with the LLM's choice and a truncated perception preview.

Run: `cargo run` (no flags).
Expected: bottom-left text reads `(no autonomous NPCs — run with --autonomous)`.

- [ ] **Step 5: Commit**

```bash
git add src/ui/debug_overlay.rs src/ui/mod.rs src/main.rs
git commit -m "feat: minimal debug overlay for brain state"
```

---

## Task 18: Final integration smoke test

**Files:**
- None (verification only)

- [ ] **Step 1: Baseline — manual mode still works**

Run: `cargo run`
- [ ] Left-click ground → Alice walks.
- [ ] Right-click a colored block on the table → Alice walks to table, extends right arm, grabs block.
- [ ] Q → Alice drops.
- [ ] Close window cleanly.

- [ ] **Step 2: Autonomous mode — LLM drives Alice**

Ensure Ollama running and `gemma4:e4b` pulled.

Run: `cargo run -- --autonomous`
- [ ] Startup log `[ollama] reachable at …` appears.
- [ ] Debug overlay shows Alice's name and goal.
- [ ] Within ~5s Alice issues an action via the LLM (walk_to / grab / drop / wait).
- [ ] The overlay's `last:` line updates with each choice.
- [ ] Alice's motor FSM responds to LLM-issued intents (visible movement).
- [ ] Error cases (LLM returns unknown target name) show `failed: …` in overlay and Alice goes Idle instead of crashing.

- [ ] **Step 3: Failure modes**

Stop Ollama mid-run:
```bash
pkill ollama
```
Expected: Alice's overlay starts showing `llm error: …`; she goes Idle; app does not crash.

Restart Ollama; Alice should recover on next tick.

- [ ] **Step 4: All tests pass**

Run: `cargo test`
Expected: all suites pass (entity_lookup 4, fsm 7, ik 3, perception 15, steering 4, action tests ~8 → ~41 total).

- [ ] **Step 5: Tag phase completion**

```bash
git commit --allow-empty -m "chore: phase 2 complete — autonomous NPC brain"
git tag phase-2
```

---

## Summary

After Phase 2 you have:

- A CLI with an `--autonomous` flag that toggles LLM control.
- An `LlmProvider` trait with both `OllamaProvider` and `MockLlmProvider` implementations.
- Grammar-constrained JSON action output via Ollama's `format` field.
- A pure, tested perception builder assembling NPC identity, self-state, salient entities (distance/motion/goal-tagged filter), and recent events.
- A per-NPC `Brain` component scheduling async LLM calls via `IoTaskPool` with a staggered tick.
- Action dispatch translating `NpcAction` → Phase 1's `Intent` via named-entity lookup.
- An `EventBuffer` fed by motor state transitions, visible in subsequent prompts.
- A bottom-left debug overlay showing goal, last action, last perception preview.

**What's still out of scope, to be planned as Phase 3+:**

- Second NPC (and the interesting social dynamics that follow).
- `say` action + `SpeechEvent` routing to perception.
- Scene generator (LLM-authored rooms) + scene loader refactor.
- User interactions: drag-with-spring-joint, right-click poke, chat text box, scene regenerate, block spawn.
- `throw` / `push` / `place_on` / `look_at` actions.
- Layer 1 reflex system (balance / flinch / stumble detection) beyond Phase 1's locked rotations.
- Goal-zone tagging and goal-region summaries in perception.
- Retry-on-parse-failure with error appended to the user message.

Phase 3 should start by watching Phase 2's demo and deciding whether Alice's behavior is compelling enough to justify the added complexity of a second NPC, or whether the LLM prompt needs more iteration first. Concrete answer comes from actually running the thing.
