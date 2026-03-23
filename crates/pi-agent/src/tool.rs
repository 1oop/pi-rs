use async_trait::async_trait;
use pi_core::{Content, PiResult, Tool};

#[derive(Debug, Clone)]
pub struct ToolResult {
    pub content: Vec<Content>,
    pub details: Option<serde_json::Value>,
}

impl ToolResult {
    pub fn text(text: impl Into<String>) -> Self {
        ToolResult {
            content: vec![Content::text(text)],
            details: None,
        }
    }

    pub fn error(message: impl Into<String>) -> Self {
        ToolResult {
            content: vec![Content::text(message)],
            details: None,
        }
    }
}

#[async_trait]
pub trait AgentTool: Send + Sync {
    fn name(&self) -> &str;
    fn description(&self) -> &str;
    fn parameters(&self) -> serde_json::Value;
    fn label(&self) -> &str;

    async fn execute(
        &self,
        tool_call_id: &str,
        params: serde_json::Value,
        signal: Option<tokio_util::sync::CancellationToken>,
        on_update: Option<Box<dyn Fn(ToolResult) + Send>>,
    ) -> PiResult<ToolResult>;
    
    fn clone_boxed(&self) -> Box<dyn AgentTool>;
}

impl std::fmt::Debug for dyn AgentTool {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AgentTool")
            .field("name", &self.name())
            .field("description", &self.description())
            .finish()
    }
}

pub fn tool_to_core(tool: &dyn AgentTool) -> Tool {
    Tool::new(tool.name(), tool.description()).with_parameters(tool.parameters())
}