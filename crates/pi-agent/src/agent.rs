use std::sync::Arc;

use pi_ai::{Context, Provider, StreamEvent, StreamOptions};
use pi_core::{Content, Message, Model, PiError, PiResult, StopReason, Tool, Usage};
use tokio_util::sync::CancellationToken;

use crate::{AgentEvent, AgentState, AgentTool, ToolExecutionMode, ToolExecutor};

pub type EventHandler = Arc<dyn Fn(&AgentEvent) + Send + Sync>;

pub struct Agent {
    state: AgentState,
    provider: Arc<dyn Provider>,
    listeners: Vec<EventHandler>,
    abort_handle: Option<CancellationToken>,
    steering_queue: Vec<Message>,
    follow_up_queue: Vec<Message>,
    tool_executor: ToolExecutor,
}

impl Agent {
    pub fn new(model: Model, provider: Arc<dyn Provider>) -> Self {
        Agent {
            state: AgentState::new(model),
            provider,
            listeners: Vec::new(),
            abort_handle: None,
            steering_queue: Vec::new(),
            follow_up_queue: Vec::new(),
            tool_executor: ToolExecutor::new(ToolExecutionMode::default()),
        }
    }

    pub fn with_system_prompt(mut self, prompt: impl Into<String>) -> Self {
        self.state.system_prompt = prompt.into();
        self
    }

    pub fn with_tools(mut self, tools: Vec<Box<dyn AgentTool>>) -> Self {
        self.state.tools = tools;
        self
    }

    pub fn with_tool_execution_mode(mut self, mode: ToolExecutionMode) -> Self {
        self.tool_executor = ToolExecutor::new(mode);
        self
    }

    pub fn state(&self) -> &AgentState {
        &self.state
    }

    pub fn subscribe(&mut self, listener: EventHandler) -> impl Fn() {
        let idx = self.listeners.len();
        self.listeners.push(listener);
        move || {}
    }

    pub fn set_system_prompt(&mut self, prompt: impl Into<String>) {
        self.state.system_prompt = prompt.into();
    }

    pub fn set_model(&mut self, model: Model) {
        self.state.model = model;
    }

    pub fn set_tools(&mut self, tools: Vec<Box<dyn AgentTool>>) {
        self.state.tools = tools;
    }

    pub fn add_message(&mut self, message: Message) {
        self.state.messages.push(message);
    }

    pub fn clear_messages(&mut self) {
        self.state.clear_messages();
    }

    pub fn steer(&mut self, message: Message) {
        self.steering_queue.push(message);
    }

    pub fn follow_up(&mut self, message: Message) {
        self.follow_up_queue.push(message);
    }

    pub fn abort(&mut self) {
        if let Some(handle) = &self.abort_handle {
            handle.cancel();
        }
    }

    pub async fn prompt(&mut self, input: &str) -> PiResult<()> {
        if self.state.is_streaming {
            return Err(PiError::Tool("Agent is already streaming".into()));
        }

        let message = Message::user(input);
        self.state.messages.push(message.clone());
        self.state.is_streaming = true;
        self.abort_handle = Some(CancellationToken::new());

        self.emit(AgentEvent::AgentStart);
        self.emit(AgentEvent::TurnStart);
        self.emit(AgentEvent::MessageStart { message: message.clone() });
        self.emit(AgentEvent::MessageEnd { message });

        let result = self.run_loop().await;

        self.state.is_streaming = false;
        self.abort_handle = None;
        self.emit(AgentEvent::AgentEnd {
            messages: self.state.messages.clone(),
        });

        result
    }

    async fn run_loop(&mut self) -> PiResult<()> {
        loop {
            let context = self.build_context();
            
            let options = StreamOptions::default();
            let mut stream = self.provider.stream(&self.state.model, &context, options).await?;
            
            let mut assistant_content: Vec<Content> = Vec::new();
            let mut tool_calls: Vec<(String, String, serde_json::Value)> = Vec::new();
            let mut stop_reason = StopReason::Stop;
            
            while let Some(event) = stream.next().await {
                if let Some(handle) = &self.abort_handle {
                    if handle.is_cancelled() {
                        stop_reason = StopReason::Aborted;
                        break;
                    }
                }
                
                match event {
                    StreamEvent::TextDelta { ref delta, .. } => {
                        self.emit(AgentEvent::ContentDelta { delta: delta.clone() });
                        self.emit(AgentEvent::MessageUpdate {
                            message: Message::user(delta.clone()),
                            stream_event: event.clone(),
                        });
                        
                        if let Some(last) = assistant_content.last_mut() {
                            if let Content::Text { text, .. } = last {
                                text.push_str(delta);
                                continue;
                            }
                        }
                        assistant_content.push(Content::text(delta.clone()));
                    }
                    StreamEvent::ThinkingDelta { ref delta, .. } => {
                        if let Some(last) = assistant_content.last_mut() {
                            if let Content::Thinking { thinking, .. } = last {
                                thinking.push_str(delta);
                                continue;
                            }
                        }
                        assistant_content.push(Content::thinking(delta.clone()));
                    }
                    StreamEvent::ToolCallEnd { tool_call, .. } => {
                        if let Content::ToolCall { id, name, arguments, .. } = tool_call {
                            tool_calls.push((id, name, arguments));
                        }
                    }
                    StreamEvent::Done { reason, .. } => {
                        stop_reason = reason;
                        break;
                    }
                    StreamEvent::Error { reason, .. } => {
                        stop_reason = reason;
                        tracing::error!("LLM stream error");
                        break;
                    }
                    _ => {}
                }
            }
            
            let assistant_message = Message::assistant(
                assistant_content,
                self.state.model.api.clone(),
                self.state.model.provider.clone(),
                self.state.model.id.clone(),
                Usage::default(),
                stop_reason,
            );
            
            self.state.messages.push(assistant_message.clone());
            self.emit(AgentEvent::MessageEnd { message: assistant_message });
            
            if tool_calls.is_empty() {
                break;
            }
            
            let listeners = self.listeners.clone();
            let emit = move |event: AgentEvent| {
                for listener in &listeners {
                    listener(&event);
                }
            };
            
            let tool_results = self.tool_executor
                .execute(tool_calls, &self.state.tools, emit, self.abort_handle.clone())
                .await?;
            
            for result in tool_results {
                self.state.messages.push(result);
            }
        }
        
        Ok(())
    }
    
    fn build_context(&self) -> Context {
        let tools: Vec<Tool> = self.state.tools.iter()
            .map(|t| Tool::new(t.name(), t.description()).with_parameters(t.parameters().clone()))
            .collect();
        
        Context::new()
            .with_system_prompt(self.state.system_prompt.clone())
            .with_messages(self.state.messages.clone())
            .with_tools(tools)
    }

    fn emit(&self, event: AgentEvent) {
        for listener in &self.listeners {
            listener(&event);
        }
    }
}