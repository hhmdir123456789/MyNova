# E2E 结果（自动生成）

- 日志：`run.log`
- 时间：2026-12-05 18:04
- 结果：**40/40 通过**

| 用例 | 结果 | 字节 | 断言 / 错误 |
|---|---|---|---|
| `startup` | PASS | 856603 | center_nonwhite=1.0000 |
| `menu` | PASS | 880062 | center_nonwhite=1.0000 |
| `settings` | PASS | 802830 | center_nonwhite=1.0000 |
| `find` | PASS | 860625 | 查找自动完成：total=44，全程没有点击 |
| `terminal` | PASS | 652457 | center_nonwhite=1.0000 |
| `panel` | PASS | 859804 | center_nonwhite=1.0000 |
| `folding` | PASS | 121701 | folded=1，gutter=1,5,6,7,8 |
| `git` | PASS | 120237 | 提交 'e2e commit'，状态栏 '⎇ master'，工作区干净 |
| `multicursor` | PASS | 112259 | 两行同改（STATE #20），一步撤销且 modified 回 false（STATE #25） |
| `settingskeys` | PASS | 856722 | 设置模态键盘：打开（STATE #10）→ 格式化保存开（STATE #13）→ 关闭（STATE #15），正文未被修改 |
| `altclick` | PASS | 116302 | Alt+点击新增光标（行 0,2，STATE #14），两行同改（STATE #15） |
| `foldclick` | PASS | 126300 | 点行号槽折叠（行号 1..6，STATE #13），再点展开（行号 1..8，STATE #14） |
| `gitdiff` | PASS | 153401 | 面板显示 git diff（STATE #22，+++ b/diff_case.py） |
| `altdrag` | PASS | 118634 | Alt+拖拽 3 行矩形选区（STATE #13），输入后 aZa/bZb/cZc（STATE #15） |
| `scissor` | PASS | 856614 | scissor 生效：clip=1584/1882，body=192..8406；区域 ink=0.0693 / 0.0000 / 0.1125 / 0.3642 |
| `debug` | PASS | 143516 | 断点行 2（STATE #14）；暂停 debug_demo.py:2 且 value=42（STATE #23）；继续后结束（STATE #34） |
| `wasm` | PASS | 159206 | WASM 沙箱：demo()=42，log=hello from wasm（STATE #20，面板可见） |
| `notebook` | PASS | 154977 | Notebook：3 单元、输出 42 + hello notebook（STATE #19，面板可见） |
| `ime` | PASS | 136080 | IME 预编辑：STATE.ime.preedit=にほんご（STATE #16，正文光标处绘制） |
| `projectsearch` | PASS | 122873 | 项目搜索：hits=2、cached=2（STATE #3） |
| `schemes` | PASS | 122591 | 方案面板：显示「演示方案」（STATE #5，面板可见） |
| `hunks` | PASS | 160004 | 逐块对比：面板显示 diff（STATE #19，modified=True） |
| `merge` | PASS | 142953 | 三路合并：结果含 theirs 的 value = 99（STATE #19） |
| `longline` | PASS | 172002 | 长行：20000 字符单行，frame_vertices=2274（STATE #1） |
| `treeops` | PASS | 117941 | 侧栏新建文件：出现 untitled.txt（STATE #11） |
| `tabdrag` | PASS | 134933 | 标签拖拽：顺序变为「未命名, debug_demo.py」（STATE #10） |
| `about` | PASS | 802470 | 关于模态已打开（STATE #14） |
| `runs` | PASS | 124052 | 运行记录面板：运行记录 (1)  ↑↓ 选择  Enter 详情  Esc 关闭（STATE #4） |
| `runsdelete` | PASS | 132549 | 运行记录删除：标题变为 运行记录 (0)  ↑↓ 选择  Enter 详情  Esc 关闭（STATE #5） |
| `shortcuts` | PASS | 810800 | 快捷键模态已打开（STATE #11） |
| `runsdetail` | PASS | 134858 | 运行详情：id + duration 已显示（STATE #5） |
| `runsexport` | PASS | 140814 | 已导出运行记录（STATE #13） |
| `debugcond` | PASS | 134645 | 条件断点：第 1 行条件为 x（STATE #23） |
| `debugattach` | PASS | 167920 | 调试附加：暂停在 compute:1（STATE #19） |
| `debugthreads` | PASS | 169783 | 调试线程切换：thread_id=2，帧=worker（STATE #28） |
| `debugcondclear` | PASS | 135649 | 条件断点已清除、断点行仍保留（STATE #39） |
| `sidebarmenu` | PASS | 117916 | 侧栏右键菜单：新建文件成功（STATE #2） |
| `contentpanel` | PASS | 122130 | 内容面板：大纲显示 compute（STATE #20） |
| `contentclick` | PASS | 121944 | 内容面板点击：跳到大纲条目 compute（STATE #23） |
| `tabclose` | PASS | 107099 | 标签关闭按钮：点击 × 后回到未命名（STATE #8） |
