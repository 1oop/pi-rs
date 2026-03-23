use async_trait::async_trait;
use pi_core::{Api, Model, PiError, PiResult};
use tokio::sync::mpsc;

use crate::{AssistantMessageStream, Context, Provider, StreamEvent, StreamOptions};

pub struct OpenAiProvider {
    client: reqwest::Client,
    api_key: String,
    base_url: String,
}

impl OpenAiProvider {
    pub fn new(api_key: impl Into<String>) -> Self {
        OpenAiProvider {
            client: reqwest::Client::new(),
            api_key: api_key.into(),
            base_url: "https://api.openai.com/v1".to_string(),
        }
    }

    pub fn with_base_url(mut self, url: impl Into<String>) -> Self {
        self.base_url = url.into();
        self
    }

    pub fn from_env() -> PiResult<Self> {
        let api_key = std::env::var("OPENAI_API_KEY")
            .map_err(|_| PiError::Config("OPENAI_API_KEY not set".into()))?;
        Ok(Self::new(api_key))
    }
}

#[async_trait]
impl Provider for OpenAiProvider {
    fn api(&self) -> Api {
        "openai-completions".into()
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
                tracing::error!("OpenAI stream error: {}", e);
            }
        });

        Ok(AssistantMessageStream::new(receiver))
    }
}

impl OpenAiProvider {
    async fn stream_impl(
        client: reqwest::Client,
        base_url: String,
        api_key: String,
        model: Model,
        context: Context,
        sender: mpsc::Sender<StreamEvent>,
    ) -> PiResult<()> {
        let url = format!("{}/chat/completions", base_url);

        let messages = Self::build_messages(&context);

        let body = serde_json::json!({
            "model": model.id,
            "messages": messages,
            "stream": true,
        });

        let response = client
            .post(&url)
            .header("Authorization", format!("Bearer {}", api_key))
            .header("Content-Type", "application/json")
            .json(&body)
            .send()
            .await
            .map_err(|e| PiError::Http(e.to_string()))?;

        if !response.status().is_success() {
            let status = response.status();
            let body = response.text().await.unwrap_or_default();
            return Err(PiError::Http(format!("OpenAI API error: {} - {}", status, body)));
        }

        Self::process_sse_stream(response, sender).await
    }

    fn build_messages(context: &Context) -> Vec<serde_json::Value> {
        let mut messages = Vec::new();

        if let Some(ref prompt) = context.system_prompt {
            messages.push(serde_json::json!({
                "role": "system",
                "content": prompt
            }));
        }

        for msg in &context.messages {
            match msg {
                pi_core::Message::User { content, .. } => {
                    let content_str = match content {
                        pi_core::UserContent::String(s) => s.clone(),
                        pi_core::UserContent::Parts(parts) => {
                            parts.iter().filter_map(|p| {
                                if let pi_core::Content::Text { text, .. } = p {
                                    Some(text.clone())
                                } else {
                                    None
                                }
                            }).collect::<Vec<_>>().join("\n")
                        }
                    };
                    messages.push(serde_json::json!({
                        "role": "user",
                        "content": content_str
                    }));
                }
                pi_core::Message::Assistant { content, .. } => {
                    let text = content.iter().filter_map(|c| {
                        if let pi_core::Content::Text { text, .. } = c {
                            Some(text.clone())
                        } else {
                            None
                        }
                    }).collect::<Vec<_>>().join("");
                    messages.push(serde_json::json!({
                        "role": "assistant",
                        "content": text
                    }));
                }
                pi_core::Message::ToolResult { .. } => {
                    // TODO: Handle tool results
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
        let mut accumulated_text = String::new();

        while let Some(chunk) = stream.next().await {
            let chunk = chunk.map_err(|e| PiError::Http(e.to_string()))?;
            buffer.push_str(&String::from_utf8_lossy(&chunk));

            while let Some(pos) = buffer.find("\n\n") {
                let line = buffer[..pos].to_string();
                buffer = buffer[pos + 2..].to_string();

                if line.starts_with("data: ") {
                    let data = &line[6..];
                    if data == "[DONE]" {
                        let message = pi_core::AssistantMessage::default();
                        let _ = sender.send(StreamEvent::Done {
                            reason: pi_core::StopReason::Stop,
                            message,
                        }).await;
                        return Ok(());
                    }

                    if let Ok(parsed) = serde_json::from_str::<serde_json::Value>(data) {
                        if let Some(delta) = parsed["choices"][0]["delta"]["content"].as_str() {
                            accumulated_text.push_str(delta);
                            let _ = sender.send(StreamEvent::TextDelta {
                                content_index: 0,
                                delta: delta.to_string(),
                                partial: pi_core::AssistantMessage::default(),
                            }).await;
                        }
                    }
                }
            }
        }

        Ok(())
    }
}