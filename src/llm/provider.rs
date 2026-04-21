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
