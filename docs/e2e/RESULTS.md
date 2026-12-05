# E2E 结果（自动生成）

- 日志：`run.log`
- 时间：2026-12-06 02:20
- 结果：**45/45 通过**

| 用例 | 结果 | 字节 | 断言 / 错误 |
|---|---|---|---|
| `startup` | PASS | 869246 | center_nonwhite=1.0000 |
| `menu` | PASS | 884010 | center_nonwhite=1.0000 |
| `settings` | PASS | 805827 | center_nonwhite=1.0000 |
| `find` | PASS | 864647 | 查找自动完成：total=49，全程没有点击 |
| `terminal` | PASS | 656650 | center_nonwhite=1.0000 |
| `panel` | PASS | 862953 | center_nonwhite=1.0000 |
| `folding` | PASS | 125314 | folded=1，gutter=1,5,6,7,8 |
| `git` | PASS | 124045 | 提交 'e2e commit'，状态栏 '⎇ master'，工作区干净 |
| `multicursor` | PASS | 116102 | 两行同改（STATE #16），一步撤销且 modified 回 false（STATE #21） |
| `settingskeys` | PASS | 860105 | 设置模态键盘：打开（STATE #8）→ 格式化保存开（STATE #11）→ 关闭（STATE #13），正文未被修改 |
| `altclick` | PASS | 120687 | Alt+点击新增光标（行 0,2，STATE #7），两行同改（STATE #8） |
| `foldclick` | PASS | 130653 | 点行号槽折叠（行号 1..6，STATE #7），再点展开（行号 1..8，STATE #8） |
| `gitdiff` | PASS | 157793 | 面板显示 git diff（STATE #20，+++ b/diff_case.py） |
| `altdrag` | PASS | 122723 | Alt+拖拽 3 行矩形选区（STATE #10），输入后 aZa/bZb/cZc（STATE #12） |
| `scissor` | PASS | 860328 | scissor 生效：clip=1584/1882，body=192..8406；区域 ink=0.0693 / 0.0000 / 0.1124 / 0.3634 |
| `debug` | PASS | 146975 | 断点行 2（STATE #8）；暂停 debug_demo.py:2 且 value=42（STATE #17）；继续后结束（STATE #28） |
| `wasm` | PASS | 162679 | WASM 沙箱：demo()=42，log=hello from wasm（STATE #16，面板可见） |
| `notebook` | PASS | 158475 | Notebook：3 单元、输出 42 + hello notebook（STATE #17，面板可见） |
| `notebookopen` | PASS | 158550 | Notebook：3 单元、输出 42 + hello notebook（STATE #16，面板可见） |
| `ime` | PASS | 139697 | IME 预编辑：STATE.ime.preedit=にほんご（STATE #15，正文光标处绘制） |
| `projectsearch` | PASS | 126740 | 项目搜索：hits=2、cached=2（STATE #3） |
| `schemes` | PASS | 126890 | 方案面板：显示「演示方案」（STATE #5，面板可见） |
| `schemeexport` | PASS | 127715 | 导出方案 + 目录列表：scheme-demo.json（STATE #20） |
| `hunks` | PASS | 163963 | 逐块对比：面板显示 diff（STATE #15，modified=True） |
| `merge` | PASS | 147120 | 三路合并：结果含 theirs 的 value = 99（STATE #11） |
| `longline` | PASS | 176416 | 长行：20000 字符单行，frame_vertices=2274（STATE #1） |
| `treeops` | PASS | 122330 | 侧栏新建文件：出现 untitled.txt（STATE #11） |
| `tabdrag` | PASS | 138537 | 标签拖拽：顺序变为「未命名, debug_demo.py」（STATE #9） |
| `about` | PASS | 804987 | 关于模态已打开（STATE #8） |
| `runs` | PASS | 127429 | 运行记录面板：运行记录 (1)  ↑↓ 选择  Enter 详情  Esc 关闭（STATE #4） |
| `runsdelete` | PASS | 137022 | 运行记录删除：标题变为 运行记录 (0)  ↑↓ 选择  Enter 详情  Esc 关闭（STATE #5） |
| `encoding` | PASS | 116429 | 编码切换：UTF-8 重开成功（STATE #18） |
| `shortcuts` | PASS | 814430 | 快捷键模态已打开（STATE #10） |
| `runsdetail` | PASS | 138852 | 运行详情：id + duration 已显示（STATE #6） |
| `runsexport` | PASS | 144455 | 已导出运行记录（STATE #12） |
| `debugcond` | PASS | 138154 | 条件断点：第 1 行条件为 x（STATE #21） |
| `debugattach` | PASS | 171847 | 调试附加：暂停在 compute:1（STATE #16） |
| `debugattachtcp` | PASS | 171282 | TCP attach：暂停在 tcp.py:1（STATE #17） |
| `debugthreads` | PASS | 173987 | 调试线程切换：thread_id=2，帧=worker（STATE #18） |
| `debugcondclear` | PASS | 139415 | 条件断点已清除、断点行仍保留（STATE #37） |
| `debugwatch` | PASS | 172626 | 调试求值：x = 42（STATE #29） |
| `sidebarmenu` | PASS | 122114 | 侧栏右键菜单：新建文件成功（STATE #2） |
| `contentpanel` | PASS | 126298 | 内容面板：大纲显示 compute（STATE #17） |
| `contentclick` | PASS | 126154 | 内容面板点击：跳到大纲条目 compute（STATE #18） |
| `tabclose` | PASS | 111053 | 标签关闭按钮：点击 × 后回到未命名（STATE #7） |
