# E2E 结果（自动生成）

- 日志：`run.log`
- 时间：2026-12-05 13:31
- 结果：**28/28 通过**

| 用例 | 结果 | 字节 | 断言 / 错误 |
|---|---|---|---|
| `startup` | PASS | 865514 | center_nonwhite=1.0000 |
| `menu` | PASS | 880773 | center_nonwhite=1.0000 |
| `settings` | PASS | 802801 | center_nonwhite=1.0000 |
| `find` | PASS | 860714 | 查找自动完成：total=42，全程没有点击 |
| `terminal` | PASS | 652699 | center_nonwhite=1.0000 |
| `panel` | PASS | 859466 | center_nonwhite=1.0000 |
| `folding` | PASS | 121899 | folded=1，gutter=1,5,6,7,8 |
| `git` | PASS | 120268 | 提交 'e2e commit'，状态栏 '⎇ master'，工作区干净 |
| `multicursor` | PASS | 111734 | 两行同改（STATE #19），一步撤销且 modified 回 false（STATE #24） |
| `settingskeys` | PASS | 856217 | 设置模态键盘：打开（STATE #11）→ 格式化保存开（STATE #14）→ 关闭（STATE #16），正文未被修改 |
| `altclick` | PASS | 116954 | Alt+点击新增光标（行 0,2，STATE #10），两行同改（STATE #11） |
| `foldclick` | PASS | 126989 | 点行号槽折叠（行号 1..6，STATE #8），再点展开（行号 1..8，STATE #9） |
| `gitdiff` | PASS | 154063 | 面板显示 git diff（STATE #21，+++ b/diff_case.py） |
| `altdrag` | PASS | 119386 | Alt+拖拽 3 行矩形选区（STATE #13），输入后 aZa/bZb/cZc（STATE #15） |
| `scissor` | PASS | 856865 | scissor 生效：clip=1584/1882，body=192..8406；区域 ink=0.0693 / 0.0000 / 0.1124 / 0.3648 |
| `debug` | PASS | 142980 | 断点行 2（STATE #10）；暂停 debug_demo.py:2 且 value=42（STATE #19）；继续后结束（STATE #30） |
| `wasm` | PASS | 158625 | WASM 沙箱：demo()=42，log=hello from wasm（STATE #18，面板可见） |
| `notebook` | PASS | 154482 | Notebook：3 单元、输出 42 + hello notebook（STATE #20，面板可见） |
| `ime` | PASS | 135687 | IME 预编辑：STATE.ime.preedit=にほんご（STATE #16，正文光标处绘制） |
| `projectsearch` | PASS | 123102 | 项目搜索：hits=2、cached=2（STATE #3） |
| `schemes` | PASS | 123166 | 方案面板：显示「演示方案」（STATE #5，面板可见） |
| `hunks` | PASS | 160096 | 逐块对比：面板显示 diff（STATE #18，modified=True） |
| `merge` | PASS | 142980 | 三路合并：结果含 theirs 的 value = 99（STATE #15） |
| `longline` | PASS | 172096 | 长行：20000 字符单行，frame_vertices=2274（STATE #1） |
| `treeops` | PASS | 118059 | 侧栏新建文件：出现 untitled.txt（STATE #11） |
| `contentpanel` | PASS | 122260 | 内容面板：大纲显示 compute（STATE #20） |
| `contentclick` | PASS | 122597 | 内容面板点击：跳到大纲条目 compute（STATE #21） |
| `tabclose` | PASS | 107857 | 标签关闭按钮：点击 × 后回到未命名（STATE #11） |
