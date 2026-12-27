// 底部面板组装（由 gui.rs include!，共享同一模块作用域）。

impl GuiApp {
    fn panel_view(&mut self) -> Option<PanelView> {
            if self.panel.visible {
                if self.notebook_image.is_some() && self.notebook_lines.is_none() {
                    return Some(PanelView {
                        title: "图片预览（内置）".to_string(),
                        lines: Vec::new(),
                        bg: self.theme.gutter_bg,
                        title_fg: self.theme.status_fg,
                    });
                }
                if self.problems_panel {
                    let diags = self
                        .lsp
                        .client
                        .as_ref()
                        .map(|client| client.all_diagnostics())
                        .unwrap_or_default();
                    let mut lines: Vec<PanelLine> = Vec::new();
                    if diags.is_empty() {
                        lines.push(PanelLine {
                            text: "没有诊断（LSP 未启动，或当前没有报错/警告）".to_string(),
                            color: self.theme.status_fg,
                        });
                    }
                    for (path, diag) in diags.iter().take(200) {
                        let file = path
                            .file_name()
                            .map(|name| name.to_string_lossy().to_string())
                            .unwrap_or_else(|| path.display().to_string());
                        let color = match diag.severity {
                            1 => [230, 110, 110],
                            2 => [220, 190, 90],
                            _ => [120, 170, 220],
                        };
                        lines.push(PanelLine {
                            text: format!(
                                "{}:{}:{}  {}",
                                file,
                                diag.line + 1,
                                diag.col + 1,
                                diag.message
                            ),
                            color,
                        });
                    }
                    return Some(PanelView {
                        title: format!("问题 ({})  Ctrl+Shift+M 关闭", diags.len()),
                        lines,
                        bg: self.theme.gutter_bg,
                        title_fg: self.theme.status_fg,
                    });
                }
                if let Some((old, new, full)) = &self.pending_refactor {
                    return Some(PanelView {
                        title: if *full {
                            "确认项目重命名符号".to_string()
                        } else {
                            "确认项目重命名调用".to_string()
                        },
                        lines: vec![
                            PanelLine {
                                text: format!("{old}  →  {new}"),
                                color: self.theme.fg,
                            },
                            PanelLine {
                                text: "Enter 应用（写前备份）/ Esc 取消".to_string(),
                                color: self.theme.status_fg,
                            },
                        ],
                        bg: self.theme.gutter_bg,
                        title_fg: self.theme.status_fg,
                    });
                }
                if let Some(view) = &self.agent_diff {
                    use crate::agent_diff::DiffKind;
                    let mut lines: Vec<PanelLine> = vec![PanelLine {
                        text: format!(
                            "{}  hunk {}/{}  已接受 {}/{}  A 切换  Shift+A/R 全部  Enter 应用",
                            view.path,
                            view.selected + 1,
                            view.diff.hunks.len(),
                            view.diff.hunks.iter().filter(|hunk| hunk.accepted).count(),
                            view.diff.hunks.len()
                        ),
                        color: self.theme.status_fg,
                    }];
                    let first = view
                        .diff
                        .lines
                        .iter()
                        .position(|line| line.hunk == Some(view.selected))
                        .unwrap_or(0);
                    let start = first.saturating_sub(2);
                    let mut current_hunk: Option<usize> = None;
                    for line in view.diff.lines.iter().skip(start).take(24) {
                        if let Some(hunk) = line.hunk {
                            if current_hunk != Some(hunk) {
                                current_hunk = Some(hunk);
                                let accepted = view
                                    .diff
                                    .hunks
                                    .get(hunk)
                                    .map(|item| item.accepted)
                                    .unwrap_or(false);
                                lines.push(PanelLine {
                                    text: format!(
                                        "── hunk {} {}",
                                        hunk + 1,
                                        if accepted { "[接受]" } else { "[拒绝]" }
                                    ),
                                    color: if hunk == view.selected {
                                        [230, 190, 90]
                                    } else {
                                        self.theme.status_fg
                                    },
                                });
                            }
                        }
                        let (prefix, color) = match line.kind {
                            DiffKind::Delete => ("- ", [225, 105, 105]),
                            DiffKind::Add => ("+ ", [115, 200, 135]),
                            DiffKind::Same => ("  ", self.theme.fg),
                        };
                        lines.push(PanelLine {
                            text: format!("{prefix}{}", line.text),
                            color,
                        });
                    }
                    return Some(PanelView {
                        title: format!("AI Diff · {}", view.path),
                        lines,
                        bg: self.theme.gutter_bg,
                        title_fg: self.theme.status_fg,
                    });
                }
                if self.agent_panel {
                    let mut lines: Vec<PanelLine> = vec![PanelLine {
                        text: "↑/↓ 选择  Enter 批准并落盘  Esc 关闭".to_string(),
                        color: self.theme.status_fg,
                    }];
                    for (name, role, status, task) in &self.agent_registry {
                        lines.push(PanelLine {
                            text: format!("● {name} [{role}] {status}  {task}"),
                            color: if status == "busy" {
                                [220, 190, 90]
                            } else {
                                [120, 190, 140]
                            },
                        });
                    }
                    if !self.agent_registry.is_empty() {
                        lines.push(PanelLine {
                            text: "待批准提案：".to_string(),
                            color: self.theme.status_fg,
                        });
                    }
                    if self.agent_proposals.is_empty() {
                        lines.push(PanelLine {
                            text: "没有待批准的 AI 提案".to_string(),
                            color: self.theme.status_fg,
                        });
                    }
                    for (index, proposal) in self.agent_proposals.iter().enumerate() {
                        let marker = if index == self.agent_selected { ">" } else { " " };
                        let reason = if proposal.reason.is_empty() {
                            String::new()
                        } else {
                            format!("  — {}", proposal.reason)
                        };
                        lines.push(PanelLine {
                            text: format!(
                                "{marker} {}  ({} 字节){reason}",
                                proposal.path,
                                proposal.content.len()
                            ),
                            color: if index == self.agent_selected {
                                self.theme.fg
                            } else {
                                self.theme.status_fg
                            },
                        });
                    }
                    return Some(PanelView {
                        title: format!(
                            "Agent 看板 · 提案 ({})",
                            self.agent_proposals.len()
                        ),
                        lines,
                        bg: self.theme.gutter_bg,
                        title_fg: self.theme.status_fg,
                    });
                }
                if self.debug.timeline {
                    let mut lines: Vec<PanelLine> = vec![PanelLine {
                        text: "调试时间轴（最近 50 个暂停快照；↑/↓ 选择，Esc 关闭）".to_string(),
                        color: self.theme.status_fg,
                    }];
                    if self.debug.snapshots.is_empty() {
                        lines.push(PanelLine {
                            text: "还没有快照：启动调试并单步后出现".to_string(),
                            color: self.theme.status_fg,
                        });
                    }
                    for (index, snapshot) in self.debug.snapshots.iter().enumerate() {
                        let marker = if index == self.debug.snapshot_selected {
                            ">"
                        } else {
                            " "
                        };
                        let vars: String = snapshot
                            .variables
                            .iter()
                            .take(4)
                            .cloned()
                            .collect::<Vec<_>>()
                            .join(" | ");
                        lines.push(PanelLine {
                            text: format!(
                                "{marker} #{:<2} {}:{}  {vars}{}",
                                snapshot.seq,
                                snapshot.file
                                    .rsplit(['/', '\\'])
                                    .next()
                                    .unwrap_or(&snapshot.file),
                                snapshot.line,
                                if snapshot.exception { "  [异常]" } else { "" }
                            ),
                            color: if snapshot.exception {
                                [230, 110, 110]
                            } else {
                                self.theme.fg
                            },
                        });
                    }
                    return Some(PanelView {
                        title: format!("调试时间轴 ({})", self.debug.snapshots.len()),
                        lines,
                        bg: self.theme.gutter_bg,
                        title_fg: self.theme.status_fg,
                    });
                }
                if self.debug.active {
                    let mut lines: Vec<PanelLine> = Vec::new();
                    lines.push(PanelLine {
                        text: format!("状态：{}", self.debug.status),
                        color: self.theme.fg,
                    });
                    if let Some(path) = self.editor.file_path.as_ref() {
                        let file = path
                            .file_name()
                            .map(|name| name.to_string_lossy().to_string())
                            .unwrap_or_default();
                        for line in self.debug.breakpoints.lines_for(path).into_iter().take(6) {
                            let condition = self
                                .debug
                                .breakpoints
                                .condition_for(path, line)
                                .map(|value| format!("  if {value}"))
                                .unwrap_or_default();
                            lines.push(PanelLine {
                                text: format!("● {file}:{line}{condition}"),
                                color: [220, 120, 120],
                            });
                        }
                    }
                    if let Some(result) = &self.eval_result {
                        lines.push(PanelLine {
                            text: format!("求值：{result}"),
                            color: [120, 200, 160],
                        });
                    }
                    for frame in self.debug.frames.iter().take(6) {
                        lines.push(PanelLine {
                            text: format!("  {}  {}", frame.location(), frame.name),
                            color: [120, 170, 230],
                        });
                    }
                    for (id, name) in self.debug.threads.iter().take(4) {
                        let marker = if Some(*id) == self.debug.thread_id {
                            "▸"
                        } else {
                            " "
                        };
                        lines.push(PanelLine {
                            text: format!("{marker}线程：{name} ({id})"),
                            color: if Some(*id) == self.debug.thread_id {
                                [235, 200, 120]
                            } else {
                                [190, 170, 220]
                            },
                        });
                    }
                    for variable in self.debug.variables.iter().take(8) {
                        lines.push(PanelLine {
                            text: format!("  {variable}"),
                            color: [200, 200, 160],
                        });
                    }
                    for line in self.debug.output.iter().rev().take(6) {
                        lines.push(PanelLine {
                            text: format!("  {line}"),
                            color: [160, 160, 160],
                        });
                    }
                    Some(PanelView {
                        title: "调试（DAP）  F9 断点 · debug continue/step/stop".to_string(),
                        lines,
                        bg: self.theme.gutter_bg,
                        title_fg: self.theme.status_fg,
                    })
                } else if let Some(lines) = &self.wasm_lines {
                    let mut panel_lines = Vec::new();
                    for (index, text) in lines.iter().enumerate() {
                        let color = if index == 1 {
                            [200, 200, 160]
                        } else {
                            [150, 200, 150]
                        };
                        panel_lines.push(PanelLine {
                            text: format!("  {text}"),
                            color,
                        });
                    }
                    Some(PanelView {
                        title: "WASM 沙箱（fuel 上限 · 无 WASI · 只暴露 mynova.log）".to_string(),
                        lines: panel_lines,
                        bg: self.theme.gutter_bg,
                        title_fg: self.theme.status_fg,
                    })
                } else if let Some(lines) = &self.notebook_lines {
                    let mut panel_lines = Vec::new();
                    for text in lines {
                        panel_lines.push(PanelLine {
                            text: format!("  {text}"),
                            color: [170, 200, 230],
                        });
                    }
                    Some(PanelView {
                        title: if self.notebook_image.is_some() {
                            "图片预览（PNG）".to_string()
                        } else {
                            "Notebook（nbformat 4 · Python 内核）".to_string()
                        },
                        lines: panel_lines,
                        bg: self.theme.gutter_bg,
                        title_fg: self.theme.status_fg,
                    })
                } else if let Some(lines) = &self.remote_lines {
                    let mut panel_lines = Vec::new();
                    for text in lines {
                        panel_lines.push(PanelLine {
                            text: format!("  {text}"),
                            color: [180, 210, 180],
                        });
                    }
                    Some(PanelView {
                        title: "SSH（系统 OpenSSH 客户端）".to_string(),
                        lines: panel_lines,
                        bg: self.theme.gutter_bg,
                        title_fg: self.theme.status_fg,
                    })
                } else if self.show_outline {
                    let mut lines: Vec<PanelLine> = self
                        .outline_items
                        .iter()
                        .enumerate()
                        .map(|(index, item)| {
                            let marker = if index == self.outline_selected { ">" } else { " " };
                            let kind = match item.kind {
                                mynova_core::OutlineKind::Function => "def",
                                mynova_core::OutlineKind::Class => "class",
                            };
                            PanelLine {
                                text: format!("{marker} {kind} {}  (行 {})", item.name, item.line + 1),
                                color: if index == self.outline_selected {
                                    self.theme.selection
                                } else {
                                    self.theme.fg
                                },
                            }
                        })
                        .collect();
                    if lines.is_empty() {
                        lines.push(PanelLine {
                            text: "没有可显示的大纲".to_string(),
                            color: self.theme.fg,
                        });
                    }
                    Some(PanelView {
                        title: format!(
                            "大纲 ({})  ↑↓ 选择  Enter 跳转  Esc 关闭",
                            self.outline_items.len()
                        ),
                        lines,
                        bg: self.theme.gutter_bg,
                        title_fg: self.theme.status_fg,
                    })
                } else if self.show_conflicts {
                    let mut lines: Vec<PanelLine> = self
                        .conflict_hunks
                        .iter()
                        .enumerate()
                        .map(|(index, hunk)| {
                            let selected = index == self.conflict_index;
                            let state = match self.conflict_choices.get(index).copied().flatten() {
                                Some(mynova_core::ConflictChoice::Ours) => "ours",
                                Some(mynova_core::ConflictChoice::Theirs) => "theirs",
                                Some(mynova_core::ConflictChoice::Both) => "both",
                                None => "待解决",
                            };
                            let trunc = |text: String| {
                                if text.chars().count() > 36 {
                                    format!("{}…", text.chars().take(36).collect::<String>())
                                } else {
                                    text
                                }
                            };
                            PanelLine {
                                text: format!(
                                    "{} #{} [{}] ours: {} | theirs: {}",
                                    if selected { ">" } else { " " },
                                    index + 1,
                                    state,
                                    trunc(hunk.ours.join(" / ")),
                                    trunc(hunk.theirs.join(" / "))
                                ),
                                color: if selected {
                                    self.theme.selection
                                } else {
                                    self.theme.fg
                                },
                            }
                        })
                        .collect();
                    if lines.is_empty() {
                        lines.push(PanelLine {
                            text: "没有冲突".to_string(),
                            color: self.theme.fg,
                        });
                    }
                    Some(PanelView {
                        title: format!(
                            "冲突块 ({})  o=ours t=theirs b=both  ↑↓ 切换  Esc 关闭",
                            self.conflict_hunks.len()
                        ),
                        lines,
                        bg: self.theme.gutter_bg,
                        title_fg: self.theme.status_fg,
                    })
                } else if let Some(segments) = &self.hunk_segments {
                    let mut lines: Vec<PanelLine> = Vec::new();
                    let mut index = 0usize;
                    for segment in segments {
                        if let mynova_core::DiffSegment::Hunk { old, new } = segment {
                            let marker = if index == self.hunk_index { ">" } else { " " };
                            let state = if self
                                .hunk_choices
                                .get(index)
                                .copied()
                                .unwrap_or(true)
                            {
                                "缓冲"
                            } else {
                                "磁盘"
                            };
                            lines.push(PanelLine {
                                text: format!(
                                    "{marker} #{}  旧 {} 行 / 新 {} 行  当前:{}",
                                    index + 1,
                                    old.len(),
                                    new.len(),
                                    state
                                ),
                                color: if index == self.hunk_index {
                                    self.theme.selection
                                } else {
                                    self.theme.fg
                                },
                            });
                            if index == self.hunk_index {
                                let preview = |items: &[String]| {
                                    let joined = items.join(" ⏎ ");
                                    if joined.chars().count() > 64 {
                                        format!("{}…", joined.chars().take(64).collect::<String>())
                                    } else {
                                        joined
                                    }
                                };
                                if !old.is_empty() {
                                    lines.push(PanelLine {
                                        text: format!("      - {}", preview(old)),
                                        color: [220, 100, 100],
                                    });
                                }
                                if !new.is_empty() {
                                    lines.push(PanelLine {
                                        text: format!("      + {}", preview(new)),
                                        color: [90, 200, 120],
                                    });
                                }
                            }
                            index += 1;
                        }
                    }
                    Some(PanelView {
                        title: format!(
                            "逐块对比 ({})  a=磁盘 b=缓冲  ↑↓  Enter 应用  ←/→ 全部  Esc 关闭",
                            self.hunk_choices.len()
                        ),
                        lines,
                        bg: self.theme.gutter_bg,
                        title_fg: self.theme.status_fg,
                    })
                } else if self.show_exports {
                    let lines: Vec<PanelLine> = if self.export_files.is_empty() {
                        vec![PanelLine {
                            text: "（导出目录为空：先执行「导出方案」或「导出运行记录」）".to_string(),
                            color: self.theme.fg,
                        }]
                    } else {
                        self.export_files
                            .iter()
                            .map(|name| PanelLine {
                                text: name.clone(),
                                color: [120, 170, 230],
                            })
                            .collect()
                    };
                    Some(PanelView {
                        title: format!("导出目录 ({})  Esc 关闭", self.export_files.len()),
                        lines,
                        bg: self.theme.gutter_bg,
                        title_fg: self.theme.status_fg,
                    })
                } else if let Some(diff) = &self.diff_lines {
                    Some(PanelView {
                        title: "与磁盘比较  ← 接受磁盘版本 / → 保留编辑器版本 / Esc 关闭".to_string(),
                        lines: diff.clone(),
                        bg: self.theme.gutter_bg,
                        title_fg: self.theme.status_fg,
                    })
                } else if self.show_schemes {
                    let selected = self.schemes.get(self.scheme_selected);
                    if self.scheme_detail {
                        let (title, lines) = match selected {
                            Some(scheme) => {
                                let acceptance = if scheme.acceptance.is_empty() {
                                    "（无）".to_string()
                                } else {
                                    scheme.acceptance.join("; ")
                                };
                                let files = if scheme.files.is_empty() {
                                    "（无）".to_string()
                                } else {
                                    scheme.files.join("; ")
                                };
                                let recent = self
                                    .sidebar
                                    .root
                                    .as_ref()
                                    .map(|root| {
                                        crate::run::load_all(root)
                                            .into_iter()
                                            .filter(|run| run.scheme_id == scheme.id)
                                            .take(3)
                                            .map(|run| format!("{} {}", run.id, run.output))
                                            .collect::<Vec<_>>()
                                    })
                                    .unwrap_or_default();
                                (
                                    format!("方案详情  {}  Esc 返回列表", scheme.id),
                                    vec![
                                        PanelLine {
                                            text: format!("id: {}", scheme.id),
                                            color: self.theme.fg,
                                        },
                                        PanelLine {
                                            text: format!("title: {}", scheme.title),
                                            color: self.theme.fg,
                                        },
                                        PanelLine {
                                            text: format!("status: {}", scheme.status.as_str()),
                                            color: self.theme.fg,
                                        },
                                        PanelLine {
                                            text: format!("goal: {}", scheme.goal),
                                            color: [120, 200, 255],
                                        },
                                        PanelLine {
                                            text: format!("acceptance: {acceptance}"),
                                            color: self.theme.fg,
                                        },
                                        PanelLine {
                                            text: format!("files: {files}"),
                                            color: self.theme.fg,
                                        },
                                        PanelLine {
                                            text: format!("updated: {}", scheme.updated_at),
                                            color: self.theme.fg,
                                        },
                                        PanelLine {
                                            text: format!(
                                                "recent runs: {}",
                                                if recent.is_empty() {
                                                    "（无）".to_string()
                                                } else {
                                                    recent.join(" | ")
                                                }
                                            ),
                                            color: [90, 200, 120],
                                        },
                                    ],
                                )
                            }
                            None => (
                                "方案详情".to_string(),
                                vec![PanelLine {
                                    text: "没有选中方案".to_string(),
                                    color: self.theme.fg,
                                }],
                            ),
                        };
                        Some(PanelView {
                            title,
                            lines,
                            bg: self.theme.gutter_bg,
                            title_fg: self.theme.status_fg,
                        })
                    } else {
                        let mut lines: Vec<PanelLine> = self
                            .schemes
                            .iter()
                            .enumerate()
                            .map(|(index, scheme)| {
                                let marker = if index == self.scheme_selected { ">" } else { " " };
                                PanelLine {
                                    text: format!(
                                        "{marker} [{}] {}",
                                        scheme.status.as_str(),
                                        scheme.title
                                    ),
                                    color: if index == self.scheme_selected {
                                        self.theme.selection
                                    } else {
                                        self.theme.fg
                                    },
                                }
                            })
                            .collect();
                        if lines.is_empty() {
                            lines.push(PanelLine {
                                text: "还没有方案：命令面板 → 新建方案".to_string(),
                                color: self.theme.fg,
                            });
                        }
                        Some(PanelView {
                            title: format!(
                                "方案 ({})  ↑↓ 选择  Enter 详情  Esc 关闭",
                                self.schemes.len()
                            ),
                            lines,
                            bg: self.theme.gutter_bg,
                            title_fg: self.theme.status_fg,
                        })
                    }
                } else if self.show_runs {
                    let (title, lines) = if self.run_detail {
                        match self.runs.get(self.run_selected) {
                            Some(run) => {
                                let scheme = if run.scheme_id.is_empty() {
                                    "（无）".to_string()
                                } else {
                                    run.scheme_id.clone()
                                };
                                (
                                    format!("运行详情  {}  Esc 返回列表  Enter 打开方案", run.id),
                                    vec![
                                        PanelLine {
                                            text: format!("id: {}", run.id),
                                            color: self.theme.fg,
                                        },
                                        PanelLine {
                                            text: format!("scheme: {scheme}"),
                                            color: self.theme.fg,
                                        },
                                        PanelLine {
                                            text: format!("status: {}", run.status),
                                            color: self.theme.fg,
                                        },
                                        PanelLine {
                                            text: format!("started: {}", run.started_at),
                                            color: self.theme.fg,
                                        },
                                        PanelLine {
                                            text: format!("finished: {}", run.finished_at),
                                            color: self.theme.fg,
                                        },
                                        PanelLine {
                                            text: format!(
                                                "duration: {}s",
                                                run.finished_at.saturating_sub(run.started_at)
                                            ),
                                            color: self.theme.fg,
                                        },
                                        PanelLine {
                                            text: format!("output: {}", run.output),
                                            color: [90, 200, 120],
                                        },
                                    ],
                                )
                            }
                            None => (
                                "运行详情".to_string(),
                                vec![PanelLine {
                                    text: "没有选中运行".to_string(),
                                    color: self.theme.fg,
                                }],
                            ),
                        }
                    } else {
                        let mut lines: Vec<PanelLine> = self
                            .runs
                            .iter()
                            .enumerate()
                            .map(|(index, run)| {
                                let marker = if index == self.run_selected { ">" } else { " " };
                                PanelLine {
                                    text: format!(
                                        "{marker} [{}] {}  {}",
                                        run.status, run.id, run.output
                                    ),
                                    color: if index == self.run_selected {
                                        self.theme.selection
                                    } else {
                                        self.theme.fg
                                    },
                                }
                            })
                            .collect();
                        if lines.is_empty() {
                            lines.push(PanelLine {
                                text: "还没有运行记录：先执行“与磁盘比较”".to_string(),
                                color: self.theme.fg,
                            });
                        }
                        (
                            format!(
                                "运行记录 ({})  ↑↓ 选择  Enter 详情  Esc 关闭",
                                self.runs.len()
                            ),
                            lines,
                        )
                    };
                    Some(PanelView {
                        title,
                        lines,
                        bg: self.theme.gutter_bg,
                        title_fg: self.theme.status_fg,
                    })
                } else if self.lsp.show_diagnostics {
                    let mut lines: Vec<PanelLine> = Vec::new();
                    if let Some(client) = &self.lsp.client {
                        if let Some(path) = self.editor.file_path.as_ref() {
                            for diagnostic in client.diagnostics_for(path) {
                                let (tag, color) = match diagnostic.severity {
                                    1 => ("E", [235, 90, 90]),
                                    2 => ("W", [230, 190, 80]),
                                    _ => ("I", [120, 180, 120]),
                                };
                                lines.push(PanelLine {
                                    text: format!(
                                        "{tag} 行 {}:{}  {}",
                                        diagnostic.line + 1,
                                        diagnostic.col + 1,
                                        diagnostic.message
                                    ),
                                    color,
                                });
                            }
                        }
                    }
                    if lines.is_empty() {
                        lines.push(PanelLine {
                            text: "没有诊断（或 LSP 尚未返回）".to_string(),
                            color: self.theme.fg,
                        });
                    }
                    Some(PanelView {
                        title: format!("诊断 ({})    F8 关闭", lines.len()),
                        lines,
                        bg: self.theme.gutter_bg,
                        title_fg: self.theme.status_fg,
                    })
                } else if self.terminal.active {
                    let history = self
                        .terminal
                        .history
                        .lock()
                        .map(|guard| guard.clone())
                        .unwrap_or_default();
                    let mut lines: Vec<PanelLine> = history
                        .iter()
                        .map(|line| PanelLine {
                            text: line.text.clone(),
                            color: self.line_color(line.kind),
                        })
                        .collect();
                    lines.push(PanelLine {
                        text: format!("> {}", self.terminal.input),
                        color: [120, 200, 255],
                    });
                    let mode = if let Some(pty) = &self.terminal.pty {
                        if pty.alive() {
                            format!("PTY {}", pty.shell)
                        } else {
                            format!("PTY {}（已退出）", pty.shell)
                        }
                    } else {
                        "命令面板".to_string()
                    };
                    Some(PanelView {
                        title: format!("终端（{mode}）  F6 聚焦/退出  Ctrl+` 关闭"),
                        lines,
                        bg: self.theme.gutter_bg,
                        title_fg: self.theme.status_fg,
                    })
                } else {
                    let lines = self
                        .panel
                        .output
                        .lock()
                        .map(|guard| guard.clone())
                        .unwrap_or_default();
                    Some(PanelView {
                        title: self.panel.title.clone(),
                        lines: lines
                            .iter()
                            .map(|line| PanelLine {
                                text: line.text.clone(),
                                color: self.line_color(line.kind),
                            })
                            .collect(),
                        bg: self.theme.gutter_bg,
                        title_fg: self.theme.status_fg,
                    })
                }
            } else {
                None
            }
    }
}

impl GuiApp {
    fn terminal_view(&mut self) -> Option<TerminalView> {
            if self.panel.visible
                && self.terminal.active
                && self.terminal.pty.is_some()
            {
                let pty = self.terminal.pty.as_ref().unwrap();
                let version = pty.screen_version();
                let offset = self.terminal.scroll_back;
                let shell = pty.shell.clone();
                let stale = self
                    .term_cache
                    .as_ref()
                    .map(|cache| cache.version != version || cache.offset != offset)
                    .unwrap_or(true);
                if stale {
                    let (rows, caret, start_abs, bg) = pty.snapshot(offset);
                    self.term_cache = Some(TermCache {
                        version,
                        offset,
                        rows: rows.into(),
                        caret,
                        start_abs,
                        bg,
                    });
                }
                let cache = self.term_cache.as_ref().unwrap();
                let rows = cache.rows.clone();
                let caret = cache.caret;
                let start_abs = cache.start_abs;
                let bg = cache.bg;
                let selection_view = self
                    .terminal
                    .selection
                    .and_then(|((r0, c0), (r1, c1))| {
                        let last = start_abs + rows.len().saturating_sub(1);
                        if rows.is_empty() || r1 < start_abs || r0 > last {
                            return None;
                        }
                        let v0 = r0.max(start_abs) - start_abs;
                        let v1 = r1.min(last) - start_abs;
                        let c_start = if r0 < start_abs { 0 } else { c0 };
                        let c_end = if r1 > last { usize::MAX / 2 } else { c1 };
                        Some(((v0, c_start), (v1, c_end)))
                    });
                let hint = if self.terminal.scroll_back > 0 {
                    format!(
                        "  回看 {} 行（Shift+PgDn 回到底部）",
                        self.terminal.scroll_back
                    )
                } else {
                    "  Shift+PgUp 回看".to_string()
                };
                Some(TerminalView {
                    title: format!(
                        "终端 [{}/{}]（PTY {}）{}  F6 退出焦点  Ctrl+` 关闭",
                        self.terminal_active + 1,
                        self.terminal_sessions.len() + 1,
                        shell,
                        hint
                    ),
                    rows,
                    caret,
                    selection: selection_view,
                    selection_color: self.theme.selection,
                    bg,
                    title_fg: self.theme.status_fg,
                    caret_color: self.theme.cursor,
                })
            } else {
                None
            }
    }
}

impl GuiApp {
    fn sidebar_view(&self) -> Option<SidebarView> {
            if self.sidebar.visible {
                let (view_title, view_rows, view_selected) = if self.sidebar.search_mode {
                    let title = if self.sidebar.search_query.is_empty() {
                        "搜索：键入内容".to_string()
                    } else {
                        format!(
                            "搜索: {}  ({} 命中)",
                            self.sidebar.search_query,
                            self.sidebar.search_hits.len()
                        )
                    };
                    let rows = self
                        .sidebar
                        .search_hits
                        .iter()
                        .map(|hit| SidebarRow {
                            label: format!(
                                "{}:{}  {}",
                                hit.path
                                    .file_name()
                                    .map(|name| name.to_string_lossy().to_string())
                                    .unwrap_or_default(),
                                hit.line,
                                hit.text
                            ),
                            depth: 0,
                            color: file_type_color(&hit.path),
                        })
                        .collect();
                    (title, rows, Some(self.sidebar.search_selected))
                } else if let Some(root) = &self.sidebar.root {
                    let title = root
                        .file_name()
                        .map(|name| name.to_string_lossy().to_string())
                        .unwrap_or_else(|| root.display().to_string());
                    let rows = self
                        .sidebar
                        .entries
                        .iter()
                        .map(|entry| SidebarRow {
                            label: if entry.is_dir {
                                entry.label()
                            } else {
                                format!("{}  {}", file_icon(&entry.path), entry.label())
                            },
                            depth: entry.depth,
                            color: file_type_color(&entry.path),
                        })
                        .collect();
                    (title, rows, self.sidebar.selected)
                } else {
                    (
                        "资源管理器   Ctrl+Shift+O 打开文件夹".to_string(),
                        Vec::new(),
                        None,
                    )
                };
                Some(SidebarView {
                    title: view_title,
                    rows: view_rows,
                    selected: view_selected,
                    bg: self.theme.gutter_bg,
                    fg: self.theme.fg,
                    selected_bg: self.theme.selection,
                })
            } else {
                None
            }
    }
}

impl GuiApp {
    fn build_status(&self) -> String {
        let language = if self.is_python() { "Python" } else { "Plain Text" };
            let modified = if self.is_modified { "*" } else { "" };
            let hint = if self.status_message.is_empty() {
                String::new()
            } else {
                format!("    {}", self.status_message)
            };
            let cursors = if self.editor.extra_cursors().is_empty() {
                String::new()
            } else {
                format!("    {} 光标", self.editor.extra_cursors().len() + 1)
            };
            let task = if self.acceptance_running {
                "    ⟳ 验收运行中…".to_string()
            } else if self.lsp_starting() {
                "    ⟳ LSP 启动中…".to_string()
            } else {
                String::new()
            };
            let git = self
                .git_summary
                .as_deref()
                .map(|summary| format!("    {summary}"))
                .unwrap_or_default();
            let python = self
                .python_envs
                .get(self.python_env_index)
                .map(|env| format!("  |  {}", env.label))
                .unwrap_or_default();
            let status = format!(
                "{}{}  ({language} · {} · {})   |   行 {}，列 {}   |   {} 字符{}{}{}{}{}   |   {}",
                modified,
                self.editor.file_name,
                crate::fileio::encoding_label(self.editor.encoding),
                crate::fileio::line_ending_label(self.editor.line_ending),
                self.editor.cursor.line + 1,
                self.editor.cursor.col + 1,
                self.editor.rope.len(),
                hint,
                cursors,
                task,
                git,
                python,
                self.lsp_short_status()
            );

            let status = if self.status_suffix.is_empty() {
                status
            } else {
                format!("{status}    |    {}", self.status_suffix)
            };
            let status = if self.preedit.is_empty() {
                status
            } else {
                format!("{status}    输入: {}", self.preedit)
            };
            let status = if self.external_note.is_empty() {
                status
            } else {
                format!("{status}    |    {}", self.external_note)
            };
        status
    }
}
