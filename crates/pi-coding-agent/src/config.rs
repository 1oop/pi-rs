use std::path::PathBuf;

use pi_core::PiResult;

pub struct Config {
    pub api_keys: std::collections::HashMap<String, String>,
    pub default_model: String,
    pub sessions_dir: PathBuf,
}

impl Config {
    pub fn load() -> PiResult<Self> {
        let config_dir = dirs::config_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("pi");

        let sessions_dir = config_dir.join("sessions");

        Ok(Config {
            api_keys: std::collections::HashMap::new(),
            default_model: "gpt-4o".to_string(),
            sessions_dir,
        })
    }

    pub fn get_api_key(&self, provider: &str) -> Option<&String> {
        self.api_keys.get(provider)
    }
}