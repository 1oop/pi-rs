use async_trait::async_trait;
use pi_agent::{AgentTool, ToolResult};
use pi_core::{Content, PiResult};
use tokio_util::sync::CancellationToken;

#[derive(Clone)]
pub struct BashTool;

impl BashTool {
    pub fn new() -> Self {
        BashTool
    }
}

#[async_trait]
impl AgentTool for BashTool {
    fn name(&self) -> &str {
        "bash"
    }

    fn description(&self) -> &str {
        "Execute a shell command"
    }

    fn parameters(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "command": {
                    "type": "string",
                    "description": "The shell command to execute"
                },
                "timeout": {
                    "type": "number",
                    "description": "Timeout in milliseconds (default 120000)"
                },
                "workdir": {
                    "type": "string",
                    "description": "Working directory for the command"
                }
            },
            "required": ["command"]
        })
    }

    fn label(&self) -> &str {
        "Execute Command"
    }

    async fn execute(
        &self,
        _tool_call_id: &str,
        params: serde_json::Value,
        signal: Option<CancellationToken>,
        _on_update: Option<Box<dyn Fn(ToolResult) + Send>>,
    ) -> PiResult<ToolResult> {
        let command = params["command"].as_str().unwrap_or("");
        let timeout_ms = params["timeout"].as_u64().unwrap_or(120000);
        let workdir = params["workdir"].as_str();

        let mut cmd = tokio::process::Command::new("sh");
        cmd.arg("-c").arg(command);

        if let Some(dir) = workdir {
            cmd.current_dir(dir);
        }

        let output = tokio::select! {
            output = cmd.output() => {
                match output {
                    Ok(o) => o,
                    Err(e) => return Ok(ToolResult::error(format!("Failed to execute command: {}", e))),
                }
            }
            _ = tokio::time::sleep(std::time::Duration::from_millis(timeout_ms)) => {
                return Ok(ToolResult::error("Command timed out"));
            }
            _ = async {
                if let Some(s) = signal {
                    s.cancelled().await;
                } else {
                    std::future::pending::<()>().await;
                }
            } => {
                return Ok(ToolResult::error("Command was cancelled"));
            }
        };

        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);

        let result = ToolResult {
            content: vec![Content::text(format!("{}\n{}", stdout, stderr))],
            details: Some(serde_json::json!({
                "exitCode": output.status.code(),
                "stdout": stdout.to_string(),
                "stderr": stderr.to_string(),
            })),
        };

        Ok(result)
    }
    
    fn clone_boxed(&self) -> Box<dyn AgentTool> {
        Box::new(self.clone())
    }
}