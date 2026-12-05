# E2E 结果（自动生成）

- 日志：`run.log`
- 时间：2026-12-06 02:51
- 结果：**46/46 通过**

| 用例 | 结果 | 字节 | 断言 / 错误 |
|---|---|---|---|
| `startup` | PASS | 856148 | center_nonwhite=1.0000 |
| `menu` | PASS | 876872 | center_nonwhite=1.0000 |
| `settings` | PASS | 801670 | center_nonwhite=1.0000 |
| `find` | PASS | 860635 | 查找自动完成：total=49，全程没有点击 |
| `terminal` | PASS | 649512 | center_nonwhite=1.0000 |
| `panel` | PASS | 856052 | center_nonwhite=1.0000 |
| `folding` | PASS | 121373 | folded=1，gutter=1,5,6,7,8 |
| `git` | PASS | 116888 | 提交 'e2e commit'，状态栏 '⎇ master'，工作区干净 |
| `multicursor` | PASS | 112114 | 两行同改（STATE #16），一步撤销且 modified 回 false（STATE #21） |
| `settingskeys` | PASS | 856158 | 设置模态键盘：打开（STATE #9）→ 格式化保存开（STATE #12）→ 关闭（STATE #14），正文未被修改 |
| `altclick` | PASS | 116768 | Alt+点击新增光标（行 0,2，STATE #7），两行同改（STATE #8） |
| `foldclick` | PASS | 126497 | 点行号槽折叠（行号 1..6，STATE #7），再点展开（行号 1..8，STATE #8） |
| `gitdiff` | PASS | 153849 | 面板显示 git diff（STATE #21，+++ b/diff_case.py） |
| `altdrag` | PASS | 118723 | Alt+拖拽 3 行矩形选区（STATE #10），输入后 aZa/bZb/cZc（STATE #12） |
| `scissor` | PASS | 856090 | scissor 生效：clip=1584/1882，body=192..8406；区域 ink=0.0693 / 0.0000 / 0.1124 / 0.3623 |
| `debug` | PASS | 143069 | 断点行 2（STATE #8）；暂停 debug_demo.py:2 且 value=42（STATE #17）；继续后结束（STATE #28） |
| `wasm` | PASS | 158807 | WASM 沙箱：demo()=42，log=hello from wasm（STATE #16，面板可见） |
| `notebook` | PASS | 154495 | Notebook：3 单元、输出 42 + hello notebook（STATE #16，面板可见） |
| `notebookopen` | PASS | 151348 | Notebook：3 单元、输出 42 + hello notebook（STATE #16，面板可见） |
| `notebookpercent` | PASS | 152111 | Notebook：3 单元、输出 42 + hello notebook（STATE #16，面板可见） |
| `ime` | PASS | 132657 | IME 预编辑：STATE.ime.preedit=にほんご（STATE #14，正文光标处绘制） |
| `projectsearch` | PASS | 122737 | 项目搜索：hits=2、cached=2（STATE #3） |
| `schemes` | PASS | 122951 | 方案面板：显示「演示方案」（STATE #5，面板可见） |
| `schemeexport` | PASS | 120830 | 导出方案 + 目录列表：scheme-demo.json（STATE #21） |
| `hunks` | PASS | 159753 | 逐块对比：面板显示 diff（STATE #16，modified=True） |
| `merge` | PASS | 143337 | 三路合并：结果含 theirs 的 value = 99（STATE #11） |
| `longline` | PASS | 169259 | 长行：20000 字符单行，frame_vertices=2220（STATE #1） |
| `treeops` | PASS | 115044 | 侧栏新建文件：出现 untitled.txt（STATE #11） |
| `tabdrag` | PASS | 131468 | 标签拖拽：顺序变为「未命名, debug_demo.py」（STATE #9） |
| `about` | PASS | 801078 | 关于模态已打开（STATE #8） |
| `runs` | PASS | 120404 | 运行记录面板：运行记录 (1)  ↑↓ 选择  Enter 详情  Esc 关闭（STATE #4） |
| `runsdelete` | PASS | 129670 | 运行记录删除：标题变为 运行记录 (0)  ↑↓ 选择  Enter 详情  Esc 关闭（STATE #5） |
| `encoding` | PASS | 112531 | 编码切换：UTF-8 重开成功（STATE #18） |
| `shortcuts` | PASS | 810383 | 快捷键模态已打开（STATE #9） |
| `runsdetail` | PASS | 135105 | 运行详情：id + duration 已显示（STATE #5） |
| `runsexport` | PASS | 140214 | 已导出运行记录（STATE #12） |
| `debugcond` | PASS | 134147 | 条件断点：第 1 行条件为 x（STATE #21） |
| `debugattach` | PASS | 164965 | 调试附加：暂停在 compute:1（STATE #15） |
| `debugattachtcp` | PASS | 164318 | TCP attach：暂停在 tcp.py:1（STATE #16） |
| `debugthreads` | PASS | 169931 | 调试线程切换：thread_id=2，帧=worker（STATE #18） |
| `debugcondclear` | PASS | 135384 | 条件断点已清除、断点行仍保留（STATE #38） |
| `debugwatch` | PASS | 168725 | 调试求值：x = 42（STATE #29） |
| `sidebarmenu` | PASS | 118439 | 侧栏右键菜单：新建文件成功（STATE #2） |
| `contentpanel` | PASS | 122434 | 内容面板：大纲显示 compute（STATE #15） |
| `contentclick` | PASS | 122165 | 内容面板点击：跳到大纲条目 compute（STATE #18） |
| `tabclose` | PASS | 107086 | 标签关闭按钮：点击 × 后回到未命名（STATE #6） |
