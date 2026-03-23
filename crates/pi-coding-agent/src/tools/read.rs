use async_trait::async_trait;
use pi_agent::{AgentTool, ToolResult};
use pi_core::PiResult;
use tokio_util::sync::CancellationToken;

#[derive(Clone)]
pub struct ReadTool;

impl ReadTool {
    pub fn new() -> Self {
        ReadTool
    }
}

#[async_trait]
impl AgentTool for ReadTool {
    fn name(&self) -> &str {
        "read"
    }

    fn description(&self) -> &str {
        "Read a file from the filesystem"
    }

    fn parameters(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "filePath": {
                    "type": "string",
                    "description": "The absolute path to the file to read"
                },
                "offset": {
                    "type": "number",
                    "description": "Line number to start reading from (1-indexed)"
                },
                "limit": {
                    "type": "number",
                    "description": "Maximum number of lines to read"
                }
            },
            "required": ["filePath"]
        })
    }

    fn label(&self) -> &str {
        "Read File"
    }

    async fn execute(
        &self,
        _tool_call_id: &str,
        params: serde_json::Value,
        _signal: Option<CancellationToken>,
        _on_update: Option<Box<dyn Fn(ToolResult) + Send>>,
    ) -> PiResult<ToolResult> {
        let file_path = params["filePath"].as_str().unwrap_or("");

        match tokio::fs::read_to_string(file_path).await {
            Ok(content) => Ok(ToolResult::text(content)),
            Err(e) => Ok(ToolResult::error(format!("Failed to read file: {}", e))),
        }
    }
    
    fn clone_boxed(&self) -> Box<dyn AgentTool> {
        Box::new(self.clone())
    }
}