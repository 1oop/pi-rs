use std::collections::HashSet;

use pi_core::{Message, Model, ThinkingLevel};

use crate::AgentTool;

#[derive(Debug)]
pub struct AgentState {
    pub system_prompt: String,
    pub model: Model,
    pub thinking_level: ThinkingLevel,
    pub tools: Vec<Box<dyn AgentTool>>,
    pub messages: Vec<Message>,
    pub is_streaming: bool,
    pub stream_message: Option<Message>,
    pub pending_tool_calls: HashSet<String>,
    pub error: Option<String>,
}

impl AgentState {
    pub fn new(model: Model) -> Self {
        AgentState {
            system_prompt: String::new(),
            model,
            thinking_level: ThinkingLevel::default(),
            tools: Vec::new(),
            messages: Vec::new(),
            is_streaming: false,
            stream_message: None,
            pending_tool_calls: HashSet::new(),
            error: None,
        }
    }

    pub fn with_system_prompt(mut self, prompt: impl Into<String>) -> Self {
        self.system_prompt = prompt.into();
        self
    }

    pub fn with_tools(mut self, tools: Vec<Box<dyn AgentTool>>) -> Self {
        self.tools = tools;
        self
    }

    pub fn add_message(&mut self, message: Message) {
        self.messages.push(message);
    }

    pub fn clear_messages(&mut self) {
        self.messages.clear();
        self.stream_message = None;
        self.pending_tool_calls.clear();
        self.error = None;
    }
}