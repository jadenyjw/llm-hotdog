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

/// Result of a single chat call.
pub struct ChatOutput {
    pub action: Value,
    pub thinking: Option<String>,
}

#[async_trait]
pub trait LlmProvider: Send + Sync {
    /// `image`, if Some, is JPEG bytes sent to the multimodal endpoint.
    async fn chat(
        &self,
        system: &str,
        user: &str,
        schema: &Value,
        image: Option<&[u8]>,
    ) -> Result<ChatOutput, LlmError>;
}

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
    async fn chat(
        &self,
        _system: &str,
        _user: &str,
        _schema: &Value,
        _image: Option<&[u8]>,
    ) -> Result<ChatOutput, LlmError> {
        let mut q = self.responses.lock().await;
        q.pop_front()
            .unwrap_or_else(|| Err(LlmError::Other("mock exhausted".into())))
            .map(|action| ChatOutput { action, thinking: None })
    }
}
