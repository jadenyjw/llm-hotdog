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
