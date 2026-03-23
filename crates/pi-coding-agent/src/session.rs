use std::path::PathBuf;
use std::collections::HashMap;

use pi_core::{Content, Message, Model, PiError, PiResult};

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct SessionEntry {
    pub id: String,
    #[serde(rename = "parentId")]
    pub parent_id: Option<String>,
    pub message: Message,
    pub timestamp: i64,
}

#[derive(Debug, Clone)]
pub struct Session {
    pub id: String,
    pub name: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
    pub entries: Vec<SessionEntry>,
    pub branches: HashMap<String, String>,
    pub model: Model,
    pub system_prompt: String,
}

impl Session {
    pub fn new(model: Model) -> Self {
        let now = chrono::Utc::now().timestamp_millis();
        Session {
            id: uuid::Uuid::new_v4().to_string(),
            name: None,
            created_at: now,
            updated_at: now,
            entries: Vec::new(),
            branches: HashMap::new(),
            model,
            system_prompt: String::new(),
        }
    }

    pub fn with_name(mut self, name: impl Into<String>) -> Self {
        self.name = Some(name.into());
        self
    }

    pub fn with_system_prompt(mut self, prompt: impl Into<String>) -> Self {
        self.system_prompt = prompt.into();
        self
    }

    pub fn add_message(&mut self, message: Message) -> String {
        let entry_id = uuid::Uuid::new_v4().to_string();
        let parent_id = self.entries.last().map(|e| e.id.clone());
        
        let entry = SessionEntry {
            id: entry_id.clone(),
            parent_id,
            message,
            timestamp: chrono::Utc::now().timestamp_millis(),
        };
        
        self.entries.push(entry);
        self.updated_at = chrono::Utc::now().timestamp_millis();
        
        entry_id
    }

    pub fn messages(&self) -> Vec<&Message> {
        self.entries.iter().map(|e| &e.message).collect()
    }

    pub fn fork(&mut self, from_entry_id: &str) -> Option<String> {
        let entry_index = self.entries.iter().position(|e| e.id == from_entry_id)?;
        
        let branch_id = uuid::Uuid::new_v4().to_string();
        let current_head = self.entries.last()?.id.clone();
        
        self.branches.insert(branch_id.clone(), current_head);
        
        let mut new_entries = self.entries[..=entry_index].to_vec();
        std::mem::swap(&mut self.entries, &mut new_entries);
        
        Some(branch_id)
    }

    pub fn get_message_count(&self) -> usize {
        self.entries.len()
    }

    pub fn needs_compaction(&self, threshold: usize) -> bool {
        self.entries.len() > threshold
    }

    pub fn compact(&mut self, keep_recent: usize, summary: String) {
        if self.entries.len() <= keep_recent {
            return;
        }
        
        let remove_count = self.entries.len() - keep_recent;
        
        let summary_entry = SessionEntry {
            id: uuid::Uuid::new_v4().to_string(),
            parent_id: None,
            message: Message::assistant(
                vec![Content::text(format!("[Session compacted: {} earlier messages summarized]\n\n{}", remove_count, summary))],
                self.model.api.clone(),
                self.model.provider.clone(),
                self.model.id.clone(),
                pi_core::Usage::default(),
                pi_core::StopReason::Stop,
            ),
            timestamp: chrono::Utc::now().timestamp_millis(),
        };
        
        let recent_entries = self.entries.split_off(remove_count);
        
        self.entries.clear();
        self.entries.push(summary_entry);
        self.entries.extend(recent_entries);
        
        if let Some(first) = self.entries.first_mut() {
            first.parent_id = None;
        }
        
        self.updated_at = chrono::Utc::now().timestamp_millis();
    }

    pub fn token_estimate(&self) -> usize {
        self.entries
            .iter()
            .map(|e| match &e.message {
                Message::User { content, .. } => {
                    match content {
                        pi_core::UserContent::String(s) => s.len() / 4,
                        pi_core::UserContent::Parts(parts) => {
                            parts.iter().map(|p| {
                                if let Content::Text { text, .. } = p {
                                    text.len() / 4
                                } else {
                                    100
                                }
                            }).sum()
                        }
                    }
                }
                Message::Assistant { content, .. } => {
                    content.iter().map(|c| {
                        if let Content::Text { text, .. } = c {
                            text.len() / 4
                        } else {
                            100
                        }
                    }).sum()
                }
                Message::ToolResult { content, .. } => {
                    content.iter().map(|c| {
                        if let Content::Text { text, .. } = c {
                            text.len() / 4
                        } else {
                            100
                        }
                    }).sum()
                }
            })
            .sum()
    }
}

pub fn sessions_dir() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("pi")
        .join("sessions")
}

pub fn load(id: &str) -> PiResult<Session> {
    let session_file = sessions_dir().join(format!("{}.jsonl", id));

    if !session_file.exists() {
        return Err(PiError::Session(format!("Session not found: {}", id)));
    }

    let content = std::fs::read_to_string(&session_file)?;
    let mut entries = Vec::new();
    let mut metadata: Option<SessionMetadata> = None;

    for line in content.lines() {
        if line.starts_with("{\"type\":\"metadata\"") {
            if let Ok(meta) = serde_json::from_str::<SessionMetadata>(line) {
                metadata = Some(meta);
            }
        } else if line.starts_with("{\"type\":\"entry\"") {
            if let Ok(entry) = serde_json::from_str::<SessionEntryWrapper>(line) {
                entries.push(entry.data);
            }
        }
    }

    let meta = metadata.unwrap_or_else(|| SessionMetadata {
        entry_type: "metadata".to_string(),
        id: id.to_string(),
        name: None,
        created_at: 0,
        model: Model::new("gpt-4o", "openai".into(), "openai-completions".into()),
        system_prompt: String::new(),
    });

    Ok(Session {
        id: meta.id,
        name: meta.name,
        created_at: meta.created_at,
        updated_at: entries.last().map(|e| e.timestamp).unwrap_or(0),
        entries,
        branches: HashMap::new(),
        model: meta.model,
        system_prompt: meta.system_prompt,
    })
}

pub fn save(session: &Session) -> PiResult<()> {
    let dir = sessions_dir();
    std::fs::create_dir_all(&dir)?;

    let session_file = dir.join(format!("{}.jsonl", session.id));
    let mut content = String::new();

    let metadata = SessionMetadata {
        entry_type: "metadata".to_string(),
        id: session.id.clone(),
        name: session.name.clone(),
        created_at: session.created_at,
        model: session.model.clone(),
        system_prompt: session.system_prompt.clone(),
    };
    
    content.push_str(&serde_json::to_string(&metadata)?);
    content.push('\n');

    for entry in &session.entries {
        let wrapper = SessionEntryWrapper {
            entry_type: "entry".to_string(),
            data: entry.clone(),
        };
        content.push_str(&serde_json::to_string(&wrapper)?);
        content.push('\n');
    }

    std::fs::write(&session_file, content)?;
    Ok(())
}

pub fn list() -> PiResult<Vec<SessionInfo>> {
    let dir = sessions_dir();
    if !dir.exists() {
        return Ok(Vec::new());
    }

    let mut sessions = Vec::new();
    
    for entry in std::fs::read_dir(&dir)? {
        let entry = entry?;
        let path = entry.path();
        
        if path.extension().map(|e| e == "jsonl").unwrap_or(false) {
            if let Some(stem) = path.file_stem() {
                let id = stem.to_string_lossy().to_string();
                if let Ok(session) = load(&id) {
                    sessions.push(SessionInfo {
                        id: session.id,
                        name: session.name,
                        message_count: session.entries.len(),
                        created_at: session.created_at,
                        updated_at: session.updated_at,
                    });
                }
            }
        }
    }

    sessions.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
    Ok(sessions)
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct SessionMetadata {
    #[serde(rename = "type")]
    entry_type: String,
    id: String,
    name: Option<String>,
    created_at: i64,
    model: Model,
    system_prompt: String,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct SessionEntryWrapper {
    #[serde(rename = "type")]
    entry_type: String,
    data: SessionEntry,
}

#[derive(Debug, Clone)]
pub struct SessionInfo {
    pub id: String,
    pub name: Option<String>,
    pub message_count: usize,
    pub created_at: i64,
    pub updated_at: i64,
}