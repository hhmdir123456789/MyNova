# E2E 结果（自动生成）

- 日志：`run.log`
- 时间：2026-12-05 20:51
- 结果：**41/41 通过**

| 用例 | 结果 | 字节 | 断言 / 错误 |
|---|---|---|---|
| `startup` | PASS | 880261 | center_nonwhite=1.0000 |
| `menu` | PASS | 904272 | center_nonwhite=1.0000 |
| `settings` | PASS | 834546 | center_nonwhite=1.0000 |
| `find` | PASS | 884960 | 查找自动完成：total=45，全程没有点击 |
| `terminal` | PASS | 677048 | center_nonwhite=1.0000 |
| `panel` | PASS | 883450 | center_nonwhite=1.0000 |
| `folding` | PASS | 146672 | folded=1，gutter=1,5,6,7,8 |
| `git` | PASS | 145293 | 提交 'e2e commit'，状态栏 '⎇ master'，工作区干净 |
| `multicursor` | PASS | 137174 | 两行同改（STATE #16），一步撤销且 modified 回 false（STATE #21） |
| `settingskeys` | PASS | 880548 | 设置模态键盘：打开（STATE #7）→ 格式化保存开（STATE #10）→ 关闭（STATE #12），正文未被修改 |
| `altclick` | PASS | 142018 | Alt+点击新增光标（行 0,2，STATE #8），两行同改（STATE #9） |
| `foldclick` | PASS | 151761 | 点行号槽折叠（行号 1..6，STATE #7），再点展开（行号 1..8，STATE #8） |
| `gitdiff` | PASS | 178777 | 面板显示 git diff（STATE #20，+++ b/diff_case.py） |
| `altdrag` | PASS | 140938 | Alt+拖拽 3 行矩形选区（STATE #12），输入后 aZa/bZb/cZc（STATE #14） |
| `scissor` | PASS | 880591 | scissor 生效：clip=1584/1882，body=192..8406；区域 ink=0.0693 / 0.0000 / 0.1123 / 0.3647 |
| `debug` | PASS | 168332 | 断点行 2（STATE #9）；暂停 debug_demo.py:2 且 value=42（STATE #18）；继续后结束（STATE #29） |
| `wasm` | PASS | 183830 | WASM 沙箱：demo()=42，log=hello from wasm（STATE #17，面板可见） |
| `notebook` | PASS | 176508 | Notebook：3 单元、输出 42 + hello notebook（STATE #17，面板可见） |
| `ime` | PASS | 161045 | IME 预编辑：STATE.ime.preedit=にほんご（STATE #14，正文光标处绘制） |
| `projectsearch` | PASS | 148078 | 项目搜索：hits=2、cached=2（STATE #3） |
| `schemes` | PASS | 144768 | 方案面板：显示「演示方案」（STATE #5，面板可见） |
| `schemeexport` | PASS | 146129 | 导出方案 + 目录列表：scheme-demo.json（STATE #20） |
| `hunks` | PASS | 185352 | 逐块对比：面板显示 diff（STATE #16，modified=True） |
| `merge` | PASS | 168442 | 三路合并：结果含 theirs 的 value = 99（STATE #11） |
| `longline` | PASS | 194459 | 长行：20000 字符单行，frame_vertices=2220（STATE #1） |
| `treeops` | PASS | 140237 | 侧栏新建文件：出现 untitled.txt（STATE #11） |
| `tabdrag` | PASS | 156767 | 标签拖拽：顺序变为「未命名, debug_demo.py」（STATE #8） |
| `about` | PASS | 825628 | 关于模态已打开（STATE #7） |
| `runs` | PASS | 145705 | 运行记录面板：运行记录 (1)  ↑↓ 选择  Enter 详情  Esc 关闭（STATE #4） |
| `runsdelete` | PASS | 155387 | 运行记录删除：标题变为 运行记录 (0)  ↑↓ 选择  Enter 详情  Esc 关闭（STATE #5） |
| `shortcuts` | PASS | 835087 | 快捷键模态已打开（STATE #10） |
| `runsdetail` | PASS | 156761 | 运行详情：id + duration 已显示（STATE #5） |
| `runsexport` | PASS | 165411 | 已导出运行记录（STATE #13） |
| `debugcond` | PASS | 159604 | 条件断点：第 1 行条件为 x（STATE #22） |
| `debugattach` | PASS | 190001 | 调试附加：暂停在 compute:1（STATE #16） |
| `debugthreads` | PASS | 192025 | 调试线程切换：thread_id=2，帧=worker（STATE #18） |
| `debugcondclear` | PASS | 160872 | 条件断点已清除、断点行仍保留（STATE #38） |
| `sidebarmenu` | PASS | 143490 | 侧栏右键菜单：新建文件成功（STATE #2） |
| `contentpanel` | PASS | 144527 | 内容面板：大纲显示 compute（STATE #18） |
| `contentclick` | PASS | 147503 | 内容面板点击：跳到大纲条目 compute（STATE #18） |
| `tabclose` | PASS | 132511 | 标签关闭按钮：点击 × 后回到未命名（STATE #7） |
