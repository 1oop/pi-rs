use async_trait::async_trait;
use pi_agent::{AgentTool, ToolResult};
use pi_core::PiResult;
use tokio_util::sync::CancellationToken;

#[derive(Clone)]
pub struct WriteTool;

impl WriteTool {
    pub fn new() -> Self {
        WriteTool
    }
}

#[async_trait]
impl AgentTool for WriteTool {
    fn name(&self) -> &str {
        "write"
    }

    fn description(&self) -> &str {
        "Write content to a file"
    }

    fn parameters(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "filePath": {
                    "type": "string",
                    "description": "The absolute path to the file to write"
                },
                "content": {
                    "type": "string",
                    "description": "The content to write to the file"
                }
            },
            "required": ["filePath", "content"]
        })
    }

    fn label(&self) -> &str {
        "Write File"
    }

    async fn execute(
        &self,
        _tool_call_id: &str,
        params: serde_json::Value,
        _signal: Option<CancellationToken>,
        _on_update: Option<Box<dyn Fn(ToolResult) + Send>>,
    ) -> PiResult<ToolResult> {
        let file_path = params["filePath"].as_str().unwrap_or("");
        let content = params["content"].as_str().unwrap_or("");

        if let Some(parent) = std::path::Path::new(file_path).parent() {
            if let Err(e) = tokio::fs::create_dir_all(parent).await {
                return Ok(ToolResult::error(format!("Failed to create directory: {}", e)));
            }
        }

        match tokio::fs::write(file_path, content).await {
            Ok(_) => Ok(ToolResult::text(format!("Successfully wrote to {}", file_path))),
            Err(e) => Ok(ToolResult::error(format!("Failed to write file: {}", e))),
        }
    }
    
    fn clone_boxed(&self) -> Box<dyn AgentTool> {
        Box::new(self.clone())
    }
}