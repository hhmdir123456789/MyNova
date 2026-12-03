//! 行级 diff（LCS 动态规划）。
//!
//! 仅用于中小文件与 UI 预览：O(n*m) 内存/时间，大文件后续换 Myers/分块。
//! 位置是"行"，不是字符下标。

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiffKind {
    Equal,
    Insert,
    Delete,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiffLine {
    pub kind: DiffKind,
    pub text: String,
}

pub fn diff_lines(old: &str, new: &str) -> Vec<DiffLine> {
    let a: Vec<&str> = old.lines().collect();
    let b: Vec<&str> = new.lines().collect();
    let (n, m) = (a.len(), b.len());

    let mut dp = vec![vec![0usize; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            dp[i][j] = if a[i] == b[j] {
                dp[i + 1][j + 1] + 1
            } else {
                dp[i + 1][j].max(dp[i][j + 1])
            };
        }
    }

    let mut out = Vec::new();
    let (mut i, mut j) = (0usize, 0usize);
    while i < n && j < m {
        if a[i] == b[j] {
            out.push(DiffLine {
                kind: DiffKind::Equal,
                text: a[i].to_string(),
            });
            i += 1;
            j += 1;
        } else if dp[i + 1][j] >= dp[i][j + 1] {
            out.push(DiffLine {
                kind: DiffKind::Delete,
                text: a[i].to_string(),
            });
            i += 1;
        } else {
            out.push(DiffLine {
                kind: DiffKind::Insert,
                text: b[j].to_string(),
            });
            j += 1;
        }
    }
    while i < n {
        out.push(DiffLine {
            kind: DiffKind::Delete,
            text: a[i].to_string(),
        });
        i += 1;
    }
    while j < m {
        out.push(DiffLine {
            kind: DiffKind::Insert,
            text: b[j].to_string(),
        });
        j += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(lines: &[DiffLine]) -> Vec<DiffKind> {
        lines.iter().map(|line| line.kind).collect()
    }

    #[test]
    fn equal_text_has_only_equal() {
        let lines = diff_lines("a\nb\n", "a\nb\n");
        assert_eq!(kinds(&lines), vec![DiffKind::Equal, DiffKind::Equal]);
    }

    #[test]
    fn insert_line() {
        let lines = diff_lines("a\nb\n", "a\nx\nb\n");
        assert_eq!(
            kinds(&lines),
            vec![DiffKind::Equal, DiffKind::Insert, DiffKind::Equal]
        );
        assert_eq!(lines[1].text, "x");
    }

    #[test]
    fn delete_line() {
        let lines = diff_lines("a\nx\nb\n", "a\nb\n");
        assert_eq!(
            kinds(&lines),
            vec![DiffKind::Equal, DiffKind::Delete, DiffKind::Equal]
        );
        assert_eq!(lines[1].text, "x");
    }

    #[test]
    fn replace_line() {
        let lines = diff_lines("a\nb\n", "a\nc\n");
        assert_eq!(lines[0].kind, DiffKind::Equal);
        assert!(lines.iter().any(|line| line.kind == DiffKind::Delete && line.text == "b"));
        assert!(lines.iter().any(|line| line.kind == DiffKind::Insert && line.text == "c"));
    }

    #[test]
    fn empty_sides() {
        assert!(diff_lines("", "").is_empty());
        let added = diff_lines("", "x\n");
        assert_eq!(kinds(&added), vec![DiffKind::Insert]);
        let removed = diff_lines("x\n", "");
        assert_eq!(kinds(&removed), vec![DiffKind::Delete]);
    }

    #[test]
    fn chinese_lines() {
        let lines = diff_lines("中文\n第二行\n", "中文\n改过的行\n");
        assert_eq!(lines[0].kind, DiffKind::Equal);
        assert!(lines.iter().any(|line| line.text == "改过的行"));
    }
}
