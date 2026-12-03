//! 字素簇（Grapheme Cluster）处理 —— 致命缺陷 #2 修复

use compact_str::CompactString;
use unicode_segmentation::UnicodeSegmentation;

#[derive(Clone, Default)]
pub struct Line {
    raw: CompactString,
    grapheme_cache: Option<Vec<usize>>, // 字节偏移缓存
}

impl Line {
    pub fn from_str(s: &str) -> Self {
        Self { raw: s.into(), grapheme_cache: None }
    }

    pub fn byte_to_grapheme_index(&mut self, byte_pos: usize) -> usize {
        if let Some(cache) = self.grapheme_cache.as_ref() {
            return cache.binary_search(&byte_pos).unwrap_or_else(|i| i.saturating_sub(1));
        }
        let mut cache = Vec::new();
        let mut byte_acc = 0;
        for g in self.raw.graphemes(true) {
            cache.push(byte_acc);
            byte_acc += g.len();
        }
        cache.push(byte_acc);
        self.grapheme_cache = Some(cache);
        self.byte_to_grapheme_index(byte_pos)
    }
}
