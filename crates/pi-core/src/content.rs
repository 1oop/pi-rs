use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Content {
    Text {
        text: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        text_signature: Option<String>,
    },
    Thinking {
        thinking: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        thinking_signature: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        redacted: Option<bool>,
    },
    Image {
        data: String,
        #[serde(rename = "mimeType")]
        mime_type: String,
    },
    ToolCall {
        id: String,
        name: String,
        arguments: serde_json::Value,
        #[serde(skip_serializing_if = "Option::is_none")]
        thought_signature: Option<String>,
    },
}

impl Content {
    pub fn text<S: Into<String>>(s: S) -> Self {
        Content::Text {
            text: s.into(),
            text_signature: None,
        }
    }

    pub fn thinking<S: Into<String>>(s: S) -> Self {
        Content::Thinking {
            thinking: s.into(),
            thinking_signature: None,
            redacted: None,
        }
    }

    pub fn tool_call(id: impl Into<String>, name: impl Into<String>, args: serde_json::Value) -> Self {
        Content::ToolCall {
            id: id.into(),
            name: name.into(),
            arguments: args,
            thought_signature: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_content_text() {
        let content = Content::text("Hello, world!");
        match content {
            Content::Text { text, .. } => assert_eq!(text, "Hello, world!"),
            _ => panic!("Expected Text variant"),
        }
    }

    #[test]
    fn test_content_thinking() {
        let content = Content::thinking("Thinking...");
        match content {
            Content::Thinking { thinking, .. } => assert_eq!(thinking, "Thinking..."),
            _ => panic!("Expected Thinking variant"),
        }
    }

    #[test]
    fn test_content_tool_call() {
        let content = Content::tool_call("id123", "read", serde_json::json!({"path": "/test"}));
        match content {
            Content::ToolCall { id, name, arguments, .. } => {
                assert_eq!(id, "id123");
                assert_eq!(name, "read");
                assert_eq!(arguments["path"], "/test");
            }
            _ => panic!("Expected ToolCall variant"),
        }
    }

    #[test]
    fn test_content_serialize() {
        let content = Content::text("test");
        let json = serde_json::to_string(&content).unwrap();
        assert!(json.contains("\"type\":\"text\""));
        assert!(json.contains("\"text\":\"test\""));
    }

    #[test]
    fn test_content_deserialize() {
        let json = r#"{"type":"text","text":"hello"}"#;
        let content: Content = serde_json::from_str(json).unwrap();
        match content {
            Content::Text { text, .. } => assert_eq!(text, "hello"),
            _ => panic!("Expected Text variant"),
        }
    }
}