use async_trait::async_trait;
use pi_agent::{AgentTool, ToolResult};
use pi_core::PiResult;
use tokio_util::sync::CancellationToken;

#[derive(Clone)]
pub struct GrepTool;

impl GrepTool {
    pub fn new() -> Self {
        GrepTool
    }
}

#[async_trait]
impl AgentTool for GrepTool {
    fn name(&self) -> &str {
        "grep"
    }

    fn description(&self) -> &str {
        "Search for patterns in files"
    }

    fn parameters(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "pattern": {
                    "type": "string",
                    "description": "The regex pattern to search for"
                },
                "path": {
                    "type": "string",
                    "description": "Directory or file to search in"
                },
                "include": {
                    "type": "string",
                    "description": "File pattern to include (e.g., '*.rs')"
                }
            },
            "required": ["pattern"]
        })
    }

    fn label(&self) -> &str {
        "Search Files"
    }

    async fn execute(
        &self,
        _tool_call_id: &str,
        params: serde_json::Value,
        _signal: Option<CancellationToken>,
        _on_update: Option<Box<dyn Fn(ToolResult) + Send>>,
    ) -> PiResult<ToolResult> {
        let pattern = params["pattern"].as_str().unwrap_or("");
        let path = params["path"].as_str().unwrap_or(".");
        let include = params["include"].as_str();

        let mut builder = ignore::WalkBuilder::new(path);
        builder.hidden(false).git_ignore(true);

        let regex = match regex::Regex::new(pattern) {
            Ok(r) => r,
            Err(e) => return Ok(ToolResult::error(format!("Invalid regex: {}", e))),
        };

        let mut results = Vec::new();

        for entry in builder.build().flatten() {
            let path = entry.path();
            if let Some(inc) = include {
                if !glob::Pattern::new(inc)
                    .map(|p| p.matches(path.to_string_lossy().as_ref()))
                    .unwrap_or(false)
                {
                    continue;
                }
            }

            if path.is_file() {
                if let Ok(content) = std::fs::read_to_string(path) {
                    for (line_num, line) in content.lines().enumerate() {
                        if regex.is_match(line) {
                            results.push(format!("{}:{}: {}", path.display(), line_num + 1, line));
                        }
                    }
                }
            }
        }

        Ok(ToolResult::text(results.join("\n")))
    }
    
    fn clone_boxed(&self) -> Box<dyn AgentTool> {
        Box::new(self.clone())
    }
}