# E2E 结果（自动生成）

- 日志：`run.log`
- 时间：2026-12-05 13:17
- 结果：**28/28 通过**

| 用例 | 结果 | 字节 | 断言 / 错误 |
|---|---|---|---|
| `startup` | PASS | 856204 | center_nonwhite=1.0000 |
| `menu` | PASS | 880051 | center_nonwhite=1.0000 |
| `settings` | PASS | 801973 | center_nonwhite=1.0000 |
| `find` | PASS | 860536 | 查找自动完成：total=42，全程没有点击 |
| `terminal` | PASS | 652465 | center_nonwhite=1.0000 |
| `panel` | PASS | 859905 | center_nonwhite=1.0000 |
| `folding` | PASS | 121741 | folded=1，gutter=1,5,6,7,8 |
| `git` | PASS | 119901 | 提交 'e2e commit'，状态栏 '⎇ master'，工作区干净 |
| `multicursor` | PASS | 111780 | 两行同改（STATE #18），一步撤销且 modified 回 false（STATE #23） |
| `settingskeys` | PASS | 856834 | 设置模态键盘：打开（STATE #11）→ 格式化保存开（STATE #14）→ 关闭（STATE #16），正文未被修改 |
| `altclick` | PASS | 116986 | Alt+点击新增光标（行 0,2，STATE #10），两行同改（STATE #11） |
| `foldclick` | PASS | 126425 | 点行号槽折叠（行号 1..6，STATE #9），再点展开（行号 1..8，STATE #10） |
| `gitdiff` | PASS | 153532 | 面板显示 git diff（STATE #22，+++ b/diff_case.py） |
| `altdrag` | PASS | 114999 | Alt+拖拽 3 行矩形选区（STATE #14），输入后 aZa/bZb/cZc（STATE #16） |
| `scissor` | PASS | 856045 | scissor 生效：clip=1584/1882，body=192..8406；区域 ink=0.0693 / 0.0000 / 0.1124 / 0.3637 |
| `debug` | PASS | 142980 | 断点行 2（STATE #11）；暂停 debug_demo.py:2 且 value=42（STATE #20）；继续后结束（STATE #31） |
| `wasm` | PASS | 158682 | WASM 沙箱：demo()=42，log=hello from wasm（STATE #19，面板可见） |
| `notebook` | PASS | 154481 | Notebook：3 单元、输出 42 + hello notebook（STATE #17，面板可见） |
| `ime` | PASS | 135596 | IME 预编辑：STATE.ime.preedit=にほんご（STATE #15，正文光标处绘制） |
| `projectsearch` | PASS | 122993 | 项目搜索：hits=2、cached=2（STATE #3） |
| `schemes` | PASS | 123238 | 方案面板：显示「演示方案」（STATE #5，面板可见） |
| `hunks` | PASS | 160075 | 逐块对比：面板显示 diff（STATE #19，modified=True） |
| `merge` | PASS | 143034 | 三路合并：结果含 theirs 的 value = 99（STATE #12） |
| `longline` | PASS | 172082 | 长行：20000 字符单行，frame_vertices=2274（STATE #1） |
| `treeops` | PASS | 118022 | 侧栏新建文件：出现 untitled.txt（STATE #11） |
| `contentpanel` | PASS | 122233 | 内容面板：大纲显示 compute（STATE #21） |
| `contentclick` | PASS | 122649 | 内容面板点击：跳到大纲条目 compute（STATE #20） |
| `tabclose` | PASS | 107999 | 标签关闭按钮：点击 × 后回到未命名（STATE #10） |
