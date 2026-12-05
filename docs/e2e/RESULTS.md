# E2E 结果（自动生成）

- 日志：`run.log`
- 时间：2026-12-06 05:59
- 结果：**53/53 通过**

| 用例 | 结果 | 字节 | 断言 / 错误 |
|---|---|---|---|
| `startup` | PASS | 856834 | center_nonwhite=1.0000 |
| `menu` | PASS | 880529 | center_nonwhite=1.0000 |
| `settings` | PASS | 802091 | center_nonwhite=1.0000 |
| `find` | PASS | 861030 | 查找自动完成：total=53，全程没有点击 |
| `terminal` | PASS | 649709 | center_nonwhite=1.0000 |
| `panel` | PASS | 859644 | center_nonwhite=1.0000 |
| `folding` | PASS | 121613 | folded=1，gutter=1,5,6,7,8 |
| `git` | PASS | 120363 | 提交 'e2e commit'，状态栏 '⎇ master'，工作区干净 |
| `multicursor` | PASS | 112403 | 两行同改（STATE #15），一步撤销且 modified 回 false（STATE #20） |
| `settingskeys` | PASS | 856474 | 设置模态键盘：打开（STATE #8）→ 格式化保存开（STATE #11）→ 关闭（STATE #13），正文未被修改 |
| `altclick` | PASS | 116950 | Alt+点击新增光标（行 0,2，STATE #7），两行同改（STATE #8） |
| `foldclick` | PASS | 126790 | 点行号槽折叠（行号 1..6，STATE #7），再点展开（行号 1..8，STATE #8） |
| `gitdiff` | PASS | 154167 | 面板显示 git diff（STATE #19，+++ b/diff_case.py） |
| `altdrag` | PASS | 118999 | Alt+拖拽 3 行矩形选区（STATE #11），输入后 aZa/bZb/cZc（STATE #13） |
| `scissor` | PASS | 856579 | scissor 生效：clip=1584/1882，body=192..8406；区域 ink=0.0693 / 0.0000 / 0.1121 / 0.3646 |
| `debug` | PASS | 143304 | 断点行 2（STATE #9）；暂停 debug_demo.py:2 且 value=42（STATE #18）；继续后结束（STATE #29） |
| `wasm` | PASS | 158986 | WASM 沙箱：demo()=42，log=hello from wasm（STATE #19，面板可见） |
| `notebook` | PASS | 165777 | Notebook：3 单元、输出 42 + hello notebook（STATE #16，面板可见） |
| `notebookopen` | PASS | 168868 | Notebook：3 单元、输出 42 + hello notebook（STATE #16，面板可见） |
| `notebookpercent` | PASS | 170358 | Notebook：3 单元、输出 42 + hello notebook（STATE #16，面板可见） |
| `notebooksavepy` | PASS | 173276 | 另存 .py：C:\Users\86545\AppData\Local\Temp\mynova-e2e-savepy.py 含 cell 标记与内容 |
| `notebookexport` | PASS | 171082 | 导出 .ipynb：nbformat=4、3 cells |
| `notebooksidecar` | PASS | 290159 | Notebook sidecar：C:\Users\86545\AppData\Local\Temp\mynova-notebook-sidecar-02191613b3334c9e802a673648c6800f\.mynova\notebook\demo\outputs.json |
| `notebookcells` | PASS | 168445 | Notebook cell UI：选中第 3 个 cell 并执行（STATE #102） |
| `notebookedit` | PASS | 175255 | cell 增删：count=2、selected=1（STATE #318） |
| `notebookcelledit` | PASS | 150743 | cell 内联编辑：F2 + Ctrl+S 写回（STATE #117） |
| `notebookoutputs` | PASS | 161045 | 富输出：rich-42 展示、JS 省略（STATE #128） |
| `ime` | PASS | 136325 | IME 预编辑：STATE.ime.preedit=にほんご（STATE #14，正文光标处绘制） |
| `projectsearch` | PASS | 122991 | 项目搜索：hits=2、cached=2（STATE #3） |
| `schemes` | PASS | 123137 | 方案面板：显示「演示方案」（STATE #5，面板可见） |
| `schemeexport` | PASS | 124062 | 导出方案 + 目录列表：scheme-demo.json（STATE #18） |
| `hunks` | PASS | 160230 | 逐块对比：面板显示 diff（STATE #15，modified=True） |
| `merge` | PASS | 143565 | 三路合并：结果含 theirs 的 value = 99（STATE #11） |
| `longline` | PASS | 172791 | 长行：20000 字符单行，frame_vertices=2274（STATE #1） |
| `treeops` | PASS | 118491 | 侧栏新建文件：出现 untitled.txt（STATE #11） |
| `tabdrag` | PASS | 134706 | 标签拖拽：顺序变为「未命名, debug_demo.py」（STATE #9） |
| `about` | PASS | 801306 | 关于模态已打开（STATE #5） |
| `runs` | PASS | 123919 | 运行记录面板：运行记录 (1)  ↑↓ 选择  Enter 详情  Esc 关闭（STATE #4） |
| `runsdelete` | PASS | 133403 | 运行记录删除：标题变为 运行记录 (0)  ↑↓ 选择  Enter 详情  Esc 关闭（STATE #6） |
| `encoding` | PASS | 112667 | 编码切换：UTF-8 重开成功（STATE #16） |
| `shortcuts` | PASS | 810664 | 快捷键模态已打开（STATE #9） |
| `runsdetail` | PASS | 135301 | 运行详情：id + duration 已显示（STATE #5） |
| `runsexport` | PASS | 140794 | 已导出运行记录（STATE #12） |
| `debugcond` | PASS | 134495 | 条件断点：第 1 行条件为 x（STATE #17） |
| `debugattach` | PASS | 168583 | 调试附加：暂停在 compute:1（STATE #12） |
| `debugattachtcp` | PASS | 167883 | TCP attach：暂停在 tcp.py:1（STATE #14） |
| `debugthreads` | PASS | 170470 | 调试线程切换：thread_id=2，帧=worker（STATE #16） |
| `debugcondclear` | PASS | 135984 | 条件断点已清除、断点行仍保留（STATE #33） |
| `debugwatch` | PASS | 169220 | 调试求值：x = 42（STATE #26） |
| `sidebarmenu` | PASS | 118694 | 侧栏右键菜单：新建文件成功（STATE #2） |
| `contentpanel` | PASS | 122910 | 内容面板：大纲显示 compute（STATE #15） |
| `contentclick` | PASS | 122656 | 内容面板点击：跳到大纲条目 compute（STATE #16） |
| `tabclose` | PASS | 107553 | 标签关闭按钮：点击 × 后回到未命名（STATE #5） |
