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
pub fn search_project(root: &Path, query: &str, max_hits: usize) -> Vec<SearchHit> {
    let mut hits = Vec::new();
    if query.is_empty() {
        return hits;
    }
    search_dir(root, query, max_hits, &mut hits);
    hits
}

fn search_dir(dir: &Path, query: &str, max_hits: usize, hits: &mut Vec<SearchHit>) {
    if hits.len() >= max_hits {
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
    items.sort_by(|a, b| a.file_name().to_string_lossy().cmp(&b.file_name().to_string_lossy()));

    for item in items {
        if hits.len() >= max_hits {
            return;
        }
        let path = item.path();
        if path.is_dir() {
            search_dir(&path, query, max_hits, hits);
            continue;
        }
        if !is_text_candidate(&path) {
            continue;
        }
        if std::fs::metadata(&path).map(|m| m.len()).unwrap_or(u64::MAX) > MAX_SEARCH_FILE_BYTES {
            continue;
        }
        let Ok(content) = std::fs::read_to_string(&path) else {
            continue;
        };
        for (index, line) in content.lines().enumerate() {
            if line.contains(query) {
                let byte = line.find(query).unwrap_or(0);
                let col = line[..byte].chars().count();
                hits.push(SearchHit {
                    path: path.clone(),
                    line: index + 1,
                    col,
                    text: truncate(line.trim(), 120),
                });
                if hits.len() >= max_hits {
                    return;
                }
            }
        }
    }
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
    fn text_candidate_by_extension() {
        assert!(is_text_candidate(Path::new("a.py")));
        assert!(is_text_candidate(Path::new("A.PY")));
        assert!(!is_text_candidate(Path::new("a.bin")));
        assert!(!is_text_candidate(Path::new("Makefile")));
    }
}
