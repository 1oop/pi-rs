use async_trait::async_trait;
use pi_agent::{AgentTool, ToolResult};
use pi_core::PiResult;
use tokio_util::sync::CancellationToken;

#[derive(Clone)]
pub struct FindTool;

impl FindTool {
    pub fn new() -> Self {
        FindTool
    }
}

#[async_trait]
impl AgentTool for FindTool {
    fn name(&self) -> &str {
        "find"
    }

    fn description(&self) -> &str {
        "Find files matching a pattern"
    }

    fn parameters(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "pattern": {
                    "type": "string",
                    "description": "Glob pattern to match files"
                },
                "path": {
                    "type": "string",
                    "description": "Directory to search in"
                }
            },
            "required": ["pattern"]
        })
    }

    fn label(&self) -> &str {
        "Find Files"
    }

    async fn execute(
        &self,
        _tool_call_id: &str,
        params: serde_json::Value,
        _signal: Option<CancellationToken>,
        _on_update: Option<Box<dyn Fn(ToolResult) + Send>>,
    ) -> PiResult<ToolResult> {
        let pattern = params["pattern"].as_str().unwrap_or("*");
        let path = params["path"].as_str().unwrap_or(".");

        let glob_pattern = match glob::Pattern::new(pattern) {
            Ok(p) => p,
            Err(e) => return Ok(ToolResult::error(format!("Invalid glob pattern: {}", e))),
        };

        let mut results = Vec::new();

        let walker = ignore::WalkBuilder::new(path)
            .hidden(false)
            .git_ignore(true)
            .build();

        for entry in walker.flatten() {
            let path = entry.path();
            if glob_pattern.matches(path.to_string_lossy().as_ref()) {
                results.push(path.display().to_string());
            }
        }

        Ok(ToolResult::text(results.join("\n")))
    }
    
    fn clone_boxed(&self) -> Box<dyn AgentTool> {
        Box::new(self.clone())
    }
}