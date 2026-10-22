#![allow(dead_code)]

//! Fast-access developer scratchpad with tagged snippets for rapid terminal insertion.

use serde::{Deserialize, Serialize};

/// A single developer snippet item.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScratchSnippet {
    pub id: String,
    pub title: String,
    pub content: String,
    pub tag: String,
}

/// Scratchpad store managing developer snippets.
#[derive(Clone, Debug, Default)]
pub struct ScratchpadStore {
    snippets: Vec<ScratchSnippet>,
}

impl ScratchpadStore {
    pub fn new() -> Self {
        Self {
            snippets: Vec::new(),
        }
    }

    pub fn add(&mut self, snippet: ScratchSnippet) {
        if let Some(pos) = self.snippets.iter().position(|s| s.id == snippet.id) {
            self.snippets[pos] = snippet;
        } else {
            self.snippets.push(snippet);
        }
    }

    pub fn remove(&mut self, id: &str) -> bool {
        if let Some(pos) = self.snippets.iter().position(|s| s.id == id) {
            self.snippets.remove(pos);
            true
        } else {
            false
        }
    }

    pub fn filter_by_tag(&self, tag: &str) -> Vec<&ScratchSnippet> {
        self.snippets
            .iter()
            .filter(|s| s.tag.eq_ignore_ascii_case(tag))
            .collect()
    }

    pub fn search(&self, query: &str) -> Vec<&ScratchSnippet> {
        let q = query.to_lowercase();
        self.snippets
            .iter()
            .filter(|s| {
                s.title.to_lowercase().contains(&q) || s.content.to_lowercase().contains(&q)
            })
            .collect()
    }

    pub fn all(&self) -> &[ScratchSnippet] {
        &self.snippets
    }
}
