mod bash;
mod edit;
mod find;
mod grep;
mod ls;
mod read;
mod write;

pub use bash::BashTool;
pub use edit::EditTool;
pub use find::FindTool;
pub use grep::GrepTool;
pub use ls::LsTool;
pub use read::ReadTool;
pub use write::WriteTool;

use pi_agent::AgentTool;

pub fn default_tools() -> Vec<Box<dyn AgentTool>> {
    vec![
        Box::new(ReadTool::new()),
        Box::new(WriteTool::new()),
        Box::new(EditTool::new()),
        Box::new(BashTool::new()),
        Box::new(GrepTool::new()),
        Box::new(FindTool::new()),
        Box::new(LsTool::new()),
    ]
}