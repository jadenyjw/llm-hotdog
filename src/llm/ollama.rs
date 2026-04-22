use crate::llm::provider::{ChatOutput, LlmError, LlmProvider};
use async_trait::async_trait;
use base64::Engine;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::time::Duration;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(3);

pub struct OllamaProvider {
    pub url: String,
    pub model: String,
    client: reqwest::Client,
}

impl OllamaProvider {
    pub fn new(
        url: impl Into<String>,
        model: impl Into<String>,
        total_timeout: Duration,
    ) -> Self {
        let client = reqwest::Client::builder()
            .connect_timeout(CONNECT_TIMEOUT)
            .timeout(total_timeout)
            .build()
            .expect("reqwest client");
        Self { url: url.into(), model: model.into(), client }
    }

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
    messages: Vec<Message>,
    format: &'a Value,
    stream: bool,
    think: bool,
}

#[derive(Serialize)]
struct Message {
    role: String,
    content: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    images: Vec<String>,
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
    #[serde(default)]
    thinking: Option<String>,
}

#[async_trait]
impl LlmProvider for OllamaProvider {
    async fn chat(
        &self,
        system: &str,
        user: &str,
        schema: &Value,
        image: Option<&[u8]>,
    ) -> Result<ChatOutput, LlmError> {
        let mut user_msg = Message {
            role: "user".into(),
            content: user.to_string(),
            images: Vec::new(),
        };
        if let Some(bytes) = image {
            let b64 = base64::engine::general_purpose::STANDARD.encode(bytes);
            user_msg.images.push(b64);
        }

        let body = ChatRequest {
            model: &self.model,
            messages: vec![
                Message { role: "system".into(), content: system.to_string(), images: Vec::new() },
                user_msg,
            ],
            format: schema,
            stream: false,
            think: true,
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
        let action: Value = serde_json::from_str(&parsed.message.content)
            .map_err(|e| LlmError::InvalidResponse(format!("content not JSON: {}", e)))?;
        Ok(ChatOutput { action, thinking: parsed.message.thinking })
    }
}
