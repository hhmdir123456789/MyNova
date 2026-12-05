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
        // 流式滑窗：不再把整篇文本复制成 Vec<char>（大文件查找省一次 O(n) 分配）。
        // window 里保存最近 needle.len() 个字符及其 (line, col)；每读一个字符滑一格，
        // 重叠命中因此天然保留。
        let mut chars = text.chars().peekable();
        let mut window: Vec<(char, usize, usize)> = Vec::with_capacity(needle.len());
        let mut before: Option<char> = None;
        let mut window_start = 0usize;
        let mut line = 0usize;
        let mut col = 0usize;

        while let Some(ch) = chars.next() {
            if window.len() == needle.len() {
                before = window.remove(0).0.into();
                window_start += 1;
            }
            window.push((ch, line, col));

            if window.len() == needle.len() {
                let matched = window
                    .iter()
                    .zip(needle.iter())
                    .all(|((text_ch, _, _), needle_ch)| {
                        if options.case_sensitive {
                            text_ch == needle_ch
                        } else {
                            text_ch.eq_ignore_ascii_case(needle_ch)
                        }
                    });
                let before_ok = !options.whole_word
                    || before.map(|previous| !is_word(previous)).unwrap_or(true);
                let after_ok = !options.whole_word
                    || chars
                        .peek()
                        .map(|next| !is_word(*next))
                        .unwrap_or(true);
                if matched && before_ok && after_ok {
                    self.results.push(SearchResult {
                        start: window_start,
                        end: window_start + needle.len(),
                        line: window[0].1,
                        col: window[0].2,
                        text: query.to_string(),
                    });
                    if self.results.len() >= 10_000 {
                        break;
                    }
                }
            }

            if ch == '\n' {
                line += 1;
                col = 0;
            } else {
                col += 1;
            }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_overlapping_matches_on_a_long_line_without_buffering_whole_text() {
        let text = "x".repeat(20_000);
        let mut search = Search::new();
        let results = search.search_with(&text, "xxx", SearchOptions::default());
        // 重叠命中 19998 处，但结果上限 10000。
        assert_eq!(results.len(), 10_000);
        assert_eq!((results[0].start, results[0].end), (0, 3));
        assert_eq!((results[1].start, results[1].end), (1, 4));
        assert_eq!(results[0].text, "xxx");
    }

    #[test]
    fn whole_word_and_case_insensitive_still_work() {
        let mut search = Search::new();
        let text = "Foo foobar FOO\n";
        let results = search.search_with(
            text,
            "foo",
            SearchOptions {
                case_sensitive: false,
                whole_word: true,
                regex: false,
            },
        );
        assert_eq!(results.len(), 2);
        assert_eq!(results[0].line, 0);
        assert_eq!(results[1].col, 11);
    }
}