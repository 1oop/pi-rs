use pi_core::{Content, Message, PiResult};

use crate::{AgentEvent, AgentTool, ToolResult};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolExecutionMode {
    Sequential,
    Parallel,
}

impl Default for ToolExecutionMode {
    fn default() -> Self {
        Self::Parallel
    }
}

pub struct ToolExecutor {
    mode: ToolExecutionMode,
}

impl ToolExecutor {
    pub fn new(mode: ToolExecutionMode) -> Self {
        ToolExecutor { mode }
    }

    pub async fn execute(
        &self,
        tool_calls: Vec<(String, String, serde_json::Value)>,
        tools: &[Box<dyn AgentTool>],
        emit: impl Fn(AgentEvent) + Send + Sync + Clone + 'static,
        signal: Option<tokio_util::sync::CancellationToken>,
    ) -> PiResult<Vec<Message>> {
        match self.mode {
            ToolExecutionMode::Sequential => {
                self.execute_sequential(tool_calls, tools, emit, signal).await
            }
            ToolExecutionMode::Parallel => {
                self.execute_parallel(tool_calls, tools, emit, signal).await
            }
        }
    }

    async fn execute_sequential(
        &self,
        tool_calls: Vec<(String, String, serde_json::Value)>,
        tools: &[Box<dyn AgentTool>],
        emit: impl Fn(AgentEvent) + Send + Sync + Clone + 'static,
        signal: Option<tokio_util::sync::CancellationToken>,
    ) -> PiResult<Vec<Message>> {
        let mut results = Vec::new();

        for (id, name, args) in tool_calls {
            let result = self.execute_single(&id, &name, args.clone(), tools, emit.clone(), signal.clone()).await?;
            results.push(self.create_tool_result_message(id, name, result));
        }

        Ok(results)
    }

    async fn execute_parallel(
        &self,
        tool_calls: Vec<(String, String, serde_json::Value)>,
        tools: &[Box<dyn AgentTool>],
        emit: impl Fn(AgentEvent) + Send + Sync + Clone + 'static,
        signal: Option<tokio_util::sync::CancellationToken>,
    ) -> PiResult<Vec<Message>> {
        let futures: Vec<_> = tool_calls
            .into_iter()
            .map(|(id, name, args)| {
                let emit = emit.clone();
                let tools_ref: Vec<Box<dyn AgentTool>> = tools.iter().map(|t| t.clone_tool()).collect();
                let signal = signal.clone();
                async move {
                    let result = Self::execute_single_static(&id, &name, args.clone(), &tools_ref, emit, signal).await?;
                    Ok::<_, pi_core::PiError>(Self::create_tool_result_message_static(id, name, result))
                }
            })
            .collect();

        let results = futures::future::try_join_all(futures).await?;
        Ok(results)
    }

    async fn execute_single(
        &self,
        id: &str,
        name: &str,
        args: serde_json::Value,
        tools: &[Box<dyn AgentTool>],
        emit: impl Fn(AgentEvent) + Send + Sync + Clone + 'static,
        signal: Option<tokio_util::sync::CancellationToken>,
    ) -> PiResult<ToolResult> {
        Self::execute_single_static(id, name, args, tools, emit, signal).await
    }

    async fn execute_single_static(
        id: &str,
        name: &str,
        args: serde_json::Value,
        tools: &[Box<dyn AgentTool>],
        emit: impl Fn(AgentEvent) + Send + Sync + Clone + 'static,
        signal: Option<tokio_util::sync::CancellationToken>,
    ) -> PiResult<ToolResult> {
        emit(AgentEvent::ToolExecutionStart {
            tool_call_id: id.to_string(),
            tool_name: name.to_string(),
            args: args.clone(),
        });

        let tool = tools.iter().find(|t| t.name() == name);

        let result = match tool {
            Some(tool) => {
                tool.execute(id, args, signal, None).await
            }
            None => {
                Ok(ToolResult::error(format!("Tool not found: {}", name)))
            }
        };

        let result = result.unwrap_or_else(|e| ToolResult::error(e.to_string()));
        let is_error = result.content.iter().any(|c| matches!(c, Content::Text { text, .. } if text.starts_with("Error")));

        emit(AgentEvent::ToolExecutionEnd {
            tool_call_id: id.to_string(),
            tool_name: name.to_string(),
            result: result.clone(),
            is_error,
        });

        Ok(result)
    }

    fn create_tool_result_message(&self, id: String, name: String, result: ToolResult) -> Message {
        Self::create_tool_result_message_static(id, name, result)
    }

    fn create_tool_result_message_static(id: String, name: String, result: ToolResult) -> Message {
        Message::tool_result(id, name, result.content, false)
    }
}

trait CloneTool {
    fn clone_tool(&self) -> Box<dyn AgentTool>;
}

impl CloneTool for Box<dyn AgentTool> {
    fn clone_tool(&self) -> Box<dyn AgentTool> {
        (**self).clone_boxed()
    }
}