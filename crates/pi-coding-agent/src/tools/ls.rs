use async_trait::async_trait;
use pi_agent::{AgentTool, ToolResult};
use pi_core::PiResult;
use tokio_util::sync::CancellationToken;

#[derive(Clone)]
pub struct LsTool;

impl LsTool {
    pub fn new() -> Self {
        LsTool
    }
}

#[async_trait]
impl AgentTool for LsTool {
    fn name(&self) -> &str {
        "ls"
    }

    fn description(&self) -> &str {
        "List directory contents"
    }

    fn parameters(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "path": {
                    "type": "string",
                    "description": "Directory to list"
                }
            },
            "required": ["path"]
        })
    }

    fn label(&self) -> &str {
        "List Directory"
    }

    async fn execute(
        &self,
        _tool_call_id: &str,
        params: serde_json::Value,
        _signal: Option<CancellationToken>,
        _on_update: Option<Box<dyn Fn(ToolResult) + Send>>,
    ) -> PiResult<ToolResult> {
        let path = params["path"].as_str().unwrap_or(".");

        let mut entries = Vec::new();

        match std::fs::read_dir(path) {
            Ok(dir) => {
                for entry in dir.flatten() {
                    let name = entry.file_name().to_string_lossy().to_string();
                    let file_type = entry.file_type();
                    let type_str = match file_type {
                        Ok(ft) if ft.is_dir() => "d",
                        Ok(ft) if ft.is_symlink() => "l",
                        _ => "-",
                    };
                    entries.push(format!("{} {}", type_str, name));
                }
                entries.sort();
                Ok(ToolResult::text(entries.join("\n")))
            }
            Err(e) => Ok(ToolResult::error(format!("Failed to list directory: {}", e))),
        }
    }
    
    fn clone_boxed(&self) -> Box<dyn AgentTool> {
        Box::new(self.clone())
    }
}