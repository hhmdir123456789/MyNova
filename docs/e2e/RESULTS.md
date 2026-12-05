# E2E 结果（自动生成）

- 日志：`run.log`
- 时间：2026-12-06 06:27
- 结果：**54/54 通过**

| 用例 | 结果 | 字节 | 断言 / 错误 |
|---|---|---|---|
| `startup` | PASS | 856455 | center_nonwhite=1.0000 |
| `menu` | PASS | 880272 | center_nonwhite=1.0000 |
| `settings` | PASS | 802130 | center_nonwhite=1.0000 |
| `find` | PASS | 860943 | 查找自动完成：total=53，全程没有点击 |
| `terminal` | PASS | 653214 | center_nonwhite=1.0000 |
| `panel` | PASS | 859485 | center_nonwhite=1.0000 |
| `folding` | PASS | 121738 | folded=1，gutter=1,5,6,7,8 |
| `git` | PASS | 120400 | 提交 'e2e commit'，状态栏 '⎇ master'，工作区干净 |
| `multicursor` | PASS | 112544 | 两行同改（STATE #13），一步撤销且 modified 回 false（STATE #17） |
| `settingskeys` | PASS | 856411 | 设置模态键盘：打开（STATE #8）→ 格式化保存开（STATE #11）→ 关闭（STATE #13），正文未被修改 |
| `altclick` | PASS | 116884 | Alt+点击新增光标（行 0,2，STATE #4），两行同改（STATE #5） |
| `foldclick` | PASS | 126929 | 点行号槽折叠（行号 1..6，STATE #4），再点展开（行号 1..8，STATE #5） |
| `gitdiff` | PASS | 154182 | 面板显示 git diff（STATE #16，+++ b/diff_case.py） |
| `altdrag` | PASS | 119223 | Alt+拖拽 3 行矩形选区（STATE #7），输入后 aZa/bZb/cZc（STATE #9） |
| `scissor` | PASS | 856730 | scissor 生效：clip=1584/1882，body=192..8406；区域 ink=0.0693 / 0.0000 / 0.1121 / 0.3629 |
| `debug` | PASS | 143592 | 断点行 2（STATE #7）；暂停 debug_demo.py:2 且 value=42（STATE #16）；继续后结束（STATE #27） |
| `wasm` | PASS | 158972 | WASM 沙箱：demo()=42，log=hello from wasm（STATE #12，面板可见） |
| `notebook` | PASS | 165712 | Notebook：3 单元、输出 42 + hello notebook（STATE #13，面板可见） |
| `notebookopen` | PASS | 169110 | Notebook：3 单元、输出 42 + hello notebook（STATE #13，面板可见） |
| `notebookpercent` | PASS | 170323 | Notebook：3 单元、输出 42 + hello notebook（STATE #12，面板可见） |
| `notebooksavepy` | PASS | 173216 | 另存 .py：C:\Users\86545\AppData\Local\Temp\mynova-e2e-savepy.py 含 cell 标记与内容 |
| `notebookexport` | PASS | 171189 | 导出 .ipynb：nbformat=4、3 cells |
| `notebooksidecar` | PASS | 289478 | Notebook sidecar：C:\Users\86545\AppData\Local\Temp\mynova-notebook-sidecar-bd8c7968f33f4f4ebca7d40879dca3b3\.mynova\notebook\demo\outputs.json |
| `notebookcells` | PASS | 168600 | Notebook cell UI：选中第 3 个 cell 并执行（STATE #113） |
| `notebookedit` | PASS | 175274 | cell 增删：count=2、selected=1（STATE #321） |
| `notebookcelledit` | PASS | 150886 | cell 内联编辑：F2 + Ctrl+S 写回（STATE #110） |
| `notebookoutputs` | PASS | 161139 | 富输出：rich-42 展示、JS 省略（STATE #123） |
| `notebookimage` | PASS | 139255 | 图片内嵌：8×4 RGB（STATE #129） |
| `ime` | PASS | 136282 | IME 预编辑：STATE.ime.preedit=にほんご（STATE #12，正文光标处绘制） |
| `projectsearch` | PASS | 123229 | 项目搜索：hits=2、cached=2（STATE #3） |
| `schemes` | PASS | 123083 | 方案面板：显示「演示方案」（STATE #5，面板可见） |
| `schemeexport` | PASS | 124286 | 导出方案 + 目录列表：scheme-demo.json（STATE #19） |
| `hunks` | PASS | 160077 | 逐块对比：面板显示 diff（STATE #13，modified=True） |
| `merge` | PASS | 143610 | 三路合并：结果含 theirs 的 value = 99（STATE #9） |
| `longline` | PASS | 172678 | 长行：20000 字符单行，frame_vertices=2274（STATE #1） |
| `treeops` | PASS | 118470 | 侧栏新建文件：出现 untitled.txt（STATE #11） |
| `tabdrag` | PASS | 134845 | 标签拖拽：顺序变为「未命名, debug_demo.py」（STATE #7） |
| `about` | PASS | 801372 | 关于模态已打开（STATE #5） |
| `runs` | PASS | 123843 | 运行记录面板：运行记录 (1)  ↑↓ 选择  Enter 详情  Esc 关闭（STATE #5） |
| `runsdelete` | PASS | 133251 | 运行记录删除：标题变为 运行记录 (0)  ↑↓ 选择  Enter 详情  Esc 关闭（STATE #5） |
| `encoding` | PASS | 112843 | 编码切换：UTF-8 重开成功（STATE #16） |
| `shortcuts` | PASS | 810943 | 快捷键模态已打开（STATE #9） |
| `runsdetail` | PASS | 135408 | 运行详情：id + duration 已显示（STATE #5） |
| `runsexport` | PASS | 140861 | 已导出运行记录（STATE #12） |
| `debugcond` | PASS | 134792 | 条件断点：第 1 行条件为 x（STATE #16） |
| `debugattach` | PASS | 168397 | 调试附加：暂停在 compute:1（STATE #13） |
| `debugattachtcp` | PASS | 167825 | TCP attach：暂停在 tcp.py:1（STATE #14） |
| `debugthreads` | PASS | 170278 | 调试线程切换：thread_id=2，帧=worker（STATE #16） |
| `debugcondclear` | PASS | 136104 | 条件断点已清除、断点行仍保留（STATE #35） |
| `debugwatch` | PASS | 169296 | 调试求值：x = 42（STATE #26） |
| `sidebarmenu` | PASS | 118574 | 侧栏右键菜单：新建文件成功（STATE #2） |
| `contentpanel` | PASS | 122873 | 内容面板：大纲显示 compute（STATE #14） |
| `contentclick` | PASS | 122683 | 内容面板点击：跳到大纲条目 compute（STATE #16） |
| `tabclose` | PASS | 107570 | 标签关闭按钮：点击 × 后回到未命名（STATE #6） |
