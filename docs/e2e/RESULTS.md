# E2E 结果（自动生成）

- 日志：`run.log`
- 时间：2026-12-05 21:41
- 结果：**42/42 通过**

| 用例 | 结果 | 字节 | 断言 / 错误 |
|---|---|---|---|
| `startup` | PASS | 865327 | center_nonwhite=1.0000 |
| `menu` | PASS | 879629 | center_nonwhite=1.0000 |
| `settings` | PASS | 802316 | center_nonwhite=1.0000 |
| `find` | PASS | 860841 | 查找自动完成：total=47，全程没有点击 |
| `terminal` | PASS | 652063 | center_nonwhite=1.0000 |
| `panel` | PASS | 858889 | center_nonwhite=1.0000 |
| `folding` | PASS | 120887 | folded=1，gutter=1,5,6,7,8 |
| `git` | PASS | 120115 | 提交 'e2e commit'，状态栏 '⎇ master'，工作区干净 |
| `multicursor` | PASS | 112053 | 两行同改（STATE #15），一步撤销且 modified 回 false（STATE #20） |
| `settingskeys` | PASS | 856389 | 设置模态键盘：打开（STATE #10）→ 格式化保存开（STATE #13）→ 关闭（STATE #15），正文未被修改 |
| `altclick` | PASS | 116093 | Alt+点击新增光标（行 0,2，STATE #8），两行同改（STATE #9） |
| `foldclick` | PASS | 126092 | 点行号槽折叠（行号 1..6，STATE #7），再点展开（行号 1..8，STATE #8） |
| `gitdiff` | PASS | 153753 | 面板显示 git diff（STATE #22，+++ b/diff_case.py） |
| `altdrag` | PASS | 115274 | Alt+拖拽 3 行矩形选区（STATE #11），输入后 aZa/bZb/cZc（STATE #13） |
| `scissor` | PASS | 856280 | scissor 生效：clip=1584/1882，body=192..8406；区域 ink=0.0693 / 0.0000 / 0.1124 / 0.3629 |
| `debug` | PASS | 140143 | 断点行 2（STATE #9）；暂停 debug_demo.py:2 且 value=42（STATE #18）；继续后结束（STATE #29） |
| `wasm` | PASS | 158438 | WASM 沙箱：demo()=42，log=hello from wasm（STATE #15，面板可见） |
| `notebook` | PASS | 154796 | Notebook：3 单元、输出 42 + hello notebook（STATE #16，面板可见） |
| `ime` | PASS | 135871 | IME 预编辑：STATE.ime.preedit=にほんご（STATE #13，正文光标处绘制） |
| `projectsearch` | PASS | 122099 | 项目搜索：hits=2、cached=2（STATE #3） |
| `schemes` | PASS | 119203 | 方案面板：显示「演示方案」（STATE #5，面板可见） |
| `schemeexport` | PASS | 123702 | 导出方案 + 目录列表：scheme-demo.json（STATE #22） |
| `hunks` | PASS | 159842 | 逐块对比：面板显示 diff（STATE #15，modified=True） |
| `merge` | PASS | 142653 | 三路合并：结果含 theirs 的 value = 99（STATE #11） |
| `longline` | PASS | 168579 | 长行：20000 字符单行，frame_vertices=2220（STATE #1） |
| `treeops` | PASS | 118428 | 侧栏新建文件：出现 untitled.txt（STATE #11） |
| `tabdrag` | PASS | 134228 | 标签拖拽：顺序变为「未命名, debug_demo.py」（STATE #9） |
| `about` | PASS | 801172 | 关于模态已打开（STATE #7） |
| `runs` | PASS | 123278 | 运行记录面板：运行记录 (1)  ↑↓ 选择  Enter 详情  Esc 关闭（STATE #4） |
| `runsdelete` | PASS | 133127 | 运行记录删除：标题变为 运行记录 (0)  ↑↓ 选择  Enter 详情  Esc 关闭（STATE #5） |
| `shortcuts` | PASS | 810465 | 快捷键模态已打开（STATE #9） |
| `runsdetail` | PASS | 135294 | 运行详情：id + duration 已显示（STATE #6） |
| `runsexport` | PASS | 139840 | 已导出运行记录（STATE #13） |
| `debugcond` | PASS | 134392 | 条件断点：第 1 行条件为 x（STATE #21） |
| `debugattach` | PASS | 168331 | 调试附加：暂停在 compute:1（STATE #16） |
| `debugattachtcp` | PASS | 164793 | TCP attach：暂停在 tcp.py:1（STATE #17） |
| `debugthreads` | PASS | 170296 | 调试线程切换：thread_id=2，帧=worker（STATE #18） |
| `debugcondclear` | PASS | 135943 | 条件断点已清除、断点行仍保留（STATE #38） |
| `sidebarmenu` | PASS | 118207 | 侧栏右键菜单：新建文件成功（STATE #2） |
| `contentpanel` | PASS | 118644 | 内容面板：大纲显示 compute（STATE #17） |
| `contentclick` | PASS | 122265 | 内容面板点击：跳到大纲条目 compute（STATE #19） |
| `tabclose` | PASS | 106955 | 标签关闭按钮：点击 × 后回到未命名（STATE #7） |
