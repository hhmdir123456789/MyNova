# E2E 结果（自动生成）

- 日志：`run.log`
- 时间：2026-12-05 14:15
- 结果：**34/34 通过**

| 用例 | 结果 | 字节 | 断言 / 错误 |
|---|---|---|---|
| `startup` | PASS | 856889 | center_nonwhite=1.0000 |
| `menu` | PASS | 880726 | center_nonwhite=1.0000 |
| `settings` | PASS | 802316 | center_nonwhite=1.0000 |
| `find` | PASS | 860817 | 查找自动完成：total=43，全程没有点击 |
| `terminal` | PASS | 653299 | center_nonwhite=1.0000 |
| `panel` | PASS | 859930 | center_nonwhite=1.0000 |
| `folding` | PASS | 121859 | folded=1，gutter=1,5,6,7,8 |
| `git` | PASS | 120404 | 提交 'e2e commit'，状态栏 '⎇ master'，工作区干净 |
| `multicursor` | PASS | 112390 | 两行同改（STATE #22），一步撤销且 modified 回 false（STATE #27） |
| `settingskeys` | PASS | 856859 | 设置模态键盘：打开（STATE #12）→ 格式化保存开（STATE #15）→ 关闭（STATE #17），正文未被修改 |
| `altclick` | PASS | 116347 | Alt+点击新增光标（行 0,2，STATE #10），两行同改（STATE #11） |
| `foldclick` | PASS | 126327 | 点行号槽折叠（行号 1..6，STATE #10），再点展开（行号 1..8，STATE #11） |
| `gitdiff` | PASS | 154039 | 面板显示 git diff（STATE #22，+++ b/diff_case.py） |
| `altdrag` | PASS | 119201 | Alt+拖拽 3 行矩形选区（STATE #12），输入后 aZa/bZb/cZc（STATE #14） |
| `scissor` | PASS | 856804 | scissor 生效：clip=1584/1882，body=192..8406；区域 ink=0.0693 / 0.0000 / 0.1128 / 0.3645 |
| `debug` | PASS | 142900 | 断点行 2（STATE #9）；暂停 debug_demo.py:2 且 value=42（STATE #18）；继续后结束（STATE #29） |
| `wasm` | PASS | 158643 | WASM 沙箱：demo()=42，log=hello from wasm（STATE #19，面板可见） |
| `notebook` | PASS | 154385 | Notebook：3 单元、输出 42 + hello notebook（STATE #19，面板可见） |
| `ime` | PASS | 135647 | IME 预编辑：STATE.ime.preedit=にほんご（STATE #17，正文光标处绘制） |
| `projectsearch` | PASS | 122352 | 项目搜索：hits=2、cached=2（STATE #3） |
| `schemes` | PASS | 123255 | 方案面板：显示「演示方案」（STATE #5，面板可见） |
| `hunks` | PASS | 160012 | 逐块对比：面板显示 diff（STATE #18，modified=True） |
| `merge` | PASS | 142943 | 三路合并：结果含 theirs 的 value = 99（STATE #13） |
| `longline` | PASS | 172082 | 长行：20000 字符单行，frame_vertices=2274（STATE #1） |
| `treeops` | PASS | 118006 | 侧栏新建文件：出现 untitled.txt（STATE #11） |
| `tabdrag` | PASS | 134930 | 标签拖拽：顺序变为「未命名, debug_demo.py」（STATE #12） |
| `about` | PASS | 801717 | 关于模态已打开（STATE #12） |
| `runs` | PASS | 124028 | 运行记录面板：运行记录 (1)  ↑↓ 选择  Enter 详情  Esc 关闭（STATE #4） |
| `debugcond` | PASS | 134022 | 条件断点：第 1 行条件为 x（STATE #23） |
| `debugattach` | PASS | 164737 | 调试附加：暂停在 compute:1（STATE #22） |
| `sidebarmenu` | PASS | 118503 | 侧栏右键菜单：新建文件成功（STATE #2） |
| `contentpanel` | PASS | 122174 | 内容面板：大纲显示 compute（STATE #19） |
| `contentclick` | PASS | 122592 | 内容面板点击：跳到大纲条目 compute（STATE #19） |
| `tabclose` | PASS | 107244 | 标签关闭按钮：点击 × 后回到未命名（STATE #11） |
