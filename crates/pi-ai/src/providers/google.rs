use async_trait::async_trait;
use pi_core::{Api, Model, PiError, PiResult};
use tokio::sync::mpsc;

use crate::{AssistantMessageStream, Context, Provider, StreamEvent, StreamOptions};

pub struct GoogleProvider {
    client: reqwest::Client,
    api_key: String,
    base_url: String,
}

impl GoogleProvider {
    pub fn new(api_key: impl Into<String>) -> Self {
        GoogleProvider {
            client: reqwest::Client::new(),
            api_key: api_key.into(),
            base_url: "https://generativelanguage.googleapis.com/v1beta".to_string(),
        }
    }

    pub fn from_env() -> PiResult<Self> {
        let api_key = std::env::var("GEMINI_API_KEY")
            .or_else(|_| std::env::var("GOOGLE_API_KEY"))
            .map_err(|_| PiError::Config("GEMINI_API_KEY or GOOGLE_API_KEY not set".into()))?;
        Ok(Self::new(api_key))
    }
}

#[async_trait]
impl Provider for GoogleProvider {
    fn api(&self) -> Api {
        "google-gemini".into()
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
                tracing::error!("Google stream error: {}", e);
            }
        });

        Ok(AssistantMessageStream::new(receiver))
    }
}

impl GoogleProvider {
    async fn stream_impl(
        client: reqwest::Client,
        base_url: String,
        api_key: String,
        model: Model,
        context: Context,
        sender: mpsc::Sender<StreamEvent>,
    ) -> PiResult<()> {
        let url = format!("{}/models/{}:streamGenerateContent?key={}&alt=sse", base_url, model.id, api_key);

        let contents = Self::build_contents(&context);

        let body = serde_json::json!({
            "contents": contents,
            "generationConfig": {
                "maxOutputTokens": 8192
            }
        });

        let response = client
            .post(&url)
            .header("Content-Type", "application/json")
            .json(&body)
            .send()
            .await
            .map_err(|e| PiError::Http(e.to_string()))?;

        if !response.status().is_success() {
            let status = response.status();
            let body = response.text().await.unwrap_or_default();
            return Err(PiError::Http(format!("Google API error: {} - {}", status, body)));
        }

        Self::process_sse_stream(response, sender).await
    }

    fn build_contents(context: &Context) -> Vec<serde_json::Value> {
        let mut contents = Vec::new();

        for msg in &context.messages {
            match msg {
                pi_core::Message::User { content, .. } => {
                    let parts = match content {
                        pi_core::UserContent::String(s) => {
                            vec![serde_json::json!({ "text": s })]
                        }
                        pi_core::UserContent::Parts(parts) => {
                            parts
                                .iter()
                                .filter_map(|p| {
                                    match p {
                                        pi_core::Content::Text { text, .. } => {
                                            Some(serde_json::json!({ "text": text }))
                                        }
                                        pi_core::Content::Image { data, mime_type, .. } => {
                                            Some(serde_json::json!({
                                                "inlineData": {
                                                    "mimeType": mime_type,
                                                    "data": data
                                                }
                                            }))
                                        }
                                        _ => None
                                    }
                                })
                                .collect()
                        }
                    };
                    contents.push(serde_json::json!({
                        "role": "user",
                        "parts": parts
                    }));
                }
                pi_core::Message::Assistant { content, .. } => {
                    let parts: Vec<_> = content
                        .iter()
                        .filter_map(|c| {
                            if let pi_core::Content::Text { text, .. } = c {
                                Some(serde_json::json!({ "text": text }))
                            } else {
                                None
                            }
                        })
                        .collect();
                    if !parts.is_empty() {
                        contents.push(serde_json::json!({
                            "role": "model",
                            "parts": parts
                        }));
                    }
                }
                _ => {}
            }
        }

        contents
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
                        if let Some(candidates) = parsed["candidates"].as_array() {
                            for candidate in candidates {
                                if let Some(parts) = candidate["content"]["parts"].as_array() {
                                    for part in parts {
                                        if let Some(text) = part["text"].as_str() {
                                            let _ = sender.send(StreamEvent::TextDelta {
                                                content_index: 0,
                                                delta: text.to_string(),
                                                partial: pi_core::AssistantMessage::default(),
                                            }).await;
                                        }
                                    }
                                }
                                
                                if candidate["finishReason"].as_str() == Some("STOP") {
                                    let message = pi_core::AssistantMessage::default();
                                    let _ = sender.send(StreamEvent::Done {
                                        reason: pi_core::StopReason::Stop,
                                        message,
                                    }).await;
                                    return Ok(());
                                }
                            }
                        }
                    }
                }
            }
        }

        let message = pi_core::AssistantMessage::default();
        let _ = sender.send(StreamEvent::Done {
            reason: pi_core::StopReason::Stop,
            message,
        }).await;

        Ok(())
    }
}