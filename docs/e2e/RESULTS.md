# E2E 结果（自动生成）

- 日志：`run.log`
- 时间：2026-12-06 02:01
- 结果：**44/44 通过**

| 用例 | 结果 | 字节 | 断言 / 错误 |
|---|---|---|---|
| `startup` | PASS | 859138 | center_nonwhite=1.0000 |
| `menu` | PASS | 882867 | center_nonwhite=1.0000 |
| `settings` | PASS | 804690 | center_nonwhite=1.0000 |
| `find` | PASS | 863791 | 查找自动完成：total=49，全程没有点击 |
| `terminal` | PASS | 655858 | center_nonwhite=1.0000 |
| `panel` | PASS | 861910 | center_nonwhite=1.0000 |
| `folding` | PASS | 124127 | folded=1，gutter=1,5,6,7,8 |
| `git` | PASS | 123081 | 提交 'e2e commit'，状态栏 '⎇ master'，工作区干净 |
| `multicursor` | PASS | 115203 | 两行同改（STATE #13），一步撤销且 modified 回 false（STATE #18） |
| `settingskeys` | PASS | 859191 | 设置模态键盘：打开（STATE #9）→ 格式化保存开（STATE #12）→ 关闭（STATE #14），正文未被修改 |
| `altclick` | PASS | 119581 | Alt+点击新增光标（行 0,2，STATE #5），两行同改（STATE #6） |
| `foldclick` | PASS | 129505 | 点行号槽折叠（行号 1..6，STATE #4），再点展开（行号 1..8，STATE #5） |
| `gitdiff` | PASS | 156838 | 面板显示 git diff（STATE #18，+++ b/diff_case.py） |
| `altdrag` | PASS | 121771 | Alt+拖拽 3 行矩形选区（STATE #6），输入后 aZa/bZb/cZc（STATE #8） |
| `scissor` | PASS | 859328 | scissor 生效：clip=1584/1882，body=192..8406；区域 ink=0.0693 / 0.0000 / 0.1124 / 0.3626 |
| `debug` | PASS | 146141 | 断点行 2（STATE #5）；暂停 debug_demo.py:2 且 value=42（STATE #14）；继续后结束（STATE #25） |
| `wasm` | PASS | 161666 | WASM 沙箱：demo()=42，log=hello from wasm（STATE #13，面板可见） |
| `notebook` | PASS | 157705 | Notebook：3 单元、输出 42 + hello notebook（STATE #14，面板可见） |
| `notebookopen` | PASS | 157571 | Notebook：3 单元、输出 42 + hello notebook（STATE #13，面板可见） |
| `ime` | PASS | 138850 | IME 预编辑：STATE.ime.preedit=にほんご（STATE #12，正文光标处绘制） |
| `projectsearch` | PASS | 125639 | 项目搜索：hits=2、cached=2（STATE #3） |
| `schemes` | PASS | 125807 | 方案面板：显示「演示方案」（STATE #6，面板可见） |
| `schemeexport` | PASS | 127128 | 导出方案 + 目录列表：scheme-demo.json（STATE #21） |
| `hunks` | PASS | 163130 | 逐块对比：面板显示 diff（STATE #13，modified=True） |
| `merge` | PASS | 146277 | 三路合并：结果含 theirs 的 value = 99（STATE #9） |
| `longline` | PASS | 175466 | 长行：20000 字符单行，frame_vertices=2274（STATE #1） |
| `treeops` | PASS | 121123 | 侧栏新建文件：出现 untitled.txt（STATE #11） |
| `tabdrag` | PASS | 134385 | 标签拖拽：顺序变为「未命名, debug_demo.py」（STATE #6） |
| `about` | PASS | 804002 | 关于模态已打开（STATE #7） |
| `runs` | PASS | 126675 | 运行记录面板：运行记录 (1)  ↑↓ 选择  Enter 详情  Esc 关闭（STATE #4） |
| `runsdelete` | PASS | 136234 | 运行记录删除：标题变为 运行记录 (0)  ↑↓ 选择  Enter 详情  Esc 关闭（STATE #5） |
| `shortcuts` | PASS | 813629 | 快捷键模态已打开（STATE #7） |
| `runsdetail` | PASS | 137933 | 运行详情：id + duration 已显示（STATE #6） |
| `runsexport` | PASS | 143435 | 已导出运行记录（STATE #13） |
| `debugcond` | PASS | 137286 | 条件断点：第 1 行条件为 x（STATE #17） |
| `debugattach` | PASS | 167882 | 调试附加：暂停在 compute:1（STATE #13） |
| `debugattachtcp` | PASS | 170474 | TCP attach：暂停在 tcp.py:1（STATE #14） |
| `debugthreads` | PASS | 172935 | 调试线程切换：thread_id=2，帧=worker（STATE #17） |
| `debugcondclear` | PASS | 138607 | 条件断点已清除、断点行仍保留（STATE #32） |
| `debugwatch` | PASS | 171805 | 调试求值：x = 42（STATE #27） |
| `sidebarmenu` | PASS | 121066 | 侧栏右键菜单：新建文件成功（STATE #2） |
| `contentpanel` | PASS | 125371 | 内容面板：大纲显示 compute（STATE #14） |
| `contentclick` | PASS | 125165 | 内容面板点击：跳到大纲条目 compute（STATE #16） |
| `tabclose` | PASS | 110050 | 标签关闭按钮：点击 × 后回到未命名（STATE #6） |
