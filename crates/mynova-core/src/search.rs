//! 搜索功能
//!
//! `SearchResult` 的 `start`/`end` 与 `Rope` 一致，都是**字符下标**。

use crate::rope::SearchResult;

#[derive(Default)]
pub struct Search {
    pub query: String,
    pub results: Vec<SearchResult>,
    pub current_index: usize,
}

impl Search {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn search(&mut self, text: &str, query: &str) -> Vec<SearchResult> {
        self.query = query.to_string();
        self.current_index = 0;
        self.results.clear();

        let needle: Vec<char> = query.chars().collect();
        if needle.is_empty() {
            return Vec::new();
        }
        let hay: Vec<char> = text.chars().collect();
        if hay.len() < needle.len() {
            return Vec::new();
        }

        let mut line = 0usize;
        let mut col = 0usize;
        let mut i = 0usize;
        while i < hay.len() {
            if i + needle.len() <= hay.len() && hay[i..i + needle.len()] == needle[..] {
                self.results.push(SearchResult {
                    start: i,
                    end: i + needle.len(),
                    line,
                    col,
                    text: query.to_string(),
                });
            }
            if hay[i] == '\n' {
                line += 1;
                col = 0;
            } else {
                col += 1;
            }
            i += 1;
        }
        self.results.clone()
    }

    pub fn next_result(&mut self) -> Option<&SearchResult> {
        if self.results.is_empty() {
            return None;
        }
        self.current_index = (self.current_index + 1) % self.results.len();
        Some(&self.results[self.current_index])
    }

    pub fn prev_result(&mut self) -> Option<&SearchResult> {
        if self.results.is_empty() {
            return None;
        }
        self.current_index = if self.current_index == 0 {
            self.results.len() - 1
        } else {
            self.current_index - 1
        };
        Some(&self.results[self.current_index])
    }
}
