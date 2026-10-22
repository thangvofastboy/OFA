#![allow(dead_code)]

//! Local Ollama LLM provider integration for offline, privacy-first AI assistance.

use serde::{Deserialize, Serialize};

/// Ollama service endpoint configuration.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OllamaEndpoint {
    pub base_url: String,
    pub model: String,
}

impl Default for OllamaEndpoint {
    fn default() -> Self {
        Self {
            base_url: "http://127.0.0.1:11434".to_string(),
            model: "qwen2.5-coder".to_string(),
        }
    }
}

/// Request payload for Ollama's generate API.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OllamaGenerateRequest {
    pub model: String,
    pub prompt: String,
    pub stream: bool,
}

/// Single completion response from Ollama.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OllamaGenerateResponse {
    pub response: String,
    #[serde(default)]
    pub done: bool,
    #[serde(default)]
    pub total_duration: Option<u64>,
}

/// An installed model entry from /api/tags.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OllamaModelTag {
    pub name: String,
    pub modified_at: String,
    pub size: u64,
}

#[derive(Clone, Debug, Default, Deserialize)]
struct TagsResponse {
    #[serde(default)]
    models: Vec<OllamaModelTag>,
}

impl OllamaEndpoint {
    pub fn new(base_url: &str, model: &str) -> Self {
        Self {
            base_url: base_url.trim_end_matches('/').to_string(),
            model: model.to_string(),
        }
    }

    pub fn generate_url(&self) -> String {
        format!("{}/api/generate", self.base_url)
    }

    pub fn tags_url(&self) -> String {
        format!("{}/api/tags", self.base_url)
    }

    pub fn make_request(&self, prompt: &str) -> OllamaGenerateRequest {
        OllamaGenerateRequest {
            model: self.model.clone(),
            prompt: prompt.to_string(),
            stream: false,
        }
    }

    pub fn parse_tags(json: &str) -> Result<Vec<OllamaModelTag>, serde_json::Error> {
        let resp: TagsResponse = serde_json::from_str(json)?;
        Ok(resp.models)
    }
}
