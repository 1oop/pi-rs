use crate::{Api, Content, Provider, StopReason, Usage};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "role", rename_all = "camelCase")]
pub enum Message {
    User {
        content: UserContent,
        timestamp: i64,
    },
    Assistant {
        content: Vec<Content>,
        api: Api,
        provider: Provider,
        model: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        response_id: Option<String>,
        usage: Usage,
        stop_reason: StopReason,
        #[serde(skip_serializing_if = "Option::is_none")]
        error_message: Option<String>,
        timestamp: i64,
    },
    ToolResult {
        #[serde(rename = "toolCallId")]
        tool_call_id: String,
        #[serde(rename = "toolName")]
        tool_name: String,
        content: Vec<Content>,
        #[serde(skip_serializing_if = "Option::is_none")]
        details: Option<serde_json::Value>,
        #[serde(rename = "isError")]
        is_error: bool,
        timestamp: i64,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum UserContent {
    String(String),
    Parts(Vec<Content>),
}

impl Message {
    pub fn user(content: impl Into<UserContent>) -> Self {
        Message::User {
            content: content.into(),
            timestamp: chrono::Utc::now().timestamp_millis(),
        }
    }

    pub fn assistant(
        content: Vec<Content>,
        api: Api,
        provider: Provider,
        model: String,
        usage: Usage,
        stop_reason: StopReason,
    ) -> Self {
        Message::Assistant {
            content,
            api,
            provider,
            model,
            response_id: None,
            usage,
            stop_reason,
            error_message: None,
            timestamp: chrono::Utc::now().timestamp_millis(),
        }
    }

    pub fn tool_result(
        tool_call_id: impl Into<String>,
        tool_name: impl Into<String>,
        content: Vec<Content>,
        is_error: bool,
    ) -> Self {
        Message::ToolResult {
            tool_call_id: tool_call_id.into(),
            tool_name: tool_name.into(),
            content,
            details: None,
            is_error,
            timestamp: chrono::Utc::now().timestamp_millis(),
        }
    }

    pub fn role(&self) -> &'static str {
        match self {
            Message::User { .. } => "user",
            Message::Assistant { .. } => "assistant",
            Message::ToolResult { .. } => "toolResult",
        }
    }

    pub fn timestamp(&self) -> i64 {
        match self {
            Message::User { timestamp, .. } => *timestamp,
            Message::Assistant { timestamp, .. } => *timestamp,
            Message::ToolResult { timestamp, .. } => *timestamp,
        }
    }
}

impl From<String> for UserContent {
    fn from(s: String) -> Self {
        UserContent::String(s)
    }
}

impl From<&str> for UserContent {
    fn from(s: &str) -> Self {
        UserContent::String(s.to_string())
    }
}

impl From<Vec<Content>> for UserContent {
    fn from(parts: Vec<Content>) -> Self {
        UserContent::Parts(parts)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_message_user() {
        let msg = Message::user("Hello");
        match msg {
            Message::User { content, .. } => {
                match content {
                    UserContent::String(s) => assert_eq!(s, "Hello"),
                    _ => panic!("Expected String variant"),
                }
            }
            _ => panic!("Expected User variant"),
        }
    }

    #[test]
    fn test_message_role() {
        let user = Message::user("test");
        assert_eq!(user.role(), "user");
        
        let assistant = Message::assistant(
            vec![Content::text("response")],
            "openai-completions".into(),
            "openai".into(),
            "gpt-4".into(),
            Usage::default(),
            StopReason::Stop,
        );
        assert_eq!(assistant.role(), "assistant");
        
        let tool_result = Message::tool_result("id1", "read", vec![Content::text("file content")], false);
        assert_eq!(tool_result.role(), "toolResult");
    }

    #[test]
    fn test_message_serialize() {
        let msg = Message::user("test message");
        let json = serde_json::to_string(&msg).unwrap();
        assert!(json.contains("\"role\":\"user\""));
    }

    #[test]
    fn test_user_content_from_string() {
        let content: UserContent = "hello".into();
        match content {
            UserContent::String(s) => assert_eq!(s, "hello"),
            _ => panic!("Expected String variant"),
        }
    }

    #[test]
    fn test_user_content_from_parts() {
        let content: UserContent = vec![Content::text("part1"), Content::text("part2")].into();
        match content {
            UserContent::Parts(parts) => assert_eq!(parts.len(), 2),
            _ => panic!("Expected Parts variant"),
        }
    }
}