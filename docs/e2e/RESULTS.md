# E2E 结果（自动生成）

- 日志：`run.log`
- 时间：2026-12-06 12:29
- 结果：**54/54 通过**

| 用例 | 结果 | 字节 | 断言 / 错误 |
|---|---|---|---|
| `startup` | PASS | 856621 | center_nonwhite=1.0000 |
| `menu` | PASS | 880402 | center_nonwhite=1.0000 |
| `settings` | PASS | 111984 | center_nonwhite=1.0000 |
| `find` | PASS | 861230 | 查找自动完成：total=56，全程没有点击 |
| `terminal` | PASS | 653102 | center_nonwhite=1.0000 |
| `panel` | PASS | 859600 | center_nonwhite=1.0000 |
| `folding` | PASS | 121683 | folded=1，gutter=1,5,6,7,8 |
| `git` | PASS | 117226 | 提交 'e2e commit'，状态栏 '⎇ master'，工作区干净 |
| `multicursor` | PASS | 112340 | 两行同改（STATE #16），一步撤销且 modified 回 false（STATE #21） |
| `settingskeys` | PASS | 856709 | 设置模态键盘：打开（STATE #9）→ 格式化保存开（STATE #12）→ 关闭（STATE #14），正文未被修改 |
| `altclick` | PASS | 116903 | Alt+点击新增光标（行 0,2，STATE #9），两行同改（STATE #10） |
| `foldclick` | PASS | 126904 | 点行号槽折叠（行号 1..6，STATE #7），再点展开（行号 1..8，STATE #8） |
| `gitdiff` | PASS | 154295 | 面板显示 git diff（STATE #20，+++ b/diff_case.py） |
| `altdrag` | PASS | 119065 | Alt+拖拽 3 行矩形选区（STATE #10），输入后 aZa/bZb/cZc（STATE #12） |
| `scissor` | PASS | 856823 | scissor 生效：clip=1584/1882，body=192..8406；区域 ink=0.0693 / 0.0000 / 0.1121 / 0.3655 |
| `debug` | PASS | 143428 | 断点行 2（STATE #8）；暂停 debug_demo.py:2 且 value=42（STATE #16）；继续后结束（STATE #27） |
| `wasm` | PASS | 158916 | WASM 沙箱：demo()=42，log=hello from wasm（STATE #17，面板可见） |
| `notebook` | PASS | 165782 | Notebook：3 单元、输出 42 + hello notebook（STATE #16，面板可见） |
| `notebookopen` | PASS | 168882 | Notebook：3 单元、输出 42 + hello notebook（STATE #17，面板可见） |
| `notebookpercent` | PASS | 170269 | Notebook：3 单元、输出 42 + hello notebook（STATE #16，面板可见） |
| `notebooksavepy` | PASS | 173281 | 另存 .py：C:\Users\86545\AppData\Local\Temp\mynova-e2e-savepy.py 含 cell 标记与内容 |
| `notebookexport` | PASS | 171236 | 导出 .ipynb：nbformat=4、3 cells |
| `notebooksidecar` | PASS | 289276 | Notebook sidecar：C:\Users\86545\AppData\Local\Temp\mynova-notebook-sidecar-b9b53058111844dcbcc7f42c0e34c6fc\.mynova\notebook\demo\outputs.json |
| `notebookcells` | PASS | 168391 | Notebook cell UI：选中第 3 个 cell 并执行（STATE #127） |
| `notebookedit` | PASS | 175378 | cell 增删：count=2、selected=1（STATE #343） |
| `notebookcelledit` | PASS | 150743 | cell 内联编辑：F2 + Ctrl+S 写回（STATE #134） |
| `notebookoutputs` | PASS | 160994 | 富输出：rich-42 展示、JS 省略（STATE #134） |
| `notebookimage` | PASS | 154677 | 图片内嵌：8×4 RGB（STATE #134） |
| `ime` | PASS | 136166 | IME 预编辑：STATE.ime.preedit=にほんご（STATE #13，正文光标处绘制） |
| `projectsearch` | PASS | 123078 | 项目搜索：hits=2、cached=2（STATE #3） |
| `schemes` | PASS | 123177 | 方案面板：显示「演示方案」（STATE #5，面板可见） |
| `schemeexport` | PASS | 124303 | 导出方案 + 目录列表：scheme-demo.json（STATE #20） |
| `hunks` | PASS | 160285 | 逐块对比：面板显示 diff（STATE #14，modified=True） |
| `merge` | PASS | 143553 | 三路合并：结果含 theirs 的 value = 99（STATE #10） |
| `longline` | PASS | 172791 | 长行：20000 字符单行，frame_vertices=2274（STATE #1） |
| `treeops` | PASS | 118515 | 侧栏新建文件：出现 untitled.txt（STATE #10） |
| `tabdrag` | PASS | 134860 | 标签拖拽：顺序变为「未命名, debug_demo.py」（STATE #7） |
| `about` | PASS | 801648 | 关于模态已打开（STATE #6） |
| `runs` | PASS | 124044 | 运行记录面板：运行记录 (1)  ↑↓ 选择  Enter 详情  Esc 关闭（STATE #5） |
| `runsdelete` | PASS | 133656 | 运行记录删除：标题变为 运行记录 (0)  ↑↓ 选择  Enter 详情  Esc 关闭（STATE #6） |
| `encoding` | PASS | 112715 | 编码切换：UTF-8 重开成功（STATE #12） |
| `shortcuts` | PASS | 810903 | 快捷键模态已打开（STATE #9） |
| `runsdetail` | PASS | 135144 | 运行详情：id + duration 已显示（STATE #5） |
| `runsexport` | PASS | 140414 | 已导出运行记录（STATE #12） |
| `debugcond` | PASS | 134503 | 条件断点：第 1 行条件为 x（STATE #18） |
| `debugattach` | PASS | 168346 | 调试附加：暂停在 compute:1（STATE #13） |
| `debugattachtcp` | PASS | 167720 | TCP attach：暂停在 tcp.py:1（STATE #16） |
| `debugthreads` | PASS | 170342 | 调试线程切换：thread_id=2，帧=worker（STATE #16） |
| `debugcondclear` | PASS | 136089 | 条件断点已清除、断点行仍保留（STATE #33） |
| `debugwatch` | PASS | 169169 | 调试求值：x = 42（STATE #27） |
| `sidebarmenu` | PASS | 118711 | 侧栏右键菜单：新建文件成功（STATE #2） |
| `contentpanel` | PASS | 122856 | 内容面板：大纲显示 compute（STATE #14） |
| `contentclick` | PASS | 122554 | 内容面板点击：跳到大纲条目 compute（STATE #14） |
| `tabclose` | PASS | 107473 | 标签关闭按钮：点击 × 后回到未命名（STATE #6） |
