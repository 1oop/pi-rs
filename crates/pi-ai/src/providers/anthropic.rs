use async_trait::async_trait;
use pi_core::{Api, Model, PiError, PiResult};
use tokio::sync::mpsc;

use crate::{AssistantMessageStream, Context, Provider, StreamEvent, StreamOptions};

pub struct AnthropicProvider {
    client: reqwest::Client,
    api_key: String,
    base_url: String,
}

impl AnthropicProvider {
    pub fn new(api_key: impl Into<String>) -> Self {
        AnthropicProvider {
            client: reqwest::Client::new(),
            api_key: api_key.into(),
            base_url: "https://api.anthropic.com/v1".to_string(),
        }
    }

    pub fn from_env() -> PiResult<Self> {
        let api_key = std::env::var("ANTHROPIC_API_KEY")
            .map_err(|_| PiError::Config("ANTHROPIC_API_KEY not set".into()))?;
        Ok(Self::new(api_key))
    }
}

#[async_trait]
impl Provider for AnthropicProvider {
    fn api(&self) -> Api {
        "anthropic-messages".into()
    }

    async fn stream(
        &self,
        model: &Model,
        context: &Context,
        options: StreamOptions,
    ) -> PiResult<AssistantMessageStream> {
        let (sender, receiver) = mpsc::channel(100);

        let model = model.clone();
        let context = context.clone();
        let api_key = options.api_key.clone().unwrap_or_else(|| self.api_key.clone());
        let base_url = self.base_url.clone();
        let client = self.client.clone();

        tokio::spawn(async move {
            if let Err(e) = Self::stream_impl(client, base_url, api_key, model, context, sender.clone()).await {
                let _ = sender.send(StreamEvent::Error {
                    reason: pi_core::StopReason::Error,
                    error: pi_core::AssistantMessage::default(),
                }).await;
                tracing::error!("Anthropic stream error: {}", e);
            }
        });

        Ok(AssistantMessageStream::new(receiver))
    }
}

impl AnthropicProvider {
    async fn stream_impl(
        client: reqwest::Client,
        base_url: String,
        api_key: String,
        model: Model,
        context: Context,
        sender: mpsc::Sender<StreamEvent>,
    ) -> PiResult<()> {
        let url = format!("{}/messages", base_url);

        let messages = Self::build_messages(&context);

        let body = serde_json::json!({
            "model": model.id,
            "messages": messages,
            "max_tokens": 4096,
            "stream": true,
        });

        let response = client
            .post(&url)
            .header("x-api-key", &api_key)
            .header("anthropic-version", "2023-06-01")
            .header("Content-Type", "application/json")
            .json(&body)
            .send()
            .await
            .map_err(|e| PiError::Http(e.to_string()))?;

        if !response.status().is_success() {
            let status = response.status();
            let body = response.text().await.unwrap_or_default();
            return Err(PiError::Http(format!("Anthropic API error: {} - {}", status, body)));
        }

        Self::process_sse_stream(response, sender).await
    }

    fn build_messages(context: &Context) -> Vec<serde_json::Value> {
        let mut messages = Vec::new();

        for msg in &context.messages {
            match msg {
                pi_core::Message::User { content, .. } => {
                    let content_val = match content {
                        pi_core::UserContent::String(s) => {
                            serde_json::json!([{ "type": "text", "text": s }])
                        }
                        pi_core::UserContent::Parts(parts) => {
                            let parts: Vec<_> = parts
                                .iter()
                                .filter_map(|p| {
                                    match p {
                                        pi_core::Content::Text { text, .. } => {
                                            Some(serde_json::json!({ "type": "text", "text": text }))
                                        }
                                        pi_core::Content::Image { data, mime_type, .. } => {
                                            Some(serde_json::json!({
                                                "type": "image",
                                                "source": {
                                                    "type": "base64",
                                                    "media_type": mime_type,
                                                    "data": data
                                                }
                                            }))
                                        }
                                        _ => None
                                    }
                                })
                                .collect();
                            serde_json::json!(parts)
                        }
                    };
                    messages.push(serde_json::json!({
                        "role": "user",
                        "content": content_val
                    }));
                }
                pi_core::Message::Assistant { content, .. } => {
                    let text = content
                        .iter()
                        .filter_map(|c| {
                            if let pi_core::Content::Text { text, .. } = c {
                                Some(text.clone())
                            } else {
                                None
                            }
                        })
                        .collect::<Vec<_>>()
                        .join("");
                    messages.push(serde_json::json!({
                        "role": "assistant",
                        "content": text
                    }));
                }
                pi_core::Message::ToolResult { tool_call_id, content, is_error, .. } => {
                    let text = content
                        .iter()
                        .filter_map(|c| {
                            if let pi_core::Content::Text { text, .. } = c {
                                Some(text.clone())
                            } else {
                                None
                            }
                        })
                        .collect::<Vec<_>>()
                        .join("\n");
                    messages.push(serde_json::json!({
                        "role": "user",
                        "content": [{
                            "type": "tool_result",
                            "tool_use_id": tool_call_id,
                            "content": text,
                            "is_error": is_error
                        }]
                    }));
                }
            }
        }

        messages
    }

    async fn process_sse_stream(
        response: reqwest::Response,
        sender: mpsc::Sender<StreamEvent>,
    ) -> PiResult<()> {
        use futures::StreamExt;

        let mut stream = response.bytes_stream();
        let mut buffer = String::new();

        while let Some(chunk) = stream.next().await {
            let chunk = chunk.map_err(|e| PiError::Http(e.to_string()))?;
            buffer.push_str(&String::from_utf8_lossy(&chunk));

            while let Some(pos) = buffer.find("\n\n") {
                let line = buffer[..pos].to_string();
                buffer = buffer[pos + 2..].to_string();

                if line.starts_with("data: ") {
                    let data = &line[6..];
                    
                    if let Ok(parsed) = serde_json::from_str::<serde_json::Value>(data) {
                        let event_type = parsed["type"].as_str().unwrap_or("");
                        
                        match event_type {
                            "content_block_delta" => {
                                if let Some(delta) = parsed["delta"]["text"].as_str() {
                                    let _ = sender.send(StreamEvent::TextDelta {
                                        content_index: 0,
                                        delta: delta.to_string(),
                                        partial: pi_core::AssistantMessage::default(),
                                    }).await;
                                }
                            }
                            "message_stop" => {
                                let message = pi_core::AssistantMessage::default();
                                let _ = sender.send(StreamEvent::Done {
                                    reason: pi_core::StopReason::Stop,
                                    message,
                                }).await;
                                return Ok(());
                            }
                            "error" => {
                                let message = pi_core::AssistantMessage::default();
                                let _ = sender.send(StreamEvent::Error {
                                    reason: pi_core::StopReason::Error,
                                    error: message,
                                }).await;
                                return Ok(());
                            }
                            _ => {}
                        }
                    }
                }
            }
        }

        Ok(())
    }
}