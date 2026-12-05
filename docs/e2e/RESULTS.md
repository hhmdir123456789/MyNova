# E2E 结果（自动生成）

- 日志：`run.log`
- 时间：2026-12-05 18:25
- 结果：**41/41 通过**

| 用例 | 结果 | 字节 | 断言 / 错误 |
|---|---|---|---|
| `startup` | PASS | 857627 | center_nonwhite=1.0000 |
| `menu` | PASS | 860702 | center_nonwhite=1.0000 |
| `settings` | PASS | 802971 | center_nonwhite=1.0000 |
| `find` | PASS | 861383 | 查找自动完成：total=44，全程没有点击 |
| `terminal` | PASS | 653377 | center_nonwhite=1.0000 |
| `panel` | PASS | 860048 | center_nonwhite=1.0000 |
| `folding` | PASS | 122832 | folded=1，gutter=1,5,6,7,8 |
| `git` | PASS | 120992 | 提交 'e2e commit'，状态栏 '⎇ master'，工作区干净 |
| `multicursor` | PASS | 113231 | 两行同改（STATE #21），一步撤销且 modified 回 false（STATE #26） |
| `settingskeys` | PASS | 857613 | 设置模态键盘：打开（STATE #8）→ 格式化保存开（STATE #11）→ 关闭（STATE #13），正文未被修改 |
| `altclick` | PASS | 117209 | Alt+点击新增光标（行 0,2，STATE #8），两行同改（STATE #9） |
| `foldclick` | PASS | 127254 | 点行号槽折叠（行号 1..6，STATE #9），再点展开（行号 1..8，STATE #10） |
| `gitdiff` | PASS | 154935 | 面板显示 git diff（STATE #21，+++ b/diff_case.py） |
| `altdrag` | PASS | 120300 | Alt+拖拽 3 行矩形选区（STATE #12），输入后 aZa/bZb/cZc（STATE #14） |
| `scissor` | PASS | 857019 | scissor 生效：clip=1584/1882，body=192..8406；区域 ink=0.0693 / 0.0000 / 0.1125 / 0.3638 |
| `debug` | PASS | 144342 | 断点行 2（STATE #9）；暂停 debug_demo.py:2 且 value=42（STATE #18）；继续后结束（STATE #29） |
| `wasm` | PASS | 160236 | WASM 沙箱：demo()=42，log=hello from wasm（STATE #16，面板可见） |
| `notebook` | PASS | 155319 | Notebook：3 单元、输出 42 + hello notebook（STATE #14，面板可见） |
| `ime` | PASS | 136654 | IME 预编辑：STATE.ime.preedit=にほんご（STATE #12，正文光标处绘制） |
| `projectsearch` | PASS | 123225 | 项目搜索：hits=2、cached=2（STATE #3） |
| `schemes` | PASS | 124111 | 方案面板：显示「演示方案」（STATE #6，面板可见） |
| `schemeexport` | PASS | 139603 | 已导出方案（STATE #15） |
| `hunks` | PASS | 160954 | 逐块对比：面板显示 diff（STATE #17，modified=True） |
| `merge` | PASS | 144464 | 三路合并：结果含 theirs 的 value = 99（STATE #12） |
| `longline` | PASS | 172977 | 长行：20000 字符单行，frame_vertices=2274（STATE #1） |
| `treeops` | PASS | 118964 | 侧栏新建文件：出现 untitled.txt（STATE #11） |
| `tabdrag` | PASS | 135406 | 标签拖拽：顺序变为「未命名, debug_demo.py」（STATE #14） |
| `about` | PASS | 802450 | 关于模态已打开（STATE #10） |
| `runs` | PASS | 124535 | 运行记录面板：运行记录 (1)  ↑↓ 选择  Enter 详情  Esc 关闭（STATE #4） |
| `runsdelete` | PASS | 134208 | 运行记录删除：标题变为 运行记录 (0)  ↑↓ 选择  Enter 详情  Esc 关闭（STATE #5） |
| `shortcuts` | PASS | 812354 | 快捷键模态已打开（STATE #8） |
| `runsdetail` | PASS | 135858 | 运行详情：id + duration 已显示（STATE #5） |
| `runsexport` | PASS | 140819 | 已导出运行记录（STATE #13） |
| `debugcond` | PASS | 135029 | 条件断点：第 1 行条件为 x（STATE #24） |
| `debugattach` | PASS | 168900 | 调试附加：暂停在 compute:1（STATE #23） |
| `debugthreads` | PASS | 170770 | 调试线程切换：thread_id=2，帧=worker（STATE #23） |
| `debugcondclear` | PASS | 136639 | 条件断点已清除、断点行仍保留（STATE #48） |
| `sidebarmenu` | PASS | 124158 | 侧栏右键菜单：新建文件成功（STATE #2） |
| `contentpanel` | PASS | 123748 | 内容面板：大纲显示 compute（STATE #23） |
| `contentclick` | PASS | 122888 | 内容面板点击：跳到大纲条目 compute（STATE #20） |
| `tabclose` | PASS | 108089 | 标签关闭按钮：点击 × 后回到未命名（STATE #12） |
