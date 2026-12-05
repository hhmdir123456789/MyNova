# E2E 结果（自动生成）

- 日志：`run.log`
- 时间：2026-12-06 01:45
- 结果：**44/44 通过**

| 用例 | 结果 | 字节 | 断言 / 错误 |
|---|---|---|---|
| `startup` | PASS | 859010 | center_nonwhite=1.0000 |
| `menu` | PASS | 882843 | center_nonwhite=1.0000 |
| `settings` | PASS | 804654 | center_nonwhite=1.0000 |
| `find` | PASS | 863688 | 查找自动完成：total=49，全程没有点击 |
| `terminal` | PASS | 655645 | center_nonwhite=1.0000 |
| `panel` | PASS | 862068 | center_nonwhite=1.0000 |
| `folding` | PASS | 124193 | folded=1，gutter=1,5,6,7,8 |
| `git` | PASS | 122893 | 提交 'e2e commit'，状态栏 '⎇ master'，工作区干净 |
| `multicursor` | PASS | 115108 | 两行同改（STATE #16），一步撤销且 modified 回 false（STATE #21） |
| `settingskeys` | PASS | 859237 | 设置模态键盘：打开（STATE #9）→ 格式化保存开（STATE #12）→ 关闭（STATE #14），正文未被修改 |
| `altclick` | PASS | 119671 | Alt+点击新增光标（行 0,2，STATE #7），两行同改（STATE #8） |
| `foldclick` | PASS | 129417 | 点行号槽折叠（行号 1..6，STATE #6），再点展开（行号 1..8，STATE #7） |
| `gitdiff` | PASS | 156806 | 面板显示 git diff（STATE #21，+++ b/diff_case.py） |
| `altdrag` | PASS | 121723 | Alt+拖拽 3 行矩形选区（STATE #11），输入后 aZa/bZb/cZc（STATE #13） |
| `scissor` | PASS | 859311 | scissor 生效：clip=1584/1882，body=192..8406；区域 ink=0.0693 / 0.0000 / 0.1124 / 0.3630 |
| `debug` | PASS | 146090 | 断点行 2（STATE #8）；暂停 debug_demo.py:2 且 value=42（STATE #17）；继续后结束（STATE #28） |
| `wasm` | PASS | 161538 | WASM 沙箱：demo()=42，log=hello from wasm（STATE #16，面板可见） |
| `notebook` | PASS | 157471 | Notebook：3 单元、输出 42 + hello notebook（STATE #16，面板可见） |
| `notebookopen` | PASS | 157449 | Notebook：3 单元、输出 42 + hello notebook（STATE #17，面板可见） |
| `ime` | PASS | 138924 | IME 预编辑：STATE.ime.preedit=にほんご（STATE #15，正文光标处绘制） |
| `projectsearch` | PASS | 125717 | 项目搜索：hits=2、cached=2（STATE #3） |
| `schemes` | PASS | 125713 | 方案面板：显示「演示方案」（STATE #5，面板可见） |
| `schemeexport` | PASS | 127091 | 导出方案 + 目录列表：scheme-demo.json（STATE #21） |
| `hunks` | PASS | 162841 | 逐块对比：面板显示 diff（STATE #15，modified=True） |
| `merge` | PASS | 146146 | 三路合并：结果含 theirs 的 value = 99（STATE #11） |
| `longline` | PASS | 175301 | 长行：20000 字符单行，frame_vertices=2274（STATE #1） |
| `treeops` | PASS | 121183 | 侧栏新建文件：出现 untitled.txt（STATE #11） |
| `tabdrag` | PASS | 137662 | 标签拖拽：顺序变为「未命名, debug_demo.py」（STATE #9） |
| `about` | PASS | 804236 | 关于模态已打开（STATE #8） |
| `runs` | PASS | 126612 | 运行记录面板：运行记录 (1)  ↑↓ 选择  Enter 详情  Esc 关闭（STATE #4） |
| `runsdelete` | PASS | 135972 | 运行记录删除：标题变为 运行记录 (0)  ↑↓ 选择  Enter 详情  Esc 关闭（STATE #5） |
| `shortcuts` | PASS | 813372 | 快捷键模态已打开（STATE #6） |
| `runsdetail` | PASS | 138054 | 运行详情：id + duration 已显示（STATE #5） |
| `runsexport` | PASS | 143261 | 已导出运行记录（STATE #13） |
| `debugcond` | PASS | 137241 | 条件断点：第 1 行条件为 x（STATE #18） |
| `debugattach` | PASS | 171153 | 调试附加：暂停在 compute:1（STATE #13） |
| `debugattachtcp` | PASS | 170265 | TCP attach：暂停在 tcp.py:1（STATE #13） |
| `debugthreads` | PASS | 172866 | 调试线程切换：thread_id=2，帧=worker（STATE #15） |
| `debugcondclear` | PASS | 138373 | 条件断点已清除、断点行仍保留（STATE #34） |
| `debugwatch` | PASS | 171586 | 调试求值：x = 42（STATE #27） |
| `sidebarmenu` | PASS | 121003 | 侧栏右键菜单：新建文件成功（STATE #2） |
| `contentpanel` | PASS | 125164 | 内容面板：大纲显示 compute（STATE #15） |
| `contentclick` | PASS | 125101 | 内容面板点击：跳到大纲条目 compute（STATE #15） |
| `tabclose` | PASS | 110147 | 标签关闭按钮：点击 × 后回到未命名（STATE #6） |
