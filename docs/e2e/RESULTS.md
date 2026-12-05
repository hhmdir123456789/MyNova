# E2E 结果（自动生成）

- 日志：`run.log`
- 时间：2026-12-06 05:36
- 结果：**53/53 通过**

| 用例 | 结果 | 字节 | 断言 / 错误 |
|---|---|---|---|
| `startup` | PASS | 856608 | center_nonwhite=1.0000 |
| `menu` | PASS | 880527 | center_nonwhite=1.0000 |
| `settings` | PASS | 802210 | center_nonwhite=1.0000 |
| `find` | PASS | 861117 | 查找自动完成：total=53，全程没有点击 |
| `terminal` | PASS | 653216 | center_nonwhite=1.0000 |
| `panel` | PASS | 859648 | center_nonwhite=1.0000 |
| `folding` | PASS | 121531 | folded=1，gutter=1,5,6,7,8 |
| `git` | PASS | 120192 | 提交 'e2e commit'，状态栏 '⎇ master'，工作区干净 |
| `multicursor` | PASS | 112435 | 两行同改（STATE #12），一步撤销且 modified 回 false（STATE #17） |
| `settingskeys` | PASS | 856903 | 设置模态键盘：打开（STATE #9）→ 格式化保存开（STATE #12）→ 关闭（STATE #14），正文未被修改 |
| `altclick` | PASS | 117103 | Alt+点击新增光标（行 0,2，STATE #6），两行同改（STATE #7） |
| `foldclick` | PASS | 126988 | 点行号槽折叠（行号 1..6，STATE #5），再点展开（行号 1..8，STATE #6） |
| `gitdiff` | PASS | 154167 | 面板显示 git diff（STATE #17，+++ b/diff_case.py） |
| `altdrag` | PASS | 119064 | Alt+拖拽 3 行矩形选区（STATE #7），输入后 aZa/bZb/cZc（STATE #9） |
| `scissor` | PASS | 856686 | scissor 生效：clip=1584/1882，body=192..8406；区域 ink=0.0693 / 0.0000 / 0.1121 / 0.3660 |
| `debug` | PASS | 143538 | 断点行 2（STATE #6）；暂停 debug_demo.py:2 且 value=42（STATE #15）；继续后结束（STATE #26） |
| `wasm` | PASS | 159188 | WASM 沙箱：demo()=42，log=hello from wasm（STATE #14，面板可见） |
| `notebook` | PASS | 162485 | Notebook：3 单元、输出 42 + hello notebook（STATE #14，面板可见） |
| `notebookopen` | PASS | 168890 | Notebook：3 单元、输出 42 + hello notebook（STATE #14，面板可见） |
| `notebookpercent` | PASS | 170228 | Notebook：3 单元、输出 42 + hello notebook（STATE #14，面板可见） |
| `notebooksavepy` | PASS | 173207 | 另存 .py：C:\Users\86545\AppData\Local\Temp\mynova-e2e-savepy.py 含 cell 标记与内容 |
| `notebookexport` | PASS | 171146 | 导出 .ipynb：nbformat=4、3 cells |
| `notebooksidecar` | PASS | 289437 | Notebook sidecar：C:\Users\86545\AppData\Local\Temp\mynova-notebook-sidecar-d3ca68160d1f498aaab49c2fa7d9e929\.mynova\notebook\demo\outputs.json |
| `notebookcells` | PASS | 168372 | Notebook cell UI：选中第 3 个 cell 并执行（STATE #113） |
| `notebookedit` | PASS | 175255 | cell 增删：count=2、selected=1（STATE #317） |
| `notebookcelledit` | PASS | 150743 | cell 内联编辑：F2 + Ctrl+S 写回（STATE #118） |
| `notebookoutputs` | PASS | 161049 | 富输出：rich-42 展示、JS 省略（STATE #121） |
| `ime` | PASS | 136351 | IME 预编辑：STATE.ime.preedit=にほんご（STATE #15，正文光标处绘制） |
| `projectsearch` | PASS | 123062 | 项目搜索：hits=2、cached=2（STATE #3） |
| `schemes` | PASS | 123122 | 方案面板：显示「演示方案」（STATE #5，面板可见） |
| `schemeexport` | PASS | 124329 | 导出方案 + 目录列表：scheme-demo.json（STATE #19） |
| `hunks` | PASS | 160169 | 逐块对比：面板显示 diff（STATE #16，modified=True） |
| `merge` | PASS | 143581 | 三路合并：结果含 theirs 的 value = 99（STATE #11） |
| `longline` | PASS | 172663 | 长行：20000 字符单行，frame_vertices=2274（STATE #1） |
| `treeops` | PASS | 118582 | 侧栏新建文件：出现 untitled.txt（STATE #11） |
| `tabdrag` | PASS | 135041 | 标签拖拽：顺序变为「未命名, debug_demo.py」（STATE #9） |
| `about` | PASS | 801530 | 关于模态已打开（STATE #7） |
| `runs` | PASS | 123926 | 运行记录面板：运行记录 (1)  ↑↓ 选择  Enter 详情  Esc 关闭（STATE #4） |
| `runsdelete` | PASS | 133602 | 运行记录删除：标题变为 运行记录 (0)  ↑↓ 选择  Enter 详情  Esc 关闭（STATE #6） |
| `encoding` | PASS | 112677 | 编码切换：UTF-8 重开成功（STATE #18） |
| `shortcuts` | PASS | 810892 | 快捷键模态已打开（STATE #9） |
| `runsdetail` | PASS | 135234 | 运行详情：id + duration 已显示（STATE #5） |
| `runsexport` | PASS | 140417 | 已导出运行记录（STATE #12） |
| `debugcond` | PASS | 134549 | 条件断点：第 1 行条件为 x（STATE #20） |
| `debugattach` | PASS | 168347 | 调试附加：暂停在 compute:1（STATE #15） |
| `debugattachtcp` | PASS | 167809 | TCP attach：暂停在 tcp.py:1（STATE #17） |
| `debugthreads` | PASS | 170348 | 调试线程切换：thread_id=2，帧=worker（STATE #18） |
| `debugcondclear` | PASS | 136031 | 条件断点已清除、断点行仍保留（STATE #33） |
| `debugwatch` | PASS | 169230 | 调试求值：x = 42（STATE #29） |
| `sidebarmenu` | PASS | 118700 | 侧栏右键菜单：新建文件成功（STATE #2） |
| `contentpanel` | PASS | 122738 | 内容面板：大纲显示 compute（STATE #17） |
| `contentclick` | PASS | 122653 | 内容面板点击：跳到大纲条目 compute（STATE #18） |
| `tabclose` | PASS | 107553 | 标签关闭按钮：点击 × 后回到未命名（STATE #9） |
