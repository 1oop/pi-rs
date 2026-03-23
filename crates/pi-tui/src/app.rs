use pi_agent::AgentEvent;
use pi_core::{Content, Message};

pub struct App {
    pub messages: Vec<Message>,
    pub input: String,
    pub is_running: bool,
    pub current_response: String,
    pub is_streaming: bool,
    pub status: String,
}

impl App {
    pub fn new() -> Self {
        App {
            messages: Vec::new(),
            input: String::new(),
            is_running: true,
            current_response: String::new(),
            is_streaming: false,
            status: String::new(),
        }
    }

    pub fn handle_event(&mut self, event: &AgentEvent) {
        match event {
            AgentEvent::AgentStart => {
                self.is_streaming = true;
                self.status = "Thinking...".to_string();
            }
            AgentEvent::ContentDelta { delta } => {
                self.current_response.push_str(delta);
                self.status.clear();
            }
            AgentEvent::ToolExecutionStart { tool_name, .. } => {
                self.status = format!("Running: {}", tool_name);
            }
            AgentEvent::ToolExecutionEnd { tool_name, .. } => {
                self.status = format!("Done: {}", tool_name);
            }
            AgentEvent::MessageEnd { message } => {
                self.messages.push(message.clone());
                self.current_response.clear();
            }
            AgentEvent::AgentEnd { .. } => {
                self.is_streaming = false;
                self.status.clear();
            }
            _ => {}
        }
    }

    pub fn submit_input(&mut self) -> String {
        let input = self.input.clone();
        if !input.is_empty() {
            self.messages.push(Message::user(input.clone()));
            self.input.clear();
        }
        input
    }

    pub fn get_display_messages(&self) -> String {
        let mut result = String::new();
        
        for msg in &self.messages {
            match msg {
                Message::User { content, .. } => {
                    let text = match content {
                        pi_core::UserContent::String(s) => s.clone(),
                        pi_core::UserContent::Parts(parts) => parts
                            .iter()
                            .filter_map(|p| {
                                if let Content::Text { text, .. } = p {
                                    Some(text.clone())
                                } else {
                                    None
                                }
                            })
                            .collect::<Vec<_>>()
                            .join("\n"),
                    };
                    result.push_str(&format!("You: {}\n\n", text));
                }
                Message::Assistant { content, .. } => {
                    let text = content
                        .iter()
                        .filter_map(|c| {
                            if let Content::Text { text, .. } = c {
                                Some(text.clone())
                            } else {
                                None
                            }
                        })
                        .collect::<Vec<_>>()
                        .join("");
                    result.push_str(&format!("Assistant: {}\n\n", text));
                }
                Message::ToolResult { tool_name, .. } => {
                    result.push_str(&format!("[Tool: {}]\n\n", tool_name));
                }
            }
        }
        
        if !self.current_response.is_empty() {
            result.push_str(&format!("Assistant: {}...", self.current_response));
        }
        
        result
    }
}

impl Default for App {
    fn default() -> Self {
        Self::new()
    }
}