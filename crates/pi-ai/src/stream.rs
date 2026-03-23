use pi_core::{AssistantMessage, Content, StopReason};
use tokio::sync::mpsc;

#[derive(Debug, Clone)]
pub enum StreamEvent {
    Start {
        partial: AssistantMessage,
    },
    TextStart {
        content_index: usize,
        partial: AssistantMessage,
    },
    TextDelta {
        content_index: usize,
        delta: String,
        partial: AssistantMessage,
    },
    TextEnd {
        content_index: usize,
        content: String,
        partial: AssistantMessage,
    },
    ThinkingStart {
        content_index: usize,
        partial: AssistantMessage,
    },
    ThinkingDelta {
        content_index: usize,
        delta: String,
        partial: AssistantMessage,
    },
    ThinkingEnd {
        content_index: usize,
        content: String,
        partial: AssistantMessage,
    },
    ToolCallStart {
        content_index: usize,
        partial: AssistantMessage,
    },
    ToolCallDelta {
        content_index: usize,
        delta: String,
        partial: AssistantMessage,
    },
    ToolCallEnd {
        content_index: usize,
        tool_call: Content,
        partial: AssistantMessage,
    },
    Done {
        reason: StopReason,
        message: AssistantMessage,
    },
    Error {
        reason: StopReason,
        error: AssistantMessage,
    },
}

pub struct AssistantMessageStream {
    receiver: mpsc::Receiver<StreamEvent>,
    result: Option<AssistantMessage>,
}

impl AssistantMessageStream {
    pub fn new(receiver: mpsc::Receiver<StreamEvent>) -> Self {
        AssistantMessageStream {
            receiver,
            result: None,
        }
    }

    pub async fn next(&mut self) -> Option<StreamEvent> {
        self.receiver.recv().await
    }

    pub fn result(&self) -> Option<&AssistantMessage> {
        self.result.as_ref()
    }

    pub async fn collect(mut self) -> AssistantMessage {
        while let Some(event) = self.receiver.recv().await {
            match event {
                StreamEvent::Done { message, .. } => {
                    self.result = Some(message);
                    break;
                }
                StreamEvent::Error { error, .. } => {
                    self.result = Some(error);
                    break;
                }
                _ => {}
            }
        }
        self.result.unwrap_or_else(|| AssistantMessage::default())
    }
}

impl futures::Stream for AssistantMessageStream {
    type Item = StreamEvent;

    fn poll_next(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Option<Self::Item>> {
        self.receiver.poll_recv(cx)
    }
}

#[derive(Debug, Clone, Default)]
pub struct StreamOptions {
    pub temperature: Option<f32>,
    pub max_tokens: Option<u32>,
    pub api_key: Option<String>,
    pub session_id: Option<String>,
    pub cache_retention: Option<pi_core::CacheRetention>,
    pub transport: Option<pi_core::Transport>,
    pub headers: Option<std::collections::HashMap<String, String>>,
    pub max_retry_delay_ms: Option<u64>,
    pub metadata: Option<serde_json::Value>,
    pub reasoning: Option<pi_core::ThinkingLevel>,
}

impl StreamOptions {
    pub fn with_api_key(mut self, key: impl Into<String>) -> Self {
        self.api_key = Some(key.into());
        self
    }

    pub fn with_max_tokens(mut self, max: u32) -> Self {
        self.max_tokens = Some(max);
        self
    }

    pub fn with_temperature(mut self, temp: f32) -> Self {
        self.temperature = Some(temp);
        self
    }
}