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
    #[arg(long, default_value_t = 7.0)]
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
