# pi-rs Implementation Plan: Porting pi-mono to Rust

## Overview

This document outlines a phased approach to porting the TypeScript AI coding agent (pi-mono) to Rust (pi-rs). The plan focuses on achieving an MVP that can call an LLM and execute tools, then progressively adding features.

## Source Architecture Analysis

### pi-mono/packages Structure
```
pi-mono/packages/
├── ai/           # Multi-provider LLM abstraction (OpenAI, Anthropic, Google, Bedrock, Mistral)
├── agent/        # Agent runtime, tool execution, event system
├── tui/          # Terminal UI with differential rendering
├── coding-agent/ # CLI, session management, coding tools
├── mom/          # Orchestrator/manager service
├── pods/         # Pod/container management
└── web-ui/       # Web interface
```

### Key TypeScript Types to Port

From `ai/src/types.ts`:
- `Model<TApi>` - Provider, ID, capabilities, cost, context window
- `Message` - Union of UserMessage, AssistantMessage, ToolResultMessage
- `Content` - Text, Thinking, Image, ToolCall variants
- `Tool` - Name, description, JSON schema parameters
- `Context` - System prompt, messages, tools
- `AssistantMessageEvent` - Streaming event protocol

From `agent/src/types.ts`:
- `AgentState` - System prompt, model, messages, tools, streaming state
- `AgentTool` - Extends Tool with execute function
- `AgentEvent` - Lifecycle events for UI updates
- `AgentLoopConfig` - Configuration for agent execution

---

## Target Rust Architecture

```
pi-rs/crates/
├── pi-core/          # Shared types, error handling, utilities
├── pi-ai/            # LLM abstraction, streaming, providers
├── pi-agent/         # Agent state machine, tool execution
├── pi-tui/           # Terminal UI, key handling
└── pi-coding-agent/  # Main CLI, session persistence, coding tools
```

---

## Phase 1: Core Types & Error Handling

**Goal:** Establish foundational types and error handling patterns.

### Files to Create

```
pi-rs/
├── Cargo.toml                    # Workspace root
├── crates/
│   └── pi-core/
│       ├── Cargo.toml
│       └── src/
│           ├── lib.rs
│           ├── types.rs          # Core type definitions
│           ├── message.rs        # Message types
│           ├── content.rs        # Content variants
│           ├── tool.rs           # Tool definition
│           ├── model.rs          # Model definition
│           ├── error.rs          # Error types
│           └── usage.rs          # Token usage tracking
```

### Key Types

```rust
// crates/pi-core/src/types.rs
pub type Provider = String;
pub type Api = String;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ThinkingLevel {
    Minimal, Low, Medium, High, Xhigh,
}

// crates/pi-core/src/content.rs
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum Content {
    Text { text: String, text_signature: Option<String> },
    Thinking { thinking: String, thinking_signature: Option<String>, redacted: Option<bool> },
    Image { data: String, mime_type: String },
    ToolCall { id: String, name: String, arguments: serde_json::Value },
}

// crates/pi-core/src/message.rs
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "role")]
pub enum Message {
    User { content: UserContent, timestamp: i64 },
    Assistant { 
        content: Vec<Content>, 
        api: Api, 
        provider: Provider,
        model: String,
        usage: Usage,
        stop_reason: StopReason,
        error_message: Option<String>,
        timestamp: i64,
    },
    ToolResult {
        tool_call_id: String,
        tool_name: String,
        content: Vec<Content>,
        details: Option<serde_json::Value>,
        is_error: bool,
        timestamp: i64,
    },
}

// crates/pi-core/src/model.rs
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Model {
    pub id: String,
    pub name: String,
    pub api: Api,
    pub provider: Provider,
    pub base_url: String,
    pub reasoning: bool,
    pub input: Vec<InputType>,
    pub cost: Cost,
    pub context_window: u32,
    pub max_tokens: u32,
    pub headers: Option<HashMap<String, String>>,
}

// crates/pi-core/src/error.rs
#[derive(Debug, thiserror::Error)]
pub enum PiError {
    #[error("LLM error: {0}")]
    Llm(String),
    #[error("Tool error: {0}")]
    Tool(String),
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("HTTP error: {0}")]
    Http(String),
    #[error("Stream aborted")]
    Aborted,
}
```

### Dependencies
```toml
# crates/pi-core/Cargo.toml
[dependencies]
serde = { version = "1.0", features = ["derive"] }
serde_json = "1.0"
thiserror = "1.0"
tokio = { version = "1.0", features = ["sync"] }
```

### Success Criteria
- [ ] All core types compile and serialize/deserialize correctly
- [ ] Unit tests for Message serialization roundtrip
- [ ] Error types cover all failure modes

### Complexity: **Low** (2-3 days)

---

## Phase 2: LLM Abstraction & Streaming

**Goal:** Create provider abstraction with streaming support for at least one provider (OpenAI).

### Files to Create

```
crates/pi-ai/
├── Cargo.toml
└── src/
    ├── lib.rs
    ├── provider.rs        # Provider trait
    ├── stream.rs          # EventStream implementation
    ├── context.rs         # LLM context
    ├── providers/
    │   ├── mod.rs
    │   ├── openai.rs      # OpenAI provider
    │   ├── anthropic.rs   # Anthropic provider (stub)
    │   └── google.rs      # Google provider (stub)
    └── registry.rs        # Provider registry
```

### Key Types & Traits

```rust
// crates/pi-ai/src/provider.rs
#[async_trait]
pub trait Provider: Send + Sync {
    fn api(&self) -> &str;
    async fn stream(
        &self,
        model: &Model,
        context: &Context,
        options: StreamOptions,
    ) -> Result<AssistantMessageStream, PiError>;
}

// crates/pi-ai/src/stream.rs
pub struct AssistantMessageStream {
    receiver: mpsc::Receiver<StreamEvent>,
    result: Option<AssistantMessage>,
}

#[derive(Debug, Clone)]
pub enum StreamEvent {
    Start { partial: AssistantMessage },
    TextStart { content_index: usize, partial: AssistantMessage },
    TextDelta { content_index: usize, delta: String, partial: AssistantMessage },
    TextEnd { content_index: usize, content: String, partial: AssistantMessage },
    ThinkingStart { content_index: usize, partial: AssistantMessage },
    ThinkingDelta { content_index: usize, delta: String, partial: AssistantMessage },
    ThinkingEnd { content_index: usize, content: String, partial: AssistantMessage },
    ToolCallStart { content_index: usize, partial: AssistantMessage },
    ToolCallDelta { content_index: usize, delta: String, partial: AssistantMessage },
    ToolCallEnd { content_index: usize, tool_call: ToolCall, partial: AssistantMessage },
    Done { reason: StopReason, message: AssistantMessage },
    Error { reason: StopReason, error: AssistantMessage },
}

// crates/pi-ai/src/providers/openai.rs
pub struct OpenAiProvider {
    client: reqwest::Client,
    api_key: String,
}

impl OpenAiProvider {
    pub async fn stream(
        &self,
        model: &Model,
        context: &Context,
        options: StreamOptions,
    ) -> Result<AssistantMessageStream, PiError> {
        // SSE streaming implementation
    }
}
```

### Dependencies
```toml
# crates/pi-ai/Cargo.toml
[dependencies]
pi-core = { path = "../pi-core" }
async-trait = "0.1"
reqwest = { version = "0.11", features = ["json", "stream"] }
reqwest-eventsource = "0.5"
tokio = { version = "1.0", features = ["full"] }
tokio-stream = "0.1"
futures = "0.3"
serde = { version = "1.0", features = ["derive"] }
serde_json = "1.0"
tracing = "0.1"
```

### Success Criteria
- [ ] OpenAI provider streams responses correctly
- [ ] Stream events match TypeScript protocol
- [ ] Abort signal cancels streaming request
- [ ] Unit tests with mock HTTP server

### Dependencies
- Phase 1 (pi-core types)

### Complexity: **High** (5-7 days)

---

## Phase 3: Agent State Machine & Tool Execution

**Goal:** Implement the agent loop with tool execution.

### Files to Create

```
crates/pi-agent/
├── Cargo.toml
└── src/
    ├── lib.rs
    ├── agent.rs          # Agent struct
    ├── state.rs          # AgentState
    ├── loop.rs           # Agent loop implementation
    ├── tool.rs           # AgentTool trait
    ├── event.rs          # AgentEvent types
    └── executor.rs       # Tool execution (sequential/parallel)
```

### Key Types

```rust
// crates/pi-agent/src/state.rs
pub struct AgentState {
    pub system_prompt: String,
    pub model: Model,
    pub thinking_level: ThinkingLevel,
    pub tools: Vec<Box<dyn AgentTool>>,
    pub messages: Vec<Message>,
    pub is_streaming: bool,
    pub stream_message: Option<Message>,
    pub pending_tool_calls: HashSet<String>,
    pub error: Option<String>,
}

// crates/pi-agent/src/tool.rs
#[async_trait]
pub trait AgentTool: Send + Sync {
    fn name(&self) -> &str;
    fn description(&self) -> &str;
    fn parameters(&self) -> &serde_json::Value; // JSON Schema
    fn label(&self) -> &str;
    
    async fn execute(
        &self,
        tool_call_id: &str,
        params: serde_json::Value,
        signal: Option<CancellationToken>,
        on_update: Option<Box<dyn Fn(ToolResult) + Send>>,
    ) -> Result<ToolResult, PiError>;
}

// crates/pi-agent/src/event.rs
#[derive(Debug, Clone)]
pub enum AgentEvent {
    AgentStart,
    AgentEnd { messages: Vec<Message> },
    TurnStart,
    TurnEnd { message: Message, tool_results: Vec<Message> },
    MessageStart { message: Message },
    MessageUpdate { message: Message, stream_event: StreamEvent },
    MessageEnd { message: Message },
    ToolExecutionStart { tool_call_id: String, tool_name: String, args: serde_json::Value },
    ToolExecutionUpdate { tool_call_id: String, tool_name: String, args: serde_json::Value, partial_result: ToolResult },
    ToolExecutionEnd { tool_call_id: String, tool_name: String, result: ToolResult, is_error: bool },
}

// crates/pi-agent/src/agent.rs
pub struct Agent {
    state: AgentState,
    listeners: Vec<Box<dyn Fn(&AgentEvent) + Send>>,
    abort_handle: Option<CancellationToken>,
    steering_queue: Vec<Message>,
    follow_up_queue: Vec<Message>,
    stream_fn: StreamFn,
}

impl Agent {
    pub async fn prompt(&mut self, input: &str) -> Result<(), PiError>;
    pub async fn continue_(&mut self) -> Result<(), PiError>;
    pub fn abort(&mut self);
    pub fn subscribe(&mut self, listener: Box<dyn Fn(&AgentEvent) + Send>) -> Box<dyn Fn()>;
}
```

### Dependencies
```toml
# crates/pi-agent/Cargo.toml
[dependencies]
pi-core = { path = "../pi-core" }
pi-ai = { path = "../pi-ai" }
async-trait = "0.1"
tokio = { version = "1.0", features = ["full"] }
tokio-util = "0.7"
futures = "0.3"
serde = { version = "1.0", features = ["derive"] }
serde_json = "1.0"
tracing = "0.1"
```

### Success Criteria
- [ ] Agent loop processes messages and tool calls
- [ ] Sequential and parallel tool execution modes work
- [ ] Steering and follow-up message queues work
- [ ] Events are emitted correctly for UI updates
- [ ] Integration test: simple conversation with tool calls

### Dependencies
- Phase 1 (pi-core)
- Phase 2 (pi-ai)

### Complexity: **High** (5-7 days)

---

## Phase 4: Basic Tools Implementation

**Goal:** Implement core coding tools (read, bash, edit, write, grep, find, ls).

### Files to Create

```
crates/pi-coding-agent/
├── Cargo.toml
└── src/
    ├── lib.rs
    ├── tools/
    │   ├── mod.rs
    │   ├── read.rs       # File reading tool
    │   ├── bash.rs       # Shell command execution
    │   ├── edit.rs       # File editing tool
    │   ├── write.rs      # File writing tool
    │   ├── grep.rs       # Content search tool
    │   ├── find.rs       # File search tool
    │   └── ls.rs         # Directory listing tool
    └── schemas.rs        # JSON schemas for tool parameters
```

### Tool Implementations

```rust
// crates/pi-coding-agent/src/tools/read.rs
pub struct ReadTool;

#[async_trait]
impl AgentTool for ReadTool {
    fn name(&self) -> &str { "read" }
    fn description(&self) -> &str { "Read a file from the filesystem" }
    fn parameters(&self) -> &serde_json::Value { /* JSON Schema */ }
    
    async fn execute(
        &self,
        _tool_call_id: &str,
        params: serde_json::Value,
        _signal: Option<CancellationToken>,
        _on_update: Option<Box<dyn Fn(ToolResult) + Send>>,
    ) -> Result<ToolResult, PiError> {
        let args: ReadArgs = serde_json::from_value(params)?;
        let content = tokio::fs::read_to_string(&args.file_path).await?;
        Ok(ToolResult {
            content: vec![Content::Text { text: content, text_signature: None }],
            details: None,
        })
    }
}

// crates/pi-coding-agent/src/tools/bash.rs
pub struct BashTool;

#[async_trait]
impl AgentTool for BashTool {
    fn name(&self) -> &str { "bash" }
    fn description(&self) -> &str { "Execute a shell command" }
    
    async fn execute(
        &self,
        _tool_call_id: &str,
        params: serde_json::Value,
        signal: Option<CancellationToken>,
        on_update: Option<Box<dyn Fn(ToolResult) + Send>>,
    ) -> Result<ToolResult, PiError> {
        let args: BashArgs = serde_json::from_value(params)?;
        
        let mut cmd = tokio::process::Command::new("sh");
        cmd.arg("-c").arg(&args.command);
        
        // Handle timeout and cancellation
        let output = tokio::select! {
            output = cmd.output() => output?,
            _ = tokio::time::sleep(Duration::from_secs(args.timeout.unwrap_or(120))) => {
                return Err(PiError::Tool("Command timed out".into()));
            }
            _ = async { signal.map(|s| s.cancelled()).unwrap_or(std::future::pending()) } => {
                return Err(PiError::Aborted);
            }
        };
        
        Ok(ToolResult {
            content: vec![Content::Text { 
                text: String::from_utf8_lossy(&output.stdout).into_owned(), 
                text_signature: None 
            }],
            details: Some(serde_json::json!({
                "exit_code": output.status.code(),
                "stderr": String::from_utf8_lossy(&output.stderr),
            })),
        })
    }
}
```

### Dependencies
```toml
# crates/pi-coding-agent/Cargo.toml
[dependencies]
pi-core = { path = "../pi-core" }
pi-agent = { path = "../pi-agent" }
async-trait = "0.1"
tokio = { version = "1.0", features = ["full", "process"] }
serde = { version = "1.0", features = ["derive"] }
serde_json = "1.0"
glob = "0.3"
regex = "1.10"
grep = "0.3"  # ripgrep library
ignore = "0.4" # .gitignore aware traversal
tracing = "0.1"
```

### Success Criteria
- [ ] All 7 tools execute correctly
- [ ] Tools respect cancellation signals
- [ ] Error handling returns proper tool results
- [ ] Integration test: agent uses tools to complete a task

### Dependencies
- Phase 3 (pi-agent)

### Complexity: **Medium** (3-4 days)

---

## Phase 5: CLI & Session Persistence

**Goal:** Create the main CLI with session management.

### Files to Create

```
crates/pi-coding-agent/
├── src/
│   ├── main.rs          # CLI entry point
│   ├── cli.rs           # CLI argument parsing
│   ├── session.rs       # Session persistence
│   ├── config.rs        # Configuration loading
│   └── interactive.rs   # Interactive mode
```

### CLI Structure

```rust
// crates/pi-coding-agent/src/cli.rs
#[derive(Parser)]
#[command(name = "pi")]
#[command(about = "AI coding agent", long_about = None)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Commands,
}

#[derive(Subcommand)]
pub enum Commands {
    /// Start interactive session
    Interactive {
        /// Session ID to resume
        #[arg(short, long)]
        session: Option<String>,
        /// Model to use
        #[arg(short, long)]
        model: Option<String>,
    },
    /// Print mode (single prompt)
    Print {
        /// The prompt to send
        prompt: String,
        /// Model to use
        #[arg(short, long)]
        model: Option<String>,
    },
    /// RPC mode (JSON-RPC server)
    Rpc {
        /// Port to listen on
        #[arg(short, long, default_value = "8080")]
        port: u16,
    },
}

// crates/pi-coding-agent/src/session.rs
pub struct SessionManager {
    sessions_dir: PathBuf,
}

impl SessionManager {
    pub fn create(&self) -> Result<Session, PiError>;
    pub fn load(&self, id: &str) -> Result<Session, PiError>;
    pub fn save(&self, session: &Session) -> Result<(), PiError>;
    pub fn list(&self) -> Result<Vec<SessionInfo>, PiError>;
}

pub struct Session {
    pub id: String,
    pub created_at: i64,
    pub updated_at: i64,
    pub messages: Vec<Message>,
    pub model: Model,
    pub tree: MessageTree,  // For branching
}

// JSONL format for persistence
// Each line is a JSON object with type and data
// {"type": "message", "data": {...}}
// {"type": "branch", "parent": "msg_id", "data": {...}}
```

### Dependencies
```toml
# Additional dependencies for CLI
clap = { version = "4.0", features = ["derive"] }
dirs = "5.0"  # For config/session directories
chrono = { version = "0.4", features = ["serde"] }
uuid = { version = "1.0", features = ["v4"] }
```

### Success Criteria
- [ ] `pi interactive` starts interactive session
- [ ] `pi print "prompt"` sends single prompt
- [ ] Sessions persist to JSONL files
- [ ] Session resume works correctly
- [ ] Configuration loaded from `~/.config/pi/config.toml`

### Dependencies
- Phase 4 (tools)

### Complexity: **Medium** (3-4 days)

---

## Phase 6: Terminal UI (Optional/Advanced)

**Goal:** Implement TUI with differential rendering.

### Files to Create

```
crates/pi-tui/
├── Cargo.toml
└── src/
    ├── lib.rs
    ├── app.rs           # Main application state
    ├── ui.rs            # UI rendering
    ├── input.rs         # Key handling
    ├── components/
    │   ├── mod.rs
    │   ├── chat.rs      # Chat display
    │   ├── editor.rs    # Input editor
    │   └── status.rs    # Status bar
    └── diff.rs          # Differential rendering
```

### Dependencies
```toml
# crates/pi-tui/Cargo.toml
[dependencies]
pi-core = { path = "../pi-core" }
pi-agent = { path = "../pi-agent" }
crossterm = { version = "0.27", features = ["event-stream"] }
ratatui = "0.26"
tokio = { version = "1.0", features = ["full"] }
tui-textarea = "0.4"
```

### Complexity: **High** (5-7 days)

---

## Additional Providers (Post-MVP)

After MVP, add providers incrementally:

1. **Anthropic** - Claude API with streaming
2. **Google** - Gemini API
3. **AWS Bedrock** - Via AWS SDK
4. **Mistral** - Mistral API
5. **OpenRouter** - Unified API

---

## Testing Strategy

### Unit Tests
- Core type serialization/deserialization
- Message parsing and validation
- Tool parameter validation

### Integration Tests
- Mock HTTP server for LLM responses
- Tool execution with temp directories
- Session persistence roundtrip

### E2E Tests
- Full agent loop with mock LLM
- Tool execution sequences
- Error recovery scenarios

---

## Migration Considerations

### TypeScript → Rust Patterns

| TypeScript | Rust |
|------------|------|
| `Promise<T>` | `async fn -> Result<T, E>` |
| `EventEmitter` | `mpsc::channel` or `broadcast` |
| `AbortController` | `CancellationToken` (tokio-util) |
| `interface` | `trait` |
| `type union` | `enum` with `#[serde(tag)]` |
| `Record<string, T>` | `HashMap<String, T>` |
| `any` | `serde_json::Value` |

### Key Challenges

1. **Async Streaming** - TypeScript's async iterators translate to `mpsc::Receiver` or `impl Stream`
2. **Dynamic Tool Registry** - Use `Box<dyn AgentTool>` or type-erased registry
3. **Event System** - Replace callback-based events with channels
4. **Error Handling** - Use `thiserror` for structured errors, avoid panics

---

## Timeline Estimate

| Phase | Duration | Cumulative |
|-------|----------|------------|
| Phase 1: Core Types | 2-3 days | 3 days |
| Phase 2: LLM Streaming | 5-7 days | 10 days |
| Phase 3: Agent Loop | 5-7 days | 17 days |
| Phase 4: Tools | 3-4 days | 21 days |
| Phase 5: CLI | 3-4 days | 25 days |
| Phase 6: TUI | 5-7 days | 32 days |

**MVP (Phases 1-5): ~3-4 weeks**
**Full Port (including TUI): ~5-6 weeks**

---

## Getting Started

1. Initialize workspace:
```bash
cd pi-rs
cargo init --workspace
```

2. Create crates:
```bash
cargo new --lib crates/pi-core
cargo new --lib crates/pi-ai
cargo new --lib crates/pi-agent
cargo new --lib crates/pi-tui
cargo new crates/pi-coding-agent
```

3. Set up workspace `Cargo.toml`:
```toml
[workspace]
members = [
    "crates/pi-core",
    "crates/pi-ai",
    "crates/pi-agent",
    "crates/pi-tui",
    "crates/pi-coding-agent",
]
resolver = "2"
```

4. Begin Phase 1 with core types.