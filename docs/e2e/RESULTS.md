# E2E 结果（自动生成）

- 日志：`mynova-e2e-27b.log`
- 时间：2026-12-05 12:54
- 结果：**27/27 通过**

| 用例 | 结果 | 字节 | 断言 / 错误 |
|---|---|---|---|
| `startup` | PASS | 857237 | center_nonwhite=1.0000 |
| `menu` | PASS | 880659 | center_nonwhite=1.0000 |
| `settings` | PASS | 802670 | center_nonwhite=1.0000 |
| `find` | PASS | 861787 | 查找自动完成：total=42，全程没有点击 |
| `terminal` | PASS | 653717 | center_nonwhite=1.0000 |
| `panel` | PASS | 859819 | center_nonwhite=1.0000 |
| `folding` | PASS | 121807 | folded=1，gutter=1,5,6,7,8 |
| `git` | PASS | 121058 | 提交 'e2e commit'，状态栏 '⎇ master'，工作区干净 |
| `multicursor` | PASS | 112319 | 两行同改（STATE #19），一步撤销且 modified 回 false（STATE #24） |
| `settingskeys` | PASS | 857215 | 设置模态键盘：打开（STATE #11）→ 格式化保存开（STATE #14）→ 关闭（STATE #17），正文未被修改 |
| `altclick` | PASS | 116943 | Alt+点击新增光标（行 0,2，STATE #9），两行同改（STATE #10） |
| `foldclick` | PASS | 126880 | 点行号槽折叠（行号 1..6，STATE #8），再点展开（行号 1..8，STATE #9） |
| `gitdiff` | PASS | 154063 | 面板显示 git diff（STATE #23，+++ b/diff_case.py） |
| `altdrag` | PASS | 115473 | Alt+拖拽 3 行矩形选区（STATE #12），输入后 aZa/bZb/cZc（STATE #14） |
| `scissor` | PASS | 676101 | scissor 生效：clip=1584/1882，body=192..6900；区域 ink=0.2694 / 0.0000 / 0.1124 / 0.3651 |
| `debug` | PASS | 147485 | 断点行 2（STATE #11）；暂停 debug_demo.py:2 且 value=42（STATE #21）；继续后结束（STATE #33） |
| `wasm` | PASS | 163076 | WASM 沙箱：demo()=42，log=hello from wasm（STATE #19，面板可见） |
| `notebook` | PASS | 155733 | Notebook：3 单元、输出 42 + hello notebook（STATE #19，面板可见） |
| `ime` | PASS | 136874 | IME 预编辑：STATE.ime.preedit=にほんご（STATE #16，正文光标处绘制） |
| `projectsearch` | PASS | 123547 | 项目搜索：hits=2、cached=2（STATE #3） |
| `schemes` | PASS | 123634 | 方案面板：显示「演示方案」（STATE #6，面板可见） |
| `hunks` | PASS | 161438 | 逐块对比：面板显示 diff（STATE #19，modified=True） |
| `merge` | PASS | 147595 | 三路合并：结果含 theirs 的 value = 99（STATE #12） |
| `longline` | PASS | 173584 | 长行：20000 字符单行，frame_vertices=2220（STATE #1） |
| `treeops` | PASS | 122529 | 侧栏新建文件：出现 untitled.txt（STATE #11） |
| `contentpanel` | PASS | 123637 | 内容面板：大纲显示 compute（STATE #18） |
| `tabclose` | PASS | 108298 | 标签关闭按钮：点击 × 后回到未命名（STATE #8） |
