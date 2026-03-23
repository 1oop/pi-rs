use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(name = "pi")]
#[command(about = "AI coding agent", long_about = None)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Commands,
}

#[derive(Subcommand)]
pub enum Commands {
    Interactive {
        #[arg(short, long)]
        session: Option<String>,
        #[arg(short, long)]
        model: Option<String>,
        #[arg(long, default_value = "openai")]
        provider: String,
        #[arg(long, env = "OPENAI_API_KEY")]
        api_key: Option<String>,
    },
    Print {
        prompt: String,
        #[arg(short, long)]
        model: Option<String>,
        #[arg(long, default_value = "openai")]
        provider: String,
        #[arg(long, env = "OPENAI_API_KEY")]
        api_key: Option<String>,
    },
    Rpc {
        #[arg(short, long, default_value = "8080")]
        port: u16,
    },
}