use async_trait::async_trait;
use pi_agent::{AgentTool, ToolResult};
use pi_core::PiResult;
use tokio_util::sync::CancellationToken;

#[derive(Clone)]
pub struct EditTool;

impl EditTool {
    pub fn new() -> Self {
        EditTool
    }
}

#[async_trait]
impl AgentTool for EditTool {
    fn name(&self) -> &str {
        "edit"
    }

    fn description(&self) -> &str {
        "Edit a file by replacing specific text"
    }

    fn parameters(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "filePath": {
                    "type": "string",
                    "description": "The absolute path to the file to edit"
                },
                "oldString": {
                    "type": "string",
                    "description": "The text to replace"
                },
                "newString": {
                    "type": "string",
                    "description": "The replacement text"
                }
            },
            "required": ["filePath", "oldString", "newString"]
        })
    }

    fn label(&self) -> &str {
        "Edit File"
    }

    async fn execute(
        &self,
        _tool_call_id: &str,
        params: serde_json::Value,
        _signal: Option<CancellationToken>,
        _on_update: Option<Box<dyn Fn(ToolResult) + Send>>,
    ) -> PiResult<ToolResult> {
        let file_path = params["filePath"].as_str().unwrap_or("");
        let old_string = params["oldString"].as_str().unwrap_or("");
        let new_string = params["newString"].as_str().unwrap_or("");

        match tokio::fs::read_to_string(file_path).await {
            Ok(content) => {
                if !content.contains(old_string) {
                    return Ok(ToolResult::error("oldString not found in file"));
                }

                let new_content = content.replace(old_string, new_string);
                match tokio::fs::write(file_path, new_content).await {
                    Ok(_) => Ok(ToolResult::text(format!("Successfully edited {}", file_path))),
                    Err(e) => Ok(ToolResult::error(format!("Failed to write file: {}", e))),
                }
            }
            Err(e) => Ok(ToolResult::error(format!("Failed to read file: {}", e))),
        }
    }
    
    fn clone_boxed(&self) -> Box<dyn AgentTool> {
        Box::new(self.clone())
    }
}