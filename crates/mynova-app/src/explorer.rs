//! 文件树与项目搜索（纯文件系统逻辑，不依赖 GUI）
//!
//! 设计目标：侧栏展示"展开状态决定可见行"的扁平列表；
//! 项目搜索返回可点击的 (文件, 行号, 文本)。目录遍历会跳过
//! `.git`、`target`、`node_modules`、`__pycache__`、`venv` 等噪音目录。

use std::collections::HashSet;
use std::path::{Path, PathBuf};

const SKIP_DIRS: &[&str] = &[
    ".git",
    "target",
    "node_modules",
    "__pycache__",
    ".venv",
    "venv",
    ".idea",
    ".vscode",
    "dist",
    "build",
];

const TEXT_EXTENSIONS: &[&str] = &[
    "py", "rs", "js", "ts", "jsx", "tsx", "html", "css", "json", "toml", "md", "txt",
    "yaml", "yml", "c", "h", "cpp", "hpp", "java", "go", "sh", "bat", "ps1", "cfg", "ini",
];

const MAX_SEARCH_FILE_BYTES: u64 = 2 * 1024 * 1024;

#[derive(Clone, Debug)]
pub struct TreeEntry {
    pub path: PathBuf,
    pub name: String,
    pub depth: usize,
    pub is_dir: bool,
    pub expanded: bool,
}

impl TreeEntry {
    /// 侧栏显示文本：目录带展开标记。
    pub fn label(&self) -> String {
        if self.is_dir {
            format!("{} {}", if self.expanded { "v" } else { ">" }, self.name)
        } else {
            self.name.clone()
        }
    }
}

#[derive(Clone, Debug)]
pub struct SearchHit {
    pub path: PathBuf,
    pub line: usize,
    pub col: usize,
    pub text: String,
    /// 命中行的上一行（去掉首尾空白、截断 120 字符）。
    pub before: Option<String>,
    /// 命中行的下一行。
    pub after: Option<String>,
}

/// 按展开状态递归扫描，返回扁平的可见行。
pub fn scan_tree(root: &Path, expanded: &HashSet<PathBuf>, max_entries: usize) -> Vec<TreeEntry> {
    let mut out = Vec::new();
    walk(root, 0, expanded, max_entries, &mut out);
    out
}

fn walk(
    dir: &Path,
    depth: usize,
    expanded: &HashSet<PathBuf>,
    max_entries: usize,
    out: &mut Vec<TreeEntry>,
) {
    if out.len() >= max_entries {
        return;
    }
    let Ok(read_dir) = std::fs::read_dir(dir) else {
        return;
    };
    let mut items: Vec<_> = read_dir
        .filter_map(|entry| entry.ok())
        .filter(|entry| {
            // 跳过符号链接，避免目录环/重复遍历
            let is_symlink = entry.file_type().map(|t| t.is_symlink()).unwrap_or(false);
            !is_symlink && should_show(&entry.path())
        })
        .collect();

    items.sort_by(|a, b| {
        let a_dir = a.path().is_dir();
        let b_dir = b.path().is_dir();
        b_dir.cmp(&a_dir).then_with(|| {
            a.file_name()
                .to_string_lossy()
                .to_lowercase()
                .cmp(&b.file_name().to_string_lossy().to_lowercase())
        })
    });

    for item in items {
        if out.len() >= max_entries {
            break;
        }
        let path = item.path();
        let is_dir = path.is_dir();
        let name = item.file_name().to_string_lossy().to_string();
        let is_expanded = is_dir && expanded.contains(&path);
        out.push(TreeEntry {
            path: path.clone(),
            name,
            depth,
            is_dir,
            expanded: is_expanded,
        });
        if is_dir && is_expanded {
            walk(&path, depth + 1, expanded, max_entries, out);
        }
    }
}

fn should_show(path: &Path) -> bool {
    let Some(name) = path.file_name().map(|s| s.to_string_lossy().to_string()) else {
        return false;
    };
    if name.starts_with('.') {
        return false;
    }
    if path.is_dir() && SKIP_DIRS.contains(&name.as_str()) {
        return false;
    }
    true
}

pub fn is_text_candidate(path: &Path) -> bool {
    let Some(ext) = path.extension().map(|e| e.to_string_lossy().to_lowercase()) else {
        return false;
    };
    TEXT_EXTENSIONS.contains(&ext.as_str())
}

/// 在目录内逐行搜索，返回最多 `max_hits` 条命中。
struct CachedFile {
    mtime: Option<std::time::SystemTime>,
    len: u64,
    lines: Vec<String>,
}

/// 项目搜索的内容缓存（按 mtime + 长度失效）。
///
/// 侧栏搜索每敲一个字符都会重查整个项目；没有缓存时每个键位都要把所有文本文件
/// 重新读盘。这里把"文件 → 行"缓存起来，文件没变（mtime/len 相同）就直接复用；
/// 项目搜索选项：默认忽略大小写、子串匹配。
#[derive(Clone, Copy, Debug, Default)]
pub struct SearchOptions {
    pub case_sensitive: bool,
    pub whole_word: bool,
    pub regex: bool,
}

/// 变了才重读。`last_stats()` 返回本次查询读盘/命中缓存的文件数，供测试与 STATE 用。
#[derive(Default)]
pub struct SearchIndex {
    files: std::collections::HashMap<PathBuf, CachedFile>,
    scanned: usize,
    cached: usize,
    last_error: Option<String>,
}

impl SearchIndex {
    pub fn new() -> Self {
        Self::default()
    }

    /// (本次读盘文件数, 本次命中缓存文件数)
    pub fn last_stats(&self) -> (usize, usize) {
        (self.scanned, self.cached)
    }

    #[cfg(test)]
    pub fn search(&mut self, root: &Path, query: &str, max_hits: usize) -> Vec<SearchHit> {
        self.search_with(root, query, max_hits, SearchOptions::default())
    }

    pub fn search_with(
        &mut self,
        root: &Path,
        query: &str,
        max_hits: usize,
        options: SearchOptions,
    ) -> Vec<SearchHit> {
        self.scanned = 0;
        self.cached = 0;
        self.last_error = None;
        let mut hits = Vec::new();
        if query.is_empty() {
            return hits;
        }
        let regex = if options.regex {
            match regex::RegexBuilder::new(query)
                .case_insensitive(!options.case_sensitive)
                .build()
            {
                Ok(regex) => Some(regex),
                Err(err) => {
                    self.last_error = Some(format!("正则无效：{err}"));
                    return hits;
                }
            }
        } else {
            None
        };
        let mut seen = std::collections::HashSet::new();
        self.search_dir(
            root,
            query,
            max_hits,
            options,
            regex.as_ref(),
            &mut hits,
            &mut seen,
        );
        self.files.retain(|path, _| seen.contains(path));
        hits
    }

    pub fn last_error(&self) -> Option<&str> {
        self.last_error.as_deref()
    }

    fn search_dir(
        &mut self,
        dir: &Path,
        query: &str,
        max_hits: usize,
        options: SearchOptions,
        regex: Option<&regex::Regex>,
        hits: &mut Vec<SearchHit>,
        seen: &mut std::collections::HashSet<PathBuf>,
    ) {
        if hits.len() >= max_hits {
            return;
        }
        let Ok(read_dir) = std::fs::read_dir(dir) else {
            return;
        };
        let mut items: Vec<_> = read_dir
            .filter_map(|entry| entry.ok())
            .filter(|entry| {
                let is_symlink = entry.file_type().map(|t| t.is_symlink()).unwrap_or(false);
                !is_symlink && should_show(&entry.path())
            })
            .collect();
        items.sort_by(|a, b| a.file_name().to_string_lossy().cmp(&b.file_name().to_string_lossy()));

        for item in items {
            if hits.len() >= max_hits {
                return;
            }
            let path = item.path();
            if path.is_dir() {
                self.search_dir(&path, query, max_hits, options, regex, hits, seen);
                continue;
            }
            if !is_text_candidate(&path) {
                continue;
            }
            let Ok(meta) = std::fs::metadata(&path) else {
                continue;
            };
            if meta.len() > MAX_SEARCH_FILE_BYTES {
                continue;
            }
            seen.insert(path.clone());
            let remaining = max_hits - hits.len();
            hits.extend(self.search_file(&path, query, remaining, meta, options, regex));
        }
    }

    fn search_file(
        &mut self,
        path: &Path,
        query: &str,
        limit: usize,
        meta: std::fs::Metadata,
        options: SearchOptions,
        regex: Option<&regex::Regex>,
    ) -> Vec<SearchHit> {
        let mtime = meta.modified().ok();
        let len = meta.len();
        let fresh = self
            .files
            .get(path)
            .map(|cached| cached.mtime == mtime && cached.len == len)
            .unwrap_or(false);
        if fresh {
            self.cached += 1;
        } else {
            let Ok(content) = std::fs::read_to_string(path) else {
                return Vec::new();
            };
            self.scanned += 1;
            let lines = content.lines().map(str::to_string).collect();
            self.files.insert(
                path.to_path_buf(),
                CachedFile {
                    mtime,
                    len,
                    lines,
                },
            );
        }
        let Some(cached) = self.files.get(path) else {
            return Vec::new();
        };
        let mut hits = Vec::new();
        for (index, line) in cached.lines.iter().enumerate() {
            let found = if let Some(re) = regex {
                re.find(line).and_then(|matched| {
                    if options.whole_word {
                        let before = line[..matched.start()].chars().next_back();
                        let after = line[matched.end()..].chars().next();
                        if before.map(is_word_char).unwrap_or(false)
                            || after.map(is_word_char).unwrap_or(false)
                        {
                            return None;
                        }
                    }
                    Some(matched.start())
                })
            } else {
                find_match(line, query, options)
            };
            if let Some(byte) = found {
                let col = line[..byte].chars().count();
                let before = index
                    .checked_sub(1)
                    .and_then(|i| cached.lines.get(i))
                    .map(|text| truncate(text.trim(), 120));
                let after = cached
                    .lines
                    .get(index + 1)
                    .map(|text| truncate(text.trim(), 120));
                hits.push(SearchHit {
                    path: path.to_path_buf(),
                    line: index + 1,
                    col,
                    text: truncate(line.trim(), 120),
                    before,
                    after,
                });
                if hits.len() >= limit {
                    break;
                }
            }
        }
        hits
    }
}

fn is_word_char(ch: char) -> bool {
    ch.is_alphanumeric() || ch == '_'
}

/// 在行内找第一个满足选项的匹配；返回字节下标（用于算列）。
fn find_match(line: &str, query: &str, options: SearchOptions) -> Option<usize> {
    if options.case_sensitive && !options.whole_word {
        return line.find(query);
    }
    let haystack = if options.case_sensitive {
        line.to_string()
    } else {
        line.to_lowercase()
    };
    let needle = if options.case_sensitive {
        query.to_string()
    } else {
        query.to_lowercase()
    };
    if needle.is_empty() {
        return Some(0);
    }
    let mut start = 0;
    while start <= haystack.len() {
        let offset = haystack[start..].find(&needle)?;
        let byte = start + offset;
        let end = byte + needle.len();
        let boundary_ok = if options.whole_word {
            let before = line[..byte].chars().next_back();
            let after = line[end..].chars().next();
            !before.map(is_word_char).unwrap_or(false) && !after.map(is_word_char).unwrap_or(false)
        } else {
            true
        };
        if boundary_ok {
            return Some(byte);
        }
        start = byte + needle.len().max(1);
    }
    None
}

/// 在目录内逐行搜索，返回最多 `max_hits` 条命中（一次性索引，仅供测试用）。
#[cfg(test)]
pub fn search_project(root: &Path, query: &str, max_hits: usize) -> Vec<SearchHit> {
    SearchIndex::new().search(root, query, max_hits)
}

/// 新建一个空文件（名字冲突时自动加后缀），返回实际路径。
pub fn create_file(parent: &Path, stem: &str, extension: &str) -> std::io::Result<PathBuf> {
    let path = unique_path(parent, stem, extension);
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)?;
    Ok(path)
}

/// 新建目录（名字冲突时自动加后缀），返回实际路径。
pub fn create_dir(parent: &Path, stem: &str) -> std::io::Result<PathBuf> {
    let path = unique_path(parent, stem, "");
    std::fs::create_dir(&path)?;
    Ok(path)
}

fn unique_path(parent: &Path, stem: &str, extension: &str) -> PathBuf {
    let suffix = if extension.is_empty() {
        String::new()
    } else {
        format!(".{extension}")
    };
    let mut candidate = parent.join(format!("{stem}{suffix}"));
    let mut index = 2usize;
    while candidate.exists() {
        candidate = parent.join(format!("{stem}-{index}{suffix}"));
        index += 1;
    }
    candidate
}

fn truncate(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        text.to_string()
    } else {
        text.chars().take(max_chars).collect::<String>() + "…"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    struct TempTree {
        root: PathBuf,
    }

    impl TempTree {
        fn new(tag: &str) -> Self {
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let root = std::env::temp_dir().join(format!(
                "mynova_tree_{}_{}_{}",
                tag,
                std::process::id(),
                nanos
            ));
            fs::create_dir_all(&root).unwrap();
            Self { root }
        }
    }

    impl Drop for TempTree {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }

    #[test]
    fn scan_lists_dir_before_files() {
        let tree = TempTree::new("order");
        fs::write(tree.root.join("b.py"), "x").unwrap();
        fs::create_dir(tree.root.join("sub")).unwrap();

        let rows = scan_tree(&tree.root, &HashSet::new(), 100);
        assert_eq!(rows[0].name, "sub");
        assert!(rows[0].is_dir);
        assert_eq!(rows[1].name, "b.py");
        assert!(!rows[1].is_dir);
    }

    #[test]
    fn collapsed_dir_hides_children() {
        let tree = TempTree::new("collapse");
        let sub = tree.root.join("pkg");
        fs::create_dir(&sub).unwrap();
        fs::write(sub.join("a.py"), "x").unwrap();

        let collapsed = scan_tree(&tree.root, &HashSet::new(), 100);
        assert_eq!(collapsed.len(), 1);
        assert_eq!(collapsed[0].name, "pkg");
        assert!(!collapsed[0].expanded);

        let mut expanded = HashSet::new();
        expanded.insert(sub.clone());
        let opened = scan_tree(&tree.root, &expanded, 100);
        assert_eq!(opened.len(), 2);
        assert_eq!(opened[1].name, "a.py");
        assert_eq!(opened[1].depth, 1);
    }

    #[test]
    fn hidden_and_noise_dirs_are_skipped() {
        let tree = TempTree::new("skip");
        fs::create_dir(tree.root.join(".git")).unwrap();
        fs::create_dir(tree.root.join("target")).unwrap();
        fs::create_dir(tree.root.join("src")).unwrap();
        fs::write(tree.root.join(".secret"), "x").unwrap();
        fs::write(tree.root.join("src").join("main.py"), "x").unwrap();

        let rows = scan_tree(&tree.root, &HashSet::new(), 100);
        let names: Vec<&str> = rows.iter().map(|row| row.name.as_str()).collect();
        assert_eq!(names, vec!["src"]);
    }

    #[test]
    fn scan_respects_entry_limit() {
        let tree = TempTree::new("limit");
        for index in 0..10 {
            fs::write(tree.root.join(format!("f{index}.py")), "x").unwrap();
        }
        let rows = scan_tree(&tree.root, &HashSet::new(), 3);
        assert_eq!(rows.len(), 3);
    }

    #[test]
    fn search_reports_line_and_text() {
        let tree = TempTree::new("search");
        let content = "def a():\n    pass\n\ndef b():\n    return 1\n";
        fs::write(tree.root.join("m.py"), content).unwrap();
        fs::write(tree.root.join("ignore.bin"), "def\n").unwrap();

        let hits = search_project(&tree.root, "def ", 10);
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0].path.file_name().unwrap(), "m.py");
        assert_eq!(hits[0].line, 1);
        assert_eq!(hits[0].col, 0);
        assert_eq!(hits[1].line, 4);
    }

    #[test]
    fn search_options_case_and_whole_word() {
        let tree = TempTree::new("search-options");
        fs::write(
            tree.root.join("m.py"),
            "Def compute():\norder = 1\norderly = 2\n",
        )
        .unwrap();
        let mut index = SearchIndex::new();

        // 默认忽略大小写。
        let hits = index.search_with(&tree.root, "def", 10, SearchOptions::default());
        assert_eq!(hits.len(), 1);

        // 区分大小写时 `def` 不命中 `Def`。
        let ops = SearchOptions {
            case_sensitive: true,
            whole_word: false,
            regex: false,
        };
        assert!(index.search_with(&tree.root, "def", 10, ops).is_empty());

        // 正则 + 上下文：`^ord\w+` 命中 order/orderly 两行，带前后文。
        let ops = SearchOptions {
            case_sensitive: false,
            whole_word: false,
            regex: true,
        };
        let hits = index.search_with(&tree.root, r"^ord\w+", 10, ops);
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0].line, 2);
        assert_eq!(hits[0].before.as_deref(), Some("Def compute():"));
        assert_eq!(hits[0].after.as_deref(), Some("orderly = 2"));

        // 非法正则：返回空并记录错误。
        let hits = index.search_with(&tree.root, "(", 10, ops);
        assert!(hits.is_empty());
        assert!(index.last_error().is_some());

        // 命中上限。
        let hits = index.search_with(&tree.root, "e", 1, SearchOptions::default());
        assert_eq!(hits.len(), 1);

        // 全词匹配只命中 `order` 行，不含 `orderly`。
        let ops = SearchOptions {
            case_sensitive: false,
            whole_word: true,
            regex: false,
        };
        let hits = index.search_with(&tree.root, "order", 10, ops);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].line, 2);
    }

    #[test]
    fn search_skips_non_text_files() {
        let tree = TempTree::new("binary");
        fs::write(tree.root.join("data.bin"), "hello\n").unwrap();
        let hits = search_project(&tree.root, "hello", 10);
        assert!(hits.is_empty());
    }

    #[test]
    fn search_handles_chinese_queries() {
        let tree = TempTree::new("chinese");
        fs::write(tree.root.join("note.md"), "第一行\n中文搜索命中\n").unwrap();
        let hits = search_project(&tree.root, "中文搜索", 10);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].line, 2);
        assert_eq!(hits[0].col, 0);
    }

    #[test]
    fn search_index_reuses_file_cache_across_queries() {
        let tree = TempTree::new("index-cache");
        fs::write(tree.root.join("a.py"), "def a():\n    pass\n").unwrap();
        fs::write(tree.root.join("b.py"), "def b():\n    pass\n").unwrap();
        let mut index = SearchIndex::new();
        let first = index.search(&tree.root, "def", 10);
        assert_eq!(first.len(), 2);
        assert_eq!(index.last_stats(), (2, 0), "第一次应读盘 2 个文件");
        let second = index.search(&tree.root, "pass", 10);
        assert_eq!(second.len(), 2);
        assert_eq!(index.last_stats(), (0, 2), "第二次应全部命中缓存");
    }

    #[test]
    fn search_index_invalidates_when_file_changes() {
        let tree = TempTree::new("index-invalidate");
        let path = tree.root.join("a.py");
        fs::write(&path, "alpha\n").unwrap();
        let mut index = SearchIndex::new();
        assert_eq!(index.search(&tree.root, "alpha", 10).len(), 1);
        std::thread::sleep(std::time::Duration::from_millis(30));
        fs::write(&path, "beta\n").unwrap();
        assert_eq!(index.search(&tree.root, "alpha", 10).len(), 0, "改文件后旧命中必须消失");
        assert_eq!(index.last_stats(), (1, 0), "mtime 变了应重读一次");
        assert_eq!(index.search(&tree.root, "beta", 10).len(), 1);
        assert_eq!(index.last_stats(), (0, 1));
    }

    #[test]
    fn create_file_and_dir_avoid_name_collisions() {
        let tree = TempTree::new("create");
        let first = create_file(&tree.root, "untitled", "txt").unwrap();
        let second = create_file(&tree.root, "untitled", "txt").unwrap();
        assert_ne!(first, second);
        assert!(first.exists() && second.exists());
        assert_eq!(first.file_name().unwrap(), "untitled.txt");
        assert_eq!(second.file_name().unwrap(), "untitled-2.txt");
        let folder = create_dir(&tree.root, "新建文件夹").unwrap();
        let folder2 = create_dir(&tree.root, "新建文件夹").unwrap();
        assert!(folder.is_dir() && folder2.is_dir());
        assert_ne!(folder, folder2);
    }

    #[test]
    fn text_candidate_by_extension() {
        assert!(is_text_candidate(Path::new("a.py")));
        assert!(is_text_candidate(Path::new("A.PY")));
        assert!(!is_text_candidate(Path::new("a.bin")));
        assert!(!is_text_candidate(Path::new("Makefile")));
    }
}
