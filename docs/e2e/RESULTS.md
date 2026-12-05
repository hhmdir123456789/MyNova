# E2E 结果（自动生成）

- 日志：`run.log`
- 时间：2026-12-06 04:48
- 结果：**51/51 通过**

| 用例 | 结果 | 字节 | 断言 / 错误 |
|---|---|---|---|
| `startup` | PASS | 856368 | center_nonwhite=1.0000 |
| `menu` | PASS | 880248 | center_nonwhite=1.0000 |
| `settings` | PASS | 801873 | center_nonwhite=1.0000 |
| `find` | PASS | 860942 | 查找自动完成：total=53，全程没有点击 |
| `terminal` | PASS | 652874 | center_nonwhite=1.0000 |
| `panel` | PASS | 859581 | center_nonwhite=1.0000 |
| `folding` | PASS | 121593 | folded=1，gutter=1,5,6,7,8 |
| `git` | PASS | 120209 | 提交 'e2e commit'，状态栏 '⎇ master'，工作区干净 |
| `multicursor` | PASS | 112415 | 两行同改（STATE #15），一步撤销且 modified 回 false（STATE #20） |
| `settingskeys` | PASS | 856581 | 设置模态键盘：打开（STATE #9）→ 格式化保存开（STATE #12）→ 关闭（STATE #14），正文未被修改 |
| `altclick` | PASS | 117055 | Alt+点击新增光标（行 0,2，STATE #8），两行同改（STATE #9） |
| `foldclick` | PASS | 126846 | 点行号槽折叠（行号 1..6，STATE #7），再点展开（行号 1..8，STATE #8） |
| `gitdiff` | PASS | 154310 | 面板显示 git diff（STATE #21，+++ b/diff_case.py） |
| `altdrag` | PASS | 119065 | Alt+拖拽 3 行矩形选区（STATE #9），输入后 aZa/bZb/cZc（STATE #11） |
| `scissor` | PASS | 856369 | scissor 生效：clip=1584/1882，body=192..8406；区域 ink=0.0693 / 0.0000 / 0.1121 / 0.3641 |
| `debug` | PASS | 143586 | 断点行 2（STATE #9）；暂停 debug_demo.py:2 且 value=42（STATE #18）；继续后结束（STATE #29） |
| `wasm` | PASS | 159149 | WASM 沙箱：demo()=42，log=hello from wasm（STATE #15，面板可见） |
| `notebook` | PASS | 165854 | Notebook：3 单元、输出 42 + hello notebook（STATE #16，面板可见） |
| `notebookopen` | PASS | 168823 | Notebook：3 单元、输出 42 + hello notebook（STATE #16，面板可见） |
| `notebookpercent` | PASS | 170222 | Notebook：3 单元、输出 42 + hello notebook（STATE #17，面板可见） |
| `notebooksavepy` | PASS | 173387 | 另存 .py：C:\Users\86545\AppData\Local\Temp\mynova-e2e-savepy.py 含 cell 标记与内容 |
| `notebookexport` | PASS | 171259 | 导出 .ipynb：nbformat=4、3 cells |
| `notebooksidecar` | PASS | 289771 | Notebook sidecar：C:\Users\86545\AppData\Local\Temp\mynova-notebook-sidecar-9883ae0a9e1b496ea509107bb927652f\.mynova\notebook\demo\outputs.json |
| `notebookcells` | PASS | 168610 | Notebook cell UI：选中第 3 个 cell 并执行（STATE #102） |
| `notebookedit` | PASS | 175270 | cell 增删：count=2、selected=1（STATE #318） |
| `ime` | PASS | 136265 | IME 预编辑：STATE.ime.preedit=にほんご（STATE #14，正文光标处绘制） |
| `projectsearch` | PASS | 123193 | 项目搜索：hits=2、cached=2（STATE #3） |
| `schemes` | PASS | 123118 | 方案面板：显示「演示方案」（STATE #5，面板可见） |
| `schemeexport` | PASS | 124335 | 导出方案 + 目录列表：scheme-demo.json（STATE #20） |
| `hunks` | PASS | 160165 | 逐块对比：面板显示 diff（STATE #15，modified=True） |
| `merge` | PASS | 143571 | 三路合并：结果含 theirs 的 value = 99（STATE #11） |
| `longline` | PASS | 172678 | 长行：20000 字符单行，frame_vertices=2274（STATE #1） |
| `treeops` | PASS | 118615 | 侧栏新建文件：出现 untitled.txt（STATE #10） |
| `tabdrag` | PASS | 135117 | 标签拖拽：顺序变为「未命名, debug_demo.py」（STATE #9） |
| `about` | PASS | 801306 | 关于模态已打开（STATE #7） |
| `runs` | PASS | 124238 | 运行记录面板：运行记录 (1)  ↑↓ 选择  Enter 详情  Esc 关闭（STATE #4） |
| `runsdelete` | PASS | 133211 | 运行记录删除：标题变为 运行记录 (0)  ↑↓ 选择  Enter 详情  Esc 关闭（STATE #5） |
| `encoding` | PASS | 112744 | 编码切换：UTF-8 重开成功（STATE #19） |
| `shortcuts` | PASS | 810453 | 快捷键模态已打开（STATE #9） |
| `runsdetail` | PASS | 135353 | 运行详情：id + duration 已显示（STATE #6） |
| `runsexport` | PASS | 140129 | 已导出运行记录（STATE #12） |
| `debugcond` | PASS | 134475 | 条件断点：第 1 行条件为 x（STATE #20） |
| `debugattach` | PASS | 168307 | 调试附加：暂停在 compute:1（STATE #14） |
| `debugattachtcp` | PASS | 167598 | TCP attach：暂停在 tcp.py:1（STATE #16） |
| `debugthreads` | PASS | 170278 | 调试线程切换：thread_id=2，帧=worker（STATE #18） |
| `debugcondclear` | PASS | 135800 | 条件断点已清除、断点行仍保留（STATE #37） |
| `debugwatch` | PASS | 169154 | 调试求值：x = 42（STATE #30） |
| `sidebarmenu` | PASS | 118577 | 侧栏右键菜单：新建文件成功（STATE #2） |
| `contentpanel` | PASS | 122859 | 内容面板：大纲显示 compute（STATE #17） |
| `contentclick` | PASS | 119368 | 内容面板点击：跳到大纲条目 compute（STATE #18） |
| `tabclose` | PASS | 107513 | 标签关闭按钮：点击 × 后回到未命名（STATE #7） |
