# E2E 结果（自动生成）

- 日志：`run.log`
- 时间：2026-12-06 09:55
- 结果：**54/54 通过**

| 用例 | 结果 | 字节 | 断言 / 错误 |
|---|---|---|---|
| `startup` | PASS | 856412 | center_nonwhite=1.0000 |
| `menu` | PASS | 880438 | center_nonwhite=1.0000 |
| `settings` | PASS | 802134 | center_nonwhite=1.0000 |
| `find` | PASS | 861003 | 查找自动完成：total=55，全程没有点击 |
| `terminal` | PASS | 653276 | center_nonwhite=1.0000 |
| `panel` | PASS | 859563 | center_nonwhite=1.0000 |
| `folding` | PASS | 121822 | folded=1，gutter=1,5,6,7,8 |
| `git` | PASS | 120670 | 提交 'e2e commit'，状态栏 '⎇ master'，工作区干净 |
| `multicursor` | PASS | 112523 | 两行同改（STATE #16），一步撤销且 modified 回 false（STATE #21） |
| `settingskeys` | PASS | 856917 | 设置模态键盘：打开（STATE #9）→ 格式化保存开（STATE #12）→ 关闭（STATE #14），正文未被修改 |
| `altclick` | PASS | 117079 | Alt+点击新增光标（行 0,2，STATE #7），两行同改（STATE #8） |
| `foldclick` | PASS | 126965 | 点行号槽折叠（行号 1..6，STATE #8），再点展开（行号 1..8，STATE #9） |
| `gitdiff` | PASS | 154280 | 面板显示 git diff（STATE #20，+++ b/diff_case.py） |
| `altdrag` | PASS | 119225 | Alt+拖拽 3 行矩形选区（STATE #10），输入后 aZa/bZb/cZc（STATE #12） |
| `scissor` | PASS | 856777 | scissor 生效：clip=1584/1882，body=192..8406；区域 ink=0.0693 / 0.0000 / 0.1121 / 0.3650 |
| `debug` | PASS | 143555 | 断点行 2（STATE #9）；暂停 debug_demo.py:2 且 value=42（STATE #18）；继续后结束（STATE #29） |
| `wasm` | PASS | 159099 | WASM 沙箱：demo()=42，log=hello from wasm（STATE #17，面板可见） |
| `notebook` | PASS | 165790 | Notebook：3 单元、输出 42 + hello notebook（STATE #17，面板可见） |
| `notebookopen` | PASS | 165887 | Notebook：3 单元、输出 42 + hello notebook（STATE #18，面板可见） |
| `notebookpercent` | PASS | 170315 | Notebook：3 单元、输出 42 + hello notebook（STATE #17，面板可见） |
| `notebooksavepy` | PASS | 173480 | 另存 .py：C:\Users\86545\AppData\Local\Temp\mynova-e2e-savepy.py 含 cell 标记与内容 |
| `notebookexport` | PASS | 171223 | 导出 .ipynb：nbformat=4、3 cells |
| `notebooksidecar` | PASS | 289532 | Notebook sidecar：C:\Users\86545\AppData\Local\Temp\mynova-notebook-sidecar-3e50c54f248042f5b26436e6afd191b1\.mynova\notebook\demo\outputs.json |
| `notebookcells` | PASS | 168579 | Notebook cell UI：选中第 3 个 cell 并执行（STATE #132） |
| `notebookedit` | PASS | 175368 | cell 增删：count=2、selected=1（STATE #380） |
| `notebookcelledit` | PASS | 140698 | cell 内联编辑：F2 + Ctrl+S 写回（STATE #135） |
| `notebookoutputs` | PASS | 161162 | 富输出：rich-42 展示、JS 省略（STATE #154） |
| `notebookimage` | PASS | 154749 | 图片内嵌：8×4 RGB（STATE #155） |
| `ime` | PASS | 136464 | IME 预编辑：STATE.ime.preedit=にほんご（STATE #14，正文光标处绘制） |
| `projectsearch` | PASS | 123175 | 项目搜索：hits=2、cached=2（STATE #3） |
| `schemes` | PASS | 123235 | 方案面板：显示「演示方案」（STATE #5，面板可见） |
| `schemeexport` | PASS | 162934 | 导出方案 + 目录列表：scheme-demo.json（STATE #21） |
| `hunks` | PASS | 160282 | 逐块对比：面板显示 diff（STATE #16，modified=True） |
| `merge` | PASS | 143694 | 三路合并：结果含 theirs 的 value = 99（STATE #11） |
| `longline` | PASS | 172776 | 长行：20000 字符单行，frame_vertices=2274（STATE #1） |
| `treeops` | PASS | 118740 | 侧栏新建文件：出现 untitled.txt（STATE #11） |
| `tabdrag` | PASS | 135198 | 标签拖拽：顺序变为「未命名, debug_demo.py」（STATE #10） |
| `about` | PASS | 801817 | 关于模态已打开（STATE #7） |
| `runs` | PASS | 124069 | 运行记录面板：运行记录 (1)  ↑↓ 选择  Enter 详情  Esc 关闭（STATE #4） |
| `runsdelete` | PASS | 129988 | 运行记录删除：标题变为 运行记录 (0)  ↑↓ 选择  Enter 详情  Esc 关闭（STATE #5） |
| `encoding` | PASS | 112755 | 编码切换：UTF-8 重开成功（STATE #20） |
| `shortcuts` | PASS | 810818 | 快捷键模态已打开（STATE #9） |
| `runsdetail` | PASS | 135463 | 运行详情：id + duration 已显示（STATE #6） |
| `runsexport` | PASS | 140299 | 已导出运行记录（STATE #13） |
| `debugcond` | PASS | 134644 | 条件断点：第 1 行条件为 x（STATE #21） |
| `debugattach` | PASS | 165185 | 调试附加：暂停在 compute:1（STATE #16） |
| `debugattachtcp` | PASS | 167770 | TCP attach：暂停在 tcp.py:1（STATE #18） |
| `debugthreads` | PASS | 170475 | 调试线程切换：thread_id=2，帧=worker（STATE #19） |
| `debugcondclear` | PASS | 135903 | 条件断点已清除、断点行仍保留（STATE #38） |
| `debugwatch` | PASS | 169346 | 调试求值：x = 42（STATE #29） |
| `sidebarmenu` | PASS | 118671 | 侧栏右键菜单：新建文件成功（STATE #2） |
| `contentpanel` | PASS | 122856 | 内容面板：大纲显示 compute（STATE #17） |
| `contentclick` | PASS | 122835 | 内容面板点击：跳到大纲条目 compute（STATE #18） |
| `tabclose` | PASS | 107776 | 标签关闭按钮：点击 × 后回到未命名（STATE #7） |
