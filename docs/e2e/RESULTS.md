# E2E 结果（自动生成）

- 日志：`run.log`
- 时间：2026-12-06 00:47
- 结果：**43/43 通过**

| 用例 | 结果 | 字节 | 断言 / 错误 |
|---|---|---|---|
| `startup` | PASS | 878022 | center_nonwhite=1.0000 |
| `menu` | PASS | 902504 | center_nonwhite=1.0000 |
| `settings` | PASS | 824573 | center_nonwhite=1.0000 |
| `find` | PASS | 883269 | 查找自动完成：total=47，全程没有点击 |
| `terminal` | PASS | 675218 | center_nonwhite=1.0000 |
| `panel` | PASS | 878594 | center_nonwhite=1.0000 |
| `folding` | PASS | 145095 | folded=1，gutter=1,5,6,7,8 |
| `git` | PASS | 143816 | 提交 'e2e commit'，状态栏 '⎇ master'，工作区干净 |
| `multicursor` | PASS | 135592 | 两行同改（STATE #13），一步撤销且 modified 回 false（STATE #18） |
| `settingskeys` | PASS | 878829 | 设置模态键盘：打开（STATE #7）→ 格式化保存开（STATE #10）→ 关闭（STATE #12），正文未被修改 |
| `altclick` | PASS | 140376 | Alt+点击新增光标（行 0,2，STATE #5），两行同改（STATE #6） |
| `foldclick` | PASS | 150163 | 点行号槽折叠（行号 1..6，STATE #4），再点展开（行号 1..8，STATE #5） |
| `gitdiff` | PASS | 173874 | 面板显示 git diff（STATE #17，+++ b/diff_case.py） |
| `altdrag` | PASS | 142356 | Alt+拖拽 3 行矩形选区（STATE #6），输入后 aZa/bZb/cZc（STATE #8） |
| `scissor` | PASS | 878809 | scissor 生效：clip=1584/1882，body=192..8406；区域 ink=0.0693 / 0.0000 / 0.1125 / 0.3630 |
| `debug` | PASS | 166753 | 断点行 2（STATE #6）；暂停 debug_demo.py:2 且 value=42（STATE #15）；继续后结束（STATE #26） |
| `wasm` | PASS | 182099 | WASM 沙箱：demo()=42，log=hello from wasm（STATE #13，面板可见） |
| `notebook` | PASS | 178035 | Notebook：3 单元、输出 42 + hello notebook（STATE #15，面板可见） |
| `ime` | PASS | 159426 | IME 预编辑：STATE.ime.preedit=にほんご（STATE #13，正文光标处绘制） |
| `projectsearch` | PASS | 146410 | 项目搜索：hits=2、cached=2（STATE #3） |
| `schemes` | PASS | 142999 | 方案面板：显示「演示方案」（STATE #6，面板可见） |
| `schemeexport` | PASS | 144507 | 导出方案 + 目录列表：scheme-demo.json（STATE #23） |
| `hunks` | PASS | 183679 | 逐块对比：面板显示 diff（STATE #14，modified=True） |
| `merge` | PASS | 163623 | 三路合并：结果含 theirs 的 value = 99（STATE #8） |
| `longline` | PASS | 196012 | 长行：20000 字符单行，frame_vertices=2274（STATE #1） |
| `treeops` | PASS | 138582 | 侧栏新建文件：出现 untitled.txt（STATE #11） |
| `tabdrag` | PASS | 155094 | 标签拖拽：顺序变为「未命名, debug_demo.py」（STATE #5） |
| `about` | PASS | 875677 | 关于模态已打开（STATE #3） |
| `runs` | PASS | 144064 | 运行记录面板：运行记录 (1)  ↑↓ 选择  Enter 详情  Esc 关闭（STATE #5） |
| `runsdelete` | PASS | 156648 | 运行记录删除：标题变为 运行记录 (0)  ↑↓ 选择  Enter 详情  Esc 关闭（STATE #5） |
| `shortcuts` | PASS | 833310 | 快捷键模态已打开（STATE #8） |
| `runsdetail` | PASS | 155172 | 运行详情：id + duration 已显示（STATE #6） |
| `runsexport` | PASS | 163845 | 已导出运行记录（STATE #14） |
| `debugcond` | PASS | 157926 | 条件断点：第 1 行条件为 x（STATE #18） |
| `debugattach` | PASS | 188391 | 调试附加：暂停在 compute:1（STATE #14） |
| `debugattachtcp` | PASS | 187858 | TCP attach：暂停在 tcp.py:1（STATE #15） |
| `debugthreads` | PASS | 193505 | 调试线程切换：thread_id=2，帧=worker（STATE #14） |
| `debugcondclear` | PASS | 159136 | 条件断点已清除、断点行仍保留（STATE #35） |
| `debugwatch` | PASS | 192016 | 调试求值：x = 42（STATE #27） |
| `sidebarmenu` | PASS | 141655 | 侧栏右键菜单：新建文件成功（STATE #2） |
| `contentpanel` | PASS | 145959 | 内容面板：大纲显示 compute（STATE #14） |
| `contentclick` | PASS | 145789 | 内容面板点击：跳到大纲条目 compute（STATE #16） |
| `tabclose` | PASS | 130967 | 标签关闭按钮：点击 × 后回到未命名（STATE #5） |
