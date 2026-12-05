//! Notebook 输出 sidecar：执行结果写到 `<doc_dir>/.mynova/notebook/<stem>/outputs.json`，
//! 源文件（`.py` / `.ipynb`）保持干净，分享时再导出内嵌输出的 `.ipynb`。

use std::path::{Path, PathBuf};

/// sidecar 路径（不创建目录）。
pub fn sidecar_path(doc: &Path) -> PathBuf {
    let stem = doc
        .file_stem()
        .map(|value| value.to_string_lossy().to_string())
        .unwrap_or_else(|| "notebook".to_string());
    doc.parent()
        .unwrap_or_else(|| Path::new("."))
        .join(".mynova")
        .join("notebook")
        .join(stem)
        .join("outputs.json")
}

/// 把文本输出写入 sidecar，返回实际路径。
pub fn write_sidecar(doc: &Path, outputs: &[String]) -> std::io::Result<PathBuf> {
    let path = sidecar_path(doc);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let payload = serde_json::json!({
        "source": doc.to_string_lossy(),
        "outputs": outputs,
    });
    let text = serde_json::to_string_pretty(&payload)
        .map_err(|err| std::io::Error::new(std::io::ErrorKind::Other, err))?;
    std::fs::write(&path, text)?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_sidecar_under_mynova_notebook() {
        let dir = std::env::temp_dir().join(format!("mynova-sidecar-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let doc = dir.join("demo.py");
        std::fs::write(&doc, "# %%\n42\n").unwrap();

        let path = write_sidecar(&doc, &["42".to_string(), "hello".to_string()]).unwrap();
        assert!(path.starts_with(dir.join(".mynova").join("notebook").join("demo")));
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("\"42\""));
        assert!(text.contains("hello"));
        assert_eq!(sidecar_path(&doc), path);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
