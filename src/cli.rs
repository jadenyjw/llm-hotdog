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
    #[arg(long, default_value = "gemma4:26b")]
    pub model: String,

    /// Seconds between per-NPC LLM ticks (staggered starting offset = index * 0.5s).
    #[arg(long, default_value_t = 3.0)]
    pub think_interval_secs: f32,

    /// Total timeout for a single Ollama /api/chat call, in seconds. Covers model load,
    /// inference, and response body. Connect timeout is a separate fixed 3s.
    #[arg(long, default_value_t = 120)]
    pub llm_timeout_secs: u64,
}

#[derive(Resource, Clone, Debug)]
pub struct AppConfig {
    pub autonomous: bool,
    pub ollama_url: String,
    pub model: String,
    pub think_interval_secs: f32,
    pub llm_timeout_secs: u64,
}

impl From<Cli> for AppConfig {
    fn from(cli: Cli) -> Self {
        Self {
            autonomous: cli.autonomous,
            ollama_url: cli.ollama_url,
            model: cli.model,
            think_interval_secs: cli.think_interval_secs,
            llm_timeout_secs: cli.llm_timeout_secs,
        }
    }
}
