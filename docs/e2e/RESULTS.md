# E2E 结果（自动生成）

- 日志：`run.log`
- 时间：2026-12-05 17:21
- 结果：**37/37 通过**

| 用例 | 结果 | 字节 | 断言 / 错误 |
|---|---|---|---|
| `startup` | PASS | 856889 | center_nonwhite=1.0000 |
| `menu` | PASS | 880974 | center_nonwhite=1.0000 |
| `settings` | PASS | 803678 | center_nonwhite=1.0000 |
| `find` | PASS | 861549 | 查找自动完成：total=43，全程没有点击 |
| `terminal` | PASS | 654152 | center_nonwhite=1.0000 |
| `panel` | PASS | 860044 | center_nonwhite=1.0000 |
| `folding` | PASS | 122149 | folded=1，gutter=1,5,6,7,8 |
| `git` | PASS | 120547 | 提交 'e2e commit'，状态栏 '⎇ master'，工作区干净 |
| `multicursor` | PASS | 112613 | 两行同改（STATE #20），一步撤销且 modified 回 false（STATE #25） |
| `settingskeys` | PASS | 857669 | 设置模态键盘：打开（STATE #15）→ 格式化保存开（STATE #18）→ 关闭（STATE #20），正文未被修改 |
| `altclick` | PASS | 117297 | Alt+点击新增光标（行 0,2，STATE #11），两行同改（STATE #12） |
| `foldclick` | PASS | 127226 | 点行号槽折叠（行号 1..6，STATE #10），再点展开（行号 1..8，STATE #11） |
| `gitdiff` | PASS | 154347 | 面板显示 git diff（STATE #21，+++ b/diff_case.py） |
| `altdrag` | PASS | 119590 | Alt+拖拽 3 行矩形选区（STATE #16），输入后 aZa/bZb/cZc（STATE #18） |
| `scissor` | PASS | 856901 | scissor 生效：clip=1584/1882，body=192..8406；区域 ink=0.0693 / 0.0000 / 0.1125 / 0.3647 |
| `debug` | PASS | 143791 | 断点行 2（STATE #16）；暂停 debug_demo.py:2 且 value=42（STATE #25）；继续后结束（STATE #36） |
| `wasm` | PASS | 159567 | WASM 沙箱：demo()=42，log=hello from wasm（STATE #17，面板可见） |
| `notebook` | PASS | 155200 | Notebook：3 单元、输出 42 + hello notebook（STATE #19，面板可见） |
| `ime` | PASS | 136623 | IME 预编辑：STATE.ime.preedit=にほんご（STATE #20，正文光标处绘制） |
| `projectsearch` | PASS | 123284 | 项目搜索：hits=2、cached=2（STATE #3） |
| `schemes` | PASS | 123584 | 方案面板：显示「演示方案」（STATE #5，面板可见） |
| `hunks` | PASS | 161489 | 逐块对比：面板显示 diff（STATE #21，modified=True） |
| `merge` | PASS | 144514 | 三路合并：结果含 theirs 的 value = 99（STATE #16） |
| `longline` | PASS | 172942 | 长行：20000 字符单行，frame_vertices=2274（STATE #1） |
| `treeops` | PASS | 115729 | 侧栏新建文件：出现 untitled.txt（STATE #11） |
| `tabdrag` | PASS | 135357 | 标签拖拽：顺序变为「未命名, debug_demo.py」（STATE #15） |
| `about` | PASS | 802561 | 关于模态已打开（STATE #8） |
| `runs` | PASS | 124336 | 运行记录面板：运行记录 (1)  ↑↓ 选择  Enter 详情  Esc 关闭（STATE #5） |
| `runsdelete` | PASS | 134482 | 运行记录删除：标题变为 运行记录 (0)  ↑↓ 选择  Enter 详情  Esc 关闭（STATE #6） |
| `debugcond` | PASS | 135057 | 条件断点：第 1 行条件为 x（STATE #24） |
| `debugattach` | PASS | 168831 | 调试附加：暂停在 compute:1（STATE #16） |
| `debugthreads` | PASS | 171415 | 调试线程切换：thread_id=2，帧=worker（STATE #20） |
| `debugcondclear` | PASS | 136454 | 条件断点已清除、断点行仍保留（STATE #39） |
| `sidebarmenu` | PASS | 118932 | 侧栏右键菜单：新建文件成功（STATE #2） |
| `contentpanel` | PASS | 123136 | 内容面板：大纲显示 compute（STATE #19） |
| `contentclick` | PASS | 123000 | 内容面板点击：跳到大纲条目 compute（STATE #22） |
| `tabclose` | PASS | 108452 | 标签关闭按钮：点击 × 后回到未命名（STATE #12） |
