// 调试面板相关方法（由 gui.rs include!，共享同一模块作用域）。

impl GuiApp {
    /// F9：切换光标所在行的断点；调试中同步给适配器。
    fn breakpoint_arguments(&self, path: &std::path::Path) -> serde_json::Value {
        let lines = self.debug.breakpoints.lines_for(path);
        serde_json::json!({
            "source": { "path": path.to_string_lossy() },
            "breakpoints": lines
                .iter()
                .map(|line| {
                    let mut item = serde_json::json!({ "line": line });
                    if let Some(condition) = self.debug.breakpoints.condition_for(path, *line) {
                        item["condition"] = serde_json::json!(condition);
                    }
                    item
                })
                .collect::<Vec<_>>(),
        })
    }

    /// 调试中把当前文件断点（含条件）同步给适配器。
    fn sync_breakpoints_to_adapter(&mut self) {
        let Some(path) = self.editor.file_path.clone() else {
            return;
        };
        let args = self.breakpoint_arguments(&path);
        if let Some(client) = self.debug.client.as_mut() {
            let _ = client.request(
                "setBreakpoints",
                args,
                std::time::Duration::from_millis(800),
            );
        }
    }

    fn start_condition_input(&mut self) {
        let Some(path) = self.editor.file_path.clone() else {
            self.show_status("当前文件没有路径，无法设置条件断点");
            return;
        };
        let line = self.editor.cursor.line + 1;
        if !self.debug.breakpoints.is_set(&path, line) {
            self.debug.breakpoints.toggle(&path, line);
        }
        let current = self.debug.breakpoints.condition_for(&path, line).unwrap_or_default();
        self.condition_input = Some((line, current));
        self.show_status("条件断点：输入表达式，Enter 确认 / Esc 取消");
        self.window.request_redraw();
    }

    /// 切换当前调试线程：重新请求该线程的 stackTrace。
    fn switch_debug_thread(&mut self) {
        let Some((id, name)) = self.debug.threads.get(self.debug.thread_selected).cloned() else {
            return;
        };
        let result = match self.debug.client.as_mut() {
            Some(client) => client.request(
                "stackTrace",
                serde_json::json!({ "threadId": id }),
                std::time::Duration::from_secs(2),
            ),
            None => return,
        };
        match result {
            Ok(stack) => {
                self.debug.frames = mynova_debug::parse_stack_frames(&stack);
                self.debug.variables.clear();
                self.debug.thread_id = Some(id);
                self.debug.status = format!("已切换线程：{name} ({id})");
            }
            Err(err) => self.debug.status = format!("切换线程失败：{err}"),
        }
        self.window.request_redraw();
    }

    fn commit_eval_input(&mut self) {
        let Some(expression) = self.eval_input.take() else {
            return;
        };
        if expression.trim().is_empty() {
            self.show_status("求值表达式为空");
            return;
        }
        let Some(frame_id) = self.debug.frames.first().map(|frame| frame.id) else {
            self.show_status("先暂停到某个断点再求值");
            return;
        };
        let result = match self.debug.client.as_mut() {
            Some(client) => client.request(
                "evaluate",
                serde_json::json!({
                    "expression": expression,
                    "frameId": frame_id,
                    "context": "repl",
                }),
                std::time::Duration::from_secs(5),
            ),
            None => return,
        };
        match result {
            Ok(body) => {
                let text = body
                    .get("result")
                    .and_then(|value| value.as_str())
                    .unwrap_or("")
                    .to_string();
                self.eval_result = Some(format!("{expression} = {text}"));
                self.show_status(&format!("求值：{expression} = {text}"));
            }
            Err(err) => {
                self.eval_result = Some(format!("{expression} 求值失败：{err}"));
                self.show_status(&format!("求值失败：{err}"));
            }
        }
        self.window.request_redraw();
    }

    fn toggle_exception_filters(&mut self) {
        self.exception_filters = !self.exception_filters;
        let filters = if self.exception_filters {
            vec!["raised"]
        } else {
            Vec::new()
        };
        if let Some(client) = self.debug.client.as_mut() {
            let _ = client.request(
                "setExceptionBreakpoints",
                serde_json::json!({ "filters": filters }),
                std::time::Duration::from_millis(800),
            );
        }
        self.show_status(&format!(
            "异常过滤器（raised）：{}",
            if self.exception_filters { "开" } else { "关" }
        ));
        self.window.request_redraw();
    }

    fn commit_condition_input(&mut self) {        let Some((line, input)) = self.condition_input.take() else {
            return;
        };
        let Some(path) = self.editor.file_path.clone() else {
            return;
        };
        self.debug.breakpoints.set_condition(&path, line, &input);
        self.sync_breakpoints_to_adapter();
        if input.trim().is_empty() {
            self.show_status(&format!("已清除第 {line} 行断点条件"));
        } else {
            self.show_status(&format!("第 {line} 行断点条件：{}", input.trim()));
        }
        self.window.request_redraw();
    }

    fn toggle_breakpoint(&mut self) {
        let Some(path) = self.editor.file_path.clone() else {
            self.show_status("当前文件没有路径，无法设置断点");
            return;
        };
        let line = self.editor.cursor.line + 1;
        let added = self.debug.breakpoints.toggle(&path, line);
        self.sync_breakpoints_to_adapter();
        if added {
            self.show_status(&format!("已设置断点：第 {line} 行"));
        } else {
            self.show_status(&format!("已移除断点：第 {line} 行"));
        }
        self.window.request_redraw();
    }

    /// 启动调试会话：initialize → setBreakpoints → launch → configurationDone。
    fn start_debug(&mut self) {
        let Some(path) = self.editor.file_path.clone() else {
            self.show_status("当前文件没有路径，无法调试");
            return;
        };
        self.stop_debug(false);
        let root = path
            .parent()
            .map(|parent| parent.to_path_buf())
            .unwrap_or_else(|| std::path::PathBuf::from("."));
        let mut last_error = String::from("没有可用的调试适配器（可用 MYNOVA_DAP 指定）");
        for (program, args) in debug_adapter_candidates() {
            let mut client = match mynova_debug::DapClient::spawn(&program, &args, &root) {
                Ok(client) => client,
                Err(err) => {
                    last_error = format!("{program}: {err}");
                    continue;
                }
            };
            let initialize = client.request(
                "initialize",
                serde_json::json!({
                    "clientID": "mynova",
                    "adapterID": "python",
                    "linesStartAt1": true,
                    "columnsStartAt1": true,
                    "pathFormat": "path",
                }),
                std::time::Duration::from_secs(5),
            );
            if let Err(err) = initialize {
                last_error = format!("{program}: {err}");
                continue;
            }
            // debugpy 要求先 launch（它会延迟 response），之后 setBreakpoints 才可用；
            // 所以 launch 用 send_request 发出去不等待，顺序：initialize → launch →
            // setBreakpoints → configurationDone。
            let launch = client.send_request(
                "launch",
                serde_json::json!({
                    "program": path.to_string_lossy(),
                    "cwd": root.to_string_lossy(),
                    "stopOnEntry": false,
                    "console": "internalConsole",
                }),
            );
            let breakpoints = self.breakpoint_arguments(&path);
            let _ = client.request(
                "setBreakpoints",
                breakpoints,
                std::time::Duration::from_secs(3),
            );
            if let Err(err) = launch {
                last_error = format!("{program}: launch 失败: {err}");
                continue;
            }
            let _ = client.request(
                "configurationDone",
                serde_json::json!({}),
                std::time::Duration::from_secs(3),
            );
            self.debug.client = Some(client);
            self.debug.active = true;
            self.debug.frames.clear();
            self.debug.variables.clear();
            self.debug.status = format!("调试中：{}", self.editor.file_name);
            self.panel.visible = true;
            self.lsp.show_diagnostics = false;
            self.terminal.active = false;
            self.show_status("调试已启动（F9 断点；命令面板 debug continue/step/stop）");
            self.window.request_redraw();
            return;
        }
        self.show_status(&last_error);
        self.window.request_redraw();
    }

    /// 附加到已有进程：`MYNOVA_DAP_ATTACH=<pid>` 或 `<host:port>`。
    fn start_debug_attach(&mut self) {
        let listen_target = std::env::var("MYNOVA_DAP_LISTEN")
            .ok()
            .filter(|value| !value.trim().is_empty());
        let Some(target) = listen_target.clone().or_else(|| {
            std::env::var("MYNOVA_DAP_ATTACH")
                .ok()
                .filter(|value| !value.trim().is_empty())
        }) else {
            self.show_status(
                "设置 MYNOVA_DAP_LISTEN=host:port（等目标连过来）或 MYNOVA_DAP_ATTACH=<pid 或 host:port> 后再附加",
            );
            return;
        };
        self.stop_debug(false);
        let root = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        let mut last_error = String::from("没有可用的调试适配器（可用 MYNOVA_DAP 指定）");
        // `MYNOVA_DAP_TCP=host:port` 时直接用 TCP 连已监听的 DAP 端点（debugServer 模式）；
        // 否则按候选命令 spawn 子进程。见 HACKING 3.50 的 transport spike。
        enum AttachSource {
            Tcp { host: String, port: u16 },
            Spawn { program: String, args: Vec<String> },
        }
        let tcp = std::env::var("MYNOVA_DAP_TCP").ok().and_then(|value| {
            let (host, port) = value.split_once(':')?;
            Some((host.to_string(), port.parse::<u16>().ok()?))
        });
        let sources: Vec<AttachSource> = if let Some((host, port)) = tcp {
            vec![AttachSource::Tcp { host, port }]
        } else {
            debug_adapter_candidates()
                .into_iter()
                .map(|(program, args)| AttachSource::Spawn { program, args })
                .collect()
        };
        for source in sources {
            let label;
            let client_result;
            match source {
                AttachSource::Tcp { host, port } => {
                    label = format!("tcp {host}:{port}");
                    client_result = mynova_debug::DapClient::connect_tcp(&host, port)
                        .map_err(|err| err.to_string());
                }
                AttachSource::Spawn { program, args } => {
                    label = program.clone();
                    client_result = mynova_debug::DapClient::spawn(&program, &args, &root)
                        .map_err(|err| err.to_string());
                }
            }
            let mut client = match client_result {
                Ok(client) => client,
                Err(err) => {
                    last_error = format!("{label}: {err}");
                    continue;
                }
            };
            let initialize = client.request(
                "initialize",
                serde_json::json!({
                    "clientID": "mynova",
                    "adapterID": "python",
                    "linesStartAt1": true,
                    "columnsStartAt1": true,
                    "pathFormat": "path",
                }),
                std::time::Duration::from_secs(5),
            );
            if let Err(err) = initialize {
                last_error = format!("{label}: {err}");
                continue;
            }
            // attach 前把当前文件断点（含条件）缓存，attach 成功后再发给适配器。
            let pending_breakpoints = self.editor.file_path.clone().map(|path| {
                self.breakpoint_arguments(&path)
            });
            let attach_args = if let Some(listen) = &listen_target {
                let mut parts = listen.splitn(2, ':');
                let host = parts.next().unwrap_or("127.0.0.1").to_string();
                let port = parts.next().and_then(|value| value.parse::<u16>().ok());
                serde_json::json!({ "listen": { "host": host, "port": port } })
            } else if let Ok(process_id) = target.trim().parse::<i64>() {
                serde_json::json!({ "processId": process_id })
            } else {
                let mut parts = target.splitn(2, ':');
                let host = parts.next().unwrap_or("").to_string();
                let port = parts.next().and_then(|value| value.parse::<u16>().ok());
                serde_json::json!({
                    "connect": { "host": host, "port": port },
                })
            };
            // attach 的 response 可能延后到 configurationDone 之后（debugpy 实测），
            // 同步等待会死锁；先发出去，靠后续事件/请求判断。
            if let Err(err) = client.send_request("attach", attach_args) {
                last_error = format!("{label}: attach 发送失败: {err}");
                continue;
            }
            if let Some(breakpoints) = pending_breakpoints {
                let _ = client.request(
                    "setBreakpoints",
                    breakpoints,
                    std::time::Duration::from_secs(3),
                );
            }
            let _ = client.request(
                "configurationDone",
                serde_json::json!({}),
                std::time::Duration::from_secs(3),
            );
            self.debug.client = Some(client);
            self.debug.active = true;
            self.debug.frames.clear();
            self.debug.variables.clear();
            self.debug.threads.clear();
            self.debug.status = format!("已附加：{target}");
            self.panel.visible = true;
            self.lsp.show_diagnostics = false;
            self.terminal.active = false;
            self.show_status("调试已附加（debug continue/step/stop）");
            self.window.request_redraw();
            return;
        }
        self.show_status(&last_error);
        self.window.request_redraw();
    }

    fn debug_command(&mut self, command: &str, label: &str) {
        let Some(client) = self.debug.client.as_mut() else {
            self.show_status("调试未启动");
            return;
        };
        let result = client.request(
            command,
            serde_json::json!({}),
            std::time::Duration::from_secs(3),
        );
        self.debug.status = match result {
            Ok(_) => format!("已发送：{label}"),
            Err(err) => format!("{label}失败：{err}"),
        };
        self.window.request_redraw();
    }

    fn stop_debug(&mut self, notify: bool) {
        if let Some(mut client) = self.debug.client.take() {
            client.disconnect();
        }
        let was_active = self.debug.active;
        self.debug.active = false;
        self.debug.frames.clear();
        self.debug.variables.clear();
        self.debug.threads.clear();
        self.debug.status = "调试已停止".to_string();
        if notify && was_active {
            self.show_status("调试已停止");
        }
        self.window.request_redraw();
    }

    /// 每帧轮询 DAP 事件：stopped → 拉 stackTrace/scopes/variables；terminated → 收尾。
    pub fn poll_debug_events(&mut self) {
        let Some(mut client) = self.debug.client.take() else {
            return;
        };
        let mut terminated = false;
        let mut changed = false;
        while let Some(event) = client.poll_event() {
            changed = true;
            let name = event
                .get("event")
                .and_then(|value| value.as_str())
                .unwrap_or("");
            let body = event.get("body").cloned().unwrap_or(serde_json::Value::Null);
            match name {
                "stopped" => {
                    let reason = body
                        .get("reason")
                        .and_then(|value| value.as_str())
                        .unwrap_or("stop")
                        .to_string();
                    let thread_id = body
                        .get("threadId")
                        .and_then(|value| value.as_i64())
                        .unwrap_or(1);
                    self.debug.thread_id = Some(thread_id);
                    self.debug.thread_selected = self
                        .debug
                        .threads
                        .iter()
                        .position(|(id, _)| *id == thread_id)
                        .unwrap_or(0);
                    match client.request(
                        "stackTrace",
                        serde_json::json!({ "threadId": thread_id }),
                        std::time::Duration::from_secs(2),
                    ) {
                        Ok(stack) => {
                            let frames = mynova_debug::parse_stack_frames(&stack);
                            self.debug.status = match frames.first() {
                                Some(top) => format!("暂停：{}（{reason}）", top.location()),
                                None => format!("暂停（{reason}）"),
                            };
                            if let Some(top) = frames.first() {
                                let frame_id = top.id;
                                let mut variables = Vec::new();
                                let scopes = client.request(
                                    "scopes",
                                    serde_json::json!({ "frameId": frame_id }),
                                    std::time::Duration::from_secs(2),
                                );
                                if let Ok(scopes) = scopes {
                                    if let Some(reference) =
                                        mynova_debug::first_scope_reference(&scopes)
                                    {
                                        if let Ok(vars) = client.request(
                                            "variables",
                                            serde_json::json!({
                                                "variablesReference": reference
                                            }),
                                            std::time::Duration::from_secs(2),
                                        ) {
                                            variables = mynova_debug::format_variables(
                                                &mynova_debug::parse_variables(&vars),
                                            );
                                        }
                                    }
                                }
                                self.debug.variables = variables;
                            }
                            self.debug.frames = frames;
                            // 线程列表（DAP threads）；失败不影响暂停状态。
                            if let Ok(threads) = client.request(
                                "threads",
                                serde_json::json!({}),
                                std::time::Duration::from_secs(1),
                            ) {
                                self.debug.threads = threads
                                    .get("threads")
                                    .and_then(|value| value.as_array())
                                    .map(|items| {
                                        items
                                            .iter()
                                            .filter_map(|item| {
                                                Some((
                                                    item.get("id")?.as_i64()?,
                                                    item.get("name")?.as_str()?.to_string(),
                                                ))
                                            })
                                            .collect()
                                    })
                                    .unwrap_or_default();
                                self.debug.thread_selected = self
                                    .debug
                                    .threads
                                    .iter()
                                    .position(|(id, _)| Some(*id) == self.debug.thread_id)
                                    .unwrap_or(0);
                            }
                        }
                        Err(err) => self.debug.status = format!("stackTrace 失败：{err}"),
                    }
                }
                "continued" => {
                    self.debug.status = "已继续".to_string();
                    self.debug.frames.clear();
                    self.debug.variables.clear();
                }
                "output" => {
                    // debugpy 会先发 ptvsd/debugpy 的 telemetry，别把它刷进调试面板。
                    let category = body
                        .get("category")
                        .and_then(|value| value.as_str())
                        .unwrap_or("");
                    if category == "telemetry" {
                        continue;
                    }
                    if let Some(text) = body.get("output").and_then(|value| value.as_str()) {
                        self.debug.output.push(text.trim_end().to_string());
                        if self.debug.output.len() > 200 {
                            self.debug.output.remove(0);
                        }
                    }
                }
                "terminated" | "exited" => terminated = true,
                _ => {}
            }
        }
        if terminated {
            self.stop_debug(false);
            self.debug.status = "调试结束".to_string();
        } else {
            self.debug.client = Some(client);
        }
        // 没有事件就不重绘：否则每帧 request_redraw 会形成忙循环（实测一秒刷 200+ 条 STATE）。
        if changed {
            self.window.request_redraw();
        }
    }

    /// 调试会话是否还活着：活着就要定期轮询 DAP 事件（否则 stopped/terminated 收不到）。
    pub fn debug_waiting(&self) -> bool {
        self.debug.client.is_some()
    }

}
