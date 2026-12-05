# E2E 结果（自动生成）

- 日志：`run.log`
- 时间：2026-12-05 18:56
- 结果：**41/41 通过**

| 用例 | 结果 | 字节 | 断言 / 错误 |
|---|---|---|---|
| `startup` | PASS | 856028 | center_nonwhite=1.0000 |
| `menu` | PASS | 115789 | center_nonwhite=1.0000 |
| `settings` | PASS | 855282 | center_nonwhite=1.0000 |
| `find` | PASS | 861156 | 查找自动完成：total=45，全程没有点击 |
| `terminal` | PASS | 663565 | center_nonwhite=1.0000 |
| `panel` | PASS | 859287 | center_nonwhite=1.0000 |
| `folding` | PASS | 121207 | folded=1，gutter=1,5,6,7,8 |
| `git` | PASS | 124209 | 提交 'e2e commit'，状态栏 '⎇ master'，工作区干净 |
| `multicursor` | PASS | 116343 | 两行同改（STATE #15），一步撤销且 modified 回 false（STATE #20） |
| `settingskeys` | PASS | 860941 | 设置模态键盘：打开（STATE #5）→ 格式化保存开（STATE #8）→ 关闭（STATE #10），正文未被修改 |
| `altclick` | PASS | 121017 | Alt+点击新增光标（行 0,2，STATE #18），两行同改（STATE #19） |
| `foldclick` | PASS | 130962 | 点行号槽折叠（行号 1..6，STATE #9），再点展开（行号 1..8，STATE #10） |
| `gitdiff` | PASS | 158652 | 面板显示 git diff（STATE #21，+++ b/diff_case.py） |
| `altdrag` | PASS | 123842 | Alt+拖拽 3 行矩形选区（STATE #11），输入后 aZa/bZb/cZc（STATE #13） |
| `scissor` | PASS | 861489 | scissor 生效：clip=1584/1882，body=192..8406；区域 ink=0.0693 / 0.0000 / 0.1125 / 0.3642 |
| `debug` | PASS | 147639 | 断点行 2（STATE #6）；暂停 debug_demo.py:2 且 value=42（STATE #15）；继续后结束（STATE #26） |
| `wasm` | PASS | 163336 | WASM 沙箱：demo()=42，log=hello from wasm（STATE #17，面板可见） |
| `notebook` | PASS | 159555 | Notebook：3 单元、输出 42 + hello notebook（STATE #16，面板可见） |
| `ime` | PASS | 140796 | IME 预编辑：STATE.ime.preedit=にほんご（STATE #17，正文光标处绘制） |
| `projectsearch` | PASS | 127440 | 项目搜索：hits=2、cached=2（STATE #3） |
| `schemes` | PASS | 127220 | 方案面板：显示「演示方案」（STATE #6，面板可见） |
| `schemeexport` | PASS | 128675 | 导出方案 + 目录列表：scheme-demo.json（STATE #22） |
| `hunks` | PASS | 164819 | 逐块对比：面板显示 diff（STATE #16，modified=True） |
| `merge` | PASS | 147833 | 三路合并：结果含 theirs 的 value = 99（STATE #11） |
| `longline` | PASS | 177063 | 长行：20000 字符单行，frame_vertices=2274（STATE #1） |
| `treeops` | PASS | 123010 | 侧栏新建文件：出现 untitled.txt（STATE #12） |
| `tabdrag` | PASS | 139585 | 标签拖拽：顺序变为「未命名, debug_demo.py」（STATE #9） |
| `about` | PASS | 806839 | 关于模态已打开（STATE #10） |
| `runs` | PASS | 128546 | 运行记录面板：运行记录 (1)  ↑↓ 选择  Enter 详情  Esc 关闭（STATE #5） |
| `runsdelete` | PASS | 137761 | 运行记录删除：标题变为 运行记录 (0)  ↑↓ 选择  Enter 详情  Esc 关闭（STATE #6） |
| `shortcuts` | PASS | 815592 | 快捷键模态已打开（STATE #12） |
| `runsdetail` | PASS | 139467 | 运行详情：id + duration 已显示（STATE #6） |
| `runsexport` | PASS | 145093 | 已导出运行记录（STATE #13） |
| `debugcond` | PASS | 139195 | 条件断点：第 1 行条件为 x（STATE #24） |
| `debugattach` | PASS | 172596 | 调试附加：暂停在 compute:1（STATE #17） |
| `debugthreads` | PASS | 174566 | 调试线程切换：thread_id=2，帧=worker（STATE #27） |
| `debugcondclear` | PASS | 140285 | 条件断点已清除、断点行仍保留（STATE #38） |
| `sidebarmenu` | PASS | 123114 | 侧栏右键菜单：新建文件成功（STATE #2） |
| `contentpanel` | PASS | 127299 | 内容面板：大纲显示 compute（STATE #18） |
| `contentclick` | PASS | 127109 | 内容面板点击：跳到大纲条目 compute（STATE #19） |
| `tabclose` | PASS | 112174 | 标签关闭按钮：点击 × 后回到未命名（STATE #25） |
