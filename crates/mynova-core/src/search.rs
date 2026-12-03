//! 搜索功能
//!
//! `SearchResult` 的 `start`/`end` 与 `Rope` 一致，都是**字符下标**。

use crate::rope::SearchResult;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SearchOptions {
    pub case_sensitive: bool,
    pub whole_word: bool,
    pub regex: bool,
}

impl Default for SearchOptions {
    fn default() -> Self {
        Self {
            case_sensitive: true,
            whole_word: false,
            regex: false,
        }
    }
}

fn is_word(ch: char) -> bool {
    ch.is_alphanumeric() || ch == '_'
}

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
        self.search_with(text, query, SearchOptions::default())
    }

    pub fn search_with(
        &mut self,
        text: &str,
        query: &str,
        options: SearchOptions,
    ) -> Vec<SearchResult> {
        self.query = query.to_string();
        self.current_index = 0;
        self.results.clear();

        if options.regex {
            let Ok(re) = regex::Regex::new(query) else {
                return Vec::new();
            };
            let mut line_starts = vec![0usize];
            for (index, ch) in text.char_indices() {
                if ch == '\n' {
                    line_starts.push(index + 1);
                }
            }
            for found in re.find_iter(text).take(10_000) {
                let start = text[..found.start()].chars().count();
                let end = text[..found.end()].chars().count();
                let line = line_starts
                    .partition_point(|offset| *offset <= found.start())
                    .saturating_sub(1);
                let line_start = line_starts[line];
                let col = text[line_start..found.start()].chars().count();
                self.results.push(SearchResult {
                    start,
                    end,
                    line,
                    col,
                    text: found.as_str().to_string(),
                });
            }
            return self.results.clone();
        }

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
        while i + needle.len() <= hay.len() {
            // 先比首字符，减少大多数位置的全长比较；忽略大小写仅对 ASCII 生效
            let first_ok = if options.case_sensitive {
                hay[i] == needle[0]
            } else {
                hay[i].eq_ignore_ascii_case(&needle[0])
            };
            let matched = first_ok
                && (1..needle.len()).all(|k| {
                    if options.case_sensitive {
                        hay[i + k] == needle[k]
                    } else {
                        hay[i + k].eq_ignore_ascii_case(&needle[k])
                    }
                });
            if matched {
                let before_ok = !options.whole_word
                    || i == 0
                    || !is_word(hay[i - 1]);
                let after_ok = !options.whole_word
                    || i + needle.len() >= hay.len()
                    || !is_word(hay[i + needle.len()]);
                if before_ok && after_ok {
                    self.results.push(SearchResult {
                        start: i,
                        end: i + needle.len(),
                        line,
                        col,
                        text: query.to_string(),
                    });
                    if self.results.len() >= 10_000 {
                        break;
                    }
                }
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
