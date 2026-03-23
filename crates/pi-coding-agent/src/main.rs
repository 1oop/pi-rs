mod cli;
mod config;
mod session;
mod tools;

use std::sync::Arc;

use clap::Parser;
use cli::{Cli, Commands};
use pi_ai::providers::{AnthropicProvider, GoogleProvider, OpenAiProvider};
use pi_agent::{Agent, AgentEvent, AgentTool};
use pi_core::{Model, PiError, PiResult};
use tools::{BashTool, EditTool, FindTool, GrepTool, LsTool, ReadTool, WriteTool};
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

fn get_tools() -> Vec<Box<dyn AgentTool>> {
    vec![
        Box::new(ReadTool::new()),
        Box::new(BashTool::new()),
        Box::new(EditTool::new()),
        Box::new(WriteTool::new()),
        Box::new(GrepTool::new()),
        Box::new(FindTool::new()),
        Box::new(LsTool::new()),
    ]
}

#[tokio::main]
async fn main() -> PiResult<()> {
    tracing_subscriber::registry()
        .with(tracing_subscriber::EnvFilter::new(
            std::env::var("RUST_LOG").unwrap_or_else(|_| "info".into()),
        ))
        .with(tracing_subscriber::fmt::layer())
        .init();

    let cli = Cli::parse();

    match cli.command {
        Commands::Interactive { session, model, provider, api_key } => {
            run_interactive(session, model, provider, api_key).await?;
        }
        Commands::Print { prompt, model, provider, api_key } => {
            run_print(prompt, model, provider, api_key).await?;
        }
        Commands::Rpc { port } => {
            run_rpc(port).await?;
        }
    }

    Ok(())
}

async fn run_interactive(
    session_id: Option<String>,
    model_id: Option<String>,
    provider_name: String,
    api_key: Option<String>,
) -> PiResult<()> {
    let model = resolve_model(model_id, &provider_name)?;
    let provider = create_provider(&provider_name, api_key)?;
    let mut agent = Agent::new(model, provider)
        .with_system_prompt("You are a helpful coding assistant.")
        .with_tools(get_tools());

    if let Some(id) = session_id {
        let session = session::load(&id)?;
        agent.set_system_prompt(&session.system_prompt);
        for msg in session.messages() {
            agent.add_message(msg.clone());
        }
    }

    println!("pi-rs interactive mode. Press Ctrl+C to exit.");
    println!("Model: {}", agent.state().model.id);
    println!("Provider: {}", provider_name);
    println!("Type your message and press Enter. Type 'exit' or 'quit' to exit.");
    println!();

    use std::io::{self, BufRead, Write};
    let stdin = io::stdin();
    let mut stdout = io::stdout();

    loop {
        print!("> ");
        stdout.flush().ok();
        
        let mut input = String::new();
        stdin.lock().read_line(&mut input).ok();
        let input = input.trim();
        
        if input.is_empty() || input == "exit" || input == "quit" {
            break;
        }
        
        agent.subscribe(Arc::new(|event| {
            match event {
                AgentEvent::ContentDelta { delta } => {
                    print!("{}", delta);
                    use std::io::Write;
                    std::io::stdout().flush().ok();
                }
                AgentEvent::ToolExecutionStart { tool_name, .. } => {
                    eprintln!("\n[Tool: {}]", tool_name);
                }
                AgentEvent::ToolExecutionEnd { tool_name, result, .. } => {
                    eprintln!("[Tool: {} -> done]", tool_name);
                    if let Some(content) = result.content.first() {
                        if let pi_core::Content::Text { text, .. } = content {
                            eprintln!("  Result: {} chars", text.len());
                        }
                    }
                }
                _ => {}
            }
        }));
        
        match agent.prompt(input).await {
            Ok(_) => {}
            Err(e) => eprintln!("Error: {}", e),
        }
        println!("\n");
    }

    Ok(())
}

async fn run_print(
    prompt: String,
    model_id: Option<String>,
    provider_name: String,
    api_key: Option<String>,
) -> PiResult<()> {
    let model = resolve_model(model_id, &provider_name)?;
    let provider = create_provider(&provider_name, api_key)?;
    let mut agent = Agent::new(model, provider)
        .with_system_prompt("You are a helpful coding assistant.")
        .with_tools(get_tools());

    agent.subscribe(Arc::new(|event| {
        match event {
            AgentEvent::MessageUpdate { stream_event, .. } => {
                if let pi_ai::StreamEvent::TextDelta { delta, .. } = stream_event {
                    print!("{}", delta);
                    use std::io::Write;
                    std::io::stdout().flush().ok();
                }
            }
            AgentEvent::ToolExecutionStart { tool_name, args, .. } => {
                eprintln!("\n[Executing: {}]", tool_name);
                eprintln!("  Args: {}", serde_json::to_string(&args).unwrap_or_default());
            }
            AgentEvent::ToolExecutionEnd { tool_name, is_error, .. } => {
                if *is_error {
                    eprintln!("[Tool: {} -> error]", tool_name);
                } else {
                    eprintln!("[Tool: {} -> done]", tool_name);
                }
            }
            _ => {}
        }
    }));

    agent.prompt(&prompt).await?;
    println!();

    Ok(())
}

async fn run_rpc(port: u16) -> PiResult<()> {
    println!("Starting RPC server on port {}", port);
    Ok(())
}

fn create_provider(provider_name: &str, api_key: Option<String>) -> PiResult<Arc<dyn pi_ai::Provider>> {
    match provider_name {
        "openai" => {
            let key = api_key
                .or_else(|| std::env::var("OPENAI_API_KEY").ok())
                .ok_or_else(|| PiError::Config("OPENAI_API_KEY not set".into()))?;
            Ok(Arc::new(OpenAiProvider::new(key)))
        }
        "anthropic" => {
            let key = api_key
                .or_else(|| std::env::var("ANTHROPIC_API_KEY").ok())
                .ok_or_else(|| PiError::Config("ANTHROPIC_API_KEY not set".into()))?;
            Ok(Arc::new(AnthropicProvider::new(key)))
        }
        "google" | "gemini" => {
            let key = api_key
                .or_else(|| std::env::var("GEMINI_API_KEY").ok())
                .or_else(|| std::env::var("GOOGLE_API_KEY").ok())
                .ok_or_else(|| PiError::Config("GEMINI_API_KEY or GOOGLE_API_KEY not set".into()))?;
            Ok(Arc::new(GoogleProvider::new(key)))
        }
        _ => Err(PiError::Config(format!("Unknown provider: {}", provider_name))),
    }
}

fn resolve_model(model_id: Option<String>, provider: &str) -> PiResult<Model> {
    let id = model_id.unwrap_or_else(|| match provider {
        "openai" => "gpt-4o".to_string(),
        "anthropic" => "claude-3-5-sonnet-20241022".to_string(),
        "google" => "gemini-1.5-pro".to_string(),
        _ => "gpt-4o".to_string(),
    });
    
    let api = match provider {
        "openai" => "openai-completions",
        "anthropic" => "anthropic-messages",
        "google" => "google-gemini",
        _ => "openai-completions",
    };
    
    Ok(Model::new(id, provider.to_string(), api.to_string()))
}