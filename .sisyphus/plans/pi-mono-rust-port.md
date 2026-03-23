# pi-mono → Rust Port: Current State & Implementation Plan

## Executive Summary

**Status: 70% Complete** — The scaffolding is done. Core types, tools, and OpenAI streaming are implemented. The critical missing piece is the **agent loop** that connects LLM ↔ Agent ↔ Tools.

---

## Current Implementation State

### ✅ COMPLETE

| Component | File | Status |
|-----------|------|--------|
| Workspace | `Cargo.toml` | 5 crates configured |
| Core types | `pi-core/src/*.rs` | Model, Message, Content, Provider, ThinkingLevel, StopReason |
| OpenAI provider | `pi-ai/src/providers/openai.rs` | SSE streaming, message building |
| Tool trait | `pi-agent/src/tool.rs` | AgentTool trait, ToolResult |
| Read tool | `pi-coding-agent/src/tools/read.rs` | File reading with offset/limit |
| Bash tool | `pi-coding-agent/src/tools/bash.rs` | Command execution with timeout |
| Edit tool | `pi-coding-agent/src/tools/edit.rs` | String replacement |
| Write tool | `pi-coding-agent/src/tools/write.rs` | File writing |
| Grep tool | `pi-coding-agent/src/tools/grep.rs` | Regex search with ignore |
| Find tool | `pi-coding-agent/src/tools/find.rs` | Glob pattern matching |
| Ls tool | `pi-coding-agent/src/tools/ls.rs` | Directory listing |
| Session | `pi-coding-agent/src/session.rs` | JSONL save/load |
| Agent struct | `pi-agent/src/agent.rs` | State, events, steering/follow-up queues |
| CLI | `pi-coding-agent/src/main.rs` | Clap with interactive/print/rpc modes |
| TUI App | `pi-tui/src/app.rs` | Data structure (no rendering) |

### ❌ INCOMPLETE/MISSING

| Component | File | Issue |
|-----------|------|-------|
| **Agent loop** | `pi-agent/src/agent.rs:run_loop()` | Returns `Ok(())` immediately — NO LLM CALLS |
| **Tool execution** | `pi-agent/src/executor.rs` | Exists but not connected to agent |
| **LLM connection** | `pi-agent/src/agent.rs` | Agent has no LlmClient reference |
| Anthropic provider | `pi-ai/src/providers/` | Not implemented |
| Google provider | `pi-ai/src/providers/` | Not implemented |
| TUI rendering | `pi-tui/src/` | No terminal loop |
| RPC server | `pi-coding-agent/src/main.rs` | Stub only |
| Tests | `**/tests/` | None exist |

---

## Critical Path: Agent Loop Implementation

The agent loop is the heart of the system. It must:

```
1. Build Context (system prompt + messages + tools)
2. Call LLM provider.stream()
3. Stream response events:
   - TextDelta → emit to listeners
   - ToolCall → queue for execution
4. Execute tools (parallel or sequential)
5. Add ToolResult messages
6. Repeat until no more tool calls
7. Emit AgentEnd
```

### Required Changes

#### 1. Add LlmClient to Agent

```rust
// pi-agent/src/agent.rs
pub struct Agent {
    state: AgentState,
    client: Arc<dyn LlmClient>,  // ADD THIS
    // ...
}
```

#### 2. Implement run_loop()

```rust
// pi-agent/src/agent.rs
async fn run_loop(&mut self) -> PiResult<()> {
    loop {
        // Build context
        let context = self.build_context();
        
        // Stream from LLM
        let mut stream = self.client.stream(&self.state.model, &context).await?;
        
        let mut tool_calls = Vec::new();
        
        while let Some(event) = stream.next().await {
            match event {
                StreamEvent::TextDelta { delta, .. } => {
                    self.emit(AgentEvent::ContentDelta { delta });
                }
                StreamEvent::ToolCall { id, name, arguments } => {
                    tool_calls.push((id, name, arguments));
                }
                StreamEvent::Done { .. } => break,
                _ => {}
            }
        }
        
        // Execute tools
        if !tool_calls.is_empty() {
            for (id, name, args) in tool_calls {
                let result = self.execute_tool(&name, args).await?;
                self.state.messages.push(Message::tool_result(id, result));
            }
            continue; // Another turn
        }
        
        break; // No tool calls, done
    }
    Ok(())
}
```

#### 3. Connect ToolExecutor

```rust
// pi-agent/src/agent.rs
async fn execute_tool(&mut self, name: &str, args: Value) -> PiResult<ToolResult> {
    let tool = self.state.tools.iter()
        .find(|t| t.name() == name)
        .ok_or_else(|| PiError::Tool(format!("Unknown tool: {}", name)))?;
    
    self.emit(AgentEvent::ToolExecutionStart { name: name.into() });
    let result = tool.execute("", args, None, None).await?;
    self.emit(AgentEvent::ToolExecutionEnd { name: name.into() });
    
    Ok(result)
}
```

---

## Phase 1: Complete Core Loop (CRITICAL)

### Task 1.1: Add LlmClient trait to pi-ai

**File:** `pi-ai/src/client.rs`

```rust
#[async_trait]
pub trait LlmClient: Send + Sync {
    async fn stream(&self, model: &Model, context: &Context) 
        -> PiResult<Box<dyn MessageStream>>;
}
```

**Success:** Trait compiles, Provider impls it.

### Task 1.2: Modify Agent to hold LlmClient

**File:** `pi-agent/src/agent.rs`

- Add `client: Arc<dyn LlmClient>` field
- Add `with_client()` builder
- Pass client through from main.rs

**Success:** Agent can be created with a client.

### Task 1.3: Implement run_loop()

**File:** `pi-agent/src/agent.rs`

- Implement the full loop: stream → parse → execute tools → repeat
- Handle streaming events
- Handle tool calls
- Handle errors/aborts

**Success:** 
```bash
cargo run -- print -p "What is 2+2?" 
# Should stream response from LLM
```

### Task 1.4: Wire up tools

**File:** `pi-coding-agent/src/main.rs`

- Create tool instances
- Pass to Agent with `with_tools()`

**Success:**
```bash
cargo run -- print -p "Read the Cargo.toml file"
# Should execute read tool and return content
```

---

## Phase 2: Interactive Mode

### Task 2.1: Implement TUI rendering

**File:** `pi-tui/src/ui.rs`

- Terminal setup with crossterm
- Main loop: read input → render
- Message display
- Input editor

**Success:** Interactive mode shows UI and accepts input.

### Task 2.2: Connect Agent events to TUI

**File:** `pi-tui/src/app.rs`

- Subscribe to Agent events
- Update messages list on MessageEnd
- Display streaming text

**Success:** Streaming responses appear in TUI.

---

## Phase 3: Additional Providers

### Task 3.1: Anthropic provider

**File:** `pi-ai/src/providers/anthropic.rs`

- Implement Provider trait
- Handle Anthropic-specific API format
- Handle tool calls in Anthropic format

**Success:** `--provider anthropic --model claude-3-opus` works.

### Task 3.2: Google provider

**File:** `pi-ai/src/providers/google.rs`

- Implement Provider trait
- Handle Gemini API format

**Success:** `--provider google --model gemini-pro` works.

---

## Phase 4: Polish

### Task 4.1: Add tests

- Unit tests for core types
- Integration tests for tools
- Mock provider for agent tests

### Task 4.2: Error handling

- Better error messages
- Retry logic
- Graceful degradation

### Task 4.3: Session management

- Auto-save
- Compaction
- Fork/branch

---

## Dependency Graph

```
Phase 1 (Core Loop)
├── 1.1 LlmClient trait ──► 1.2 Agent with client ──► 1.3 run_loop() ──► 1.4 Wire tools
│                                                      │
│                                                      ▼
│                                               MVP COMPLETE
│
Phase 2 (Interactive) ──► depends on Phase 1
│
Phase 3 (Providers) ──► can run parallel with Phase 2
│
Phase 4 (Polish) ──► depends on all above
```

---

## Parallel Execution

| Wave | Tasks (can run simultaneously) |
|------|-------------------------------|
| 1 | 1.1 (LlmClient trait), 3.1 (Anthropic provider), 3.2 (Google provider) |
| 2 | 1.2 (Agent with client), 2.1 (TUI rendering) |
| 3 | 1.3 (run_loop), 2.2 (Connect events) |
| 4 | 1.4 (Wire tools), 4.1 (Tests) |
| 5 | 4.2 (Error handling), 4.3 (Session management) |

---

## MVP Success Criteria

**Minimum Viable:**
```bash
# This MUST work after Phase 1:
cargo run -- print -p "Read README.md and summarize it"

# Expected:
# 1. Agent calls LLM
# 2. LLM decides to use read tool
# 3. Agent executes read tool
# 4. Agent sends tool result back to LLM
# 5. LLM generates summary
# 6. Summary is printed
```

---

## Estimated Effort

| Phase | Tasks | Time |
|-------|-------|------|
| 1.1 LlmClient trait | 1 | 1h |
| 1.2 Agent with client | 1 | 1h |
| 1.3 run_loop() | 1 | 4h |
| 1.4 Wire tools | 1 | 1h |
| **Phase 1 Total** | 4 | **7h** |
| 2.1 TUI rendering | 1 | 4h |
| 2.2 Connect events | 1 | 2h |
| **Phase 2 Total** | 2 | **6h** |
| 3.1 Anthropic | 1 | 3h |
| 3.2 Google | 1 | 3h |
| **Phase 3 Total** | 2 | **6h** |
| 4.1 Tests | 1 | 2h |
| 4.2 Error handling | 1 | 2h |
| 4.3 Session management | 1 | 2h |
| **Phase 4 Total** | 3 | **6h** |
| **TOTAL** | 11 | **25h** |

---

## Environment Setup Required

```bash
# Add Rust to PATH
export PATH="$HOME/.cargo/bin:$PATH"

# Verify
cargo --version
rustc --version
```

---

## Next Immediate Steps

1. **Set up PATH** for cargo/rustc
2. **Run `cargo build`** to verify current state
3. **Create LlmClient trait** (Task 1.1)
4. **Implement run_loop()** (Task 1.3)
5. **Test with OpenAI** (Task 1.4)