# E2E 结果（自动生成）

- 日志：`run.log`
- 时间：2026-12-06 12:04
- 结果：**54/54 通过**

| 用例 | 结果 | 字节 | 断言 / 错误 |
|---|---|---|---|
| `startup` | PASS | 856833 | center_nonwhite=1.0000 |
| `menu` | PASS | 880560 | center_nonwhite=1.0000 |
| `settings` | PASS | 802389 | center_nonwhite=1.0000 |
| `find` | PASS | 861260 | 查找自动完成：total=56，全程没有点击 |
| `terminal` | PASS | 653352 | center_nonwhite=1.0000 |
| `panel` | PASS | 859647 | center_nonwhite=1.0000 |
| `folding` | PASS | 121626 | folded=1，gutter=1,5,6,7,8 |
| `git` | PASS | 120343 | 提交 'e2e commit'，状态栏 '⎇ master'，工作区干净 |
| `multicursor` | PASS | 112453 | 两行同改（STATE #12），一步撤销且 modified 回 false（STATE #16） |
| `settingskeys` | PASS | 856850 | 设置模态键盘：打开（STATE #9）→ 格式化保存开（STATE #12）→ 关闭（STATE #14），正文未被修改 |
| `altclick` | PASS | 117093 | Alt+点击新增光标（行 0,2，STATE #7），两行同改（STATE #8） |
| `foldclick` | PASS | 126870 | 点行号槽折叠（行号 1..6，STATE #5），再点展开（行号 1..8，STATE #6） |
| `gitdiff` | PASS | 154193 | 面板显示 git diff（STATE #18，+++ b/diff_case.py） |
| `altdrag` | PASS | 119075 | Alt+拖拽 3 行矩形选区（STATE #11），输入后 aZa/bZb/cZc（STATE #13） |
| `scissor` | PASS | 856922 | scissor 生效：clip=1584/1882，body=192..8406；区域 ink=0.0693 / 0.0000 / 0.1121 / 0.3669 |
| `debug` | PASS | 143603 | 断点行 2（STATE #10）；暂停 debug_demo.py:2 且 value=42（STATE #19）；继续后结束（STATE #29） |
| `wasm` | PASS | 159159 | WASM 沙箱：demo()=42，log=hello from wasm（STATE #16，面板可见） |
| `notebook` | PASS | 165785 | Notebook：3 单元、输出 42 + hello notebook（STATE #17，面板可见） |
| `notebookopen` | PASS | 168937 | Notebook：3 单元、输出 42 + hello notebook（STATE #14，面板可见） |
| `notebookpercent` | PASS | 170250 | Notebook：3 单元、输出 42 + hello notebook（STATE #16，面板可见） |
| `notebooksavepy` | PASS | 173411 | 另存 .py：C:\Users\86545\AppData\Local\Temp\mynova-e2e-savepy.py 含 cell 标记与内容 |
| `notebookexport` | PASS | 171175 | 导出 .ipynb：nbformat=4、3 cells |
| `notebooksidecar` | PASS | 289543 | Notebook sidecar：C:\Users\86545\AppData\Local\Temp\mynova-notebook-sidecar-746fa95f45a345f8b430805bd319272c\.mynova\notebook\demo\outputs.json |
| `notebookcells` | PASS | 168479 | Notebook cell UI：选中第 3 个 cell 并执行（STATE #125） |
| `notebookedit` | PASS | 175278 | cell 增删：count=2、selected=1（STATE #338） |
| `notebookcelledit` | PASS | 150766 | cell 内联编辑：F2 + Ctrl+S 写回（STATE #124） |
| `notebookoutputs` | PASS | 161056 | 富输出：rich-42 展示、JS 省略（STATE #139） |
| `notebookimage` | PASS | 154665 | 图片内嵌：8×4 RGB（STATE #139） |
| `ime` | PASS | 136163 | IME 预编辑：STATE.ime.preedit=にほんご（STATE #14，正文光标处绘制） |
| `projectsearch` | PASS | 123135 | 项目搜索：hits=2、cached=2（STATE #3） |
| `schemes` | PASS | 123253 | 方案面板：显示「演示方案」（STATE #4，面板可见） |
| `schemeexport` | PASS | 124458 | 导出方案 + 目录列表：scheme-demo.json（STATE #18） |
| `hunks` | PASS | 160164 | 逐块对比：面板显示 diff（STATE #16，modified=True） |
| `merge` | PASS | 143531 | 三路合并：结果含 theirs 的 value = 99（STATE #11） |
| `longline` | PASS | 172815 | 长行：20000 字符单行，frame_vertices=2274（STATE #1） |
| `treeops` | PASS | 118785 | 侧栏新建文件：出现 untitled.txt（STATE #11） |
| `tabdrag` | PASS | 134885 | 标签拖拽：顺序变为「未命名, debug_demo.py」（STATE #9） |
| `about` | PASS | 801530 | 关于模态已打开（STATE #7） |
| `runs` | PASS | 123984 | 运行记录面板：运行记录 (1)  ↑↓ 选择  Enter 详情  Esc 关闭（STATE #4） |
| `runsdelete` | PASS | 133352 | 运行记录删除：标题变为 运行记录 (0)  ↑↓ 选择  Enter 详情  Esc 关闭（STATE #5） |
| `encoding` | PASS | 112765 | 编码切换：UTF-8 重开成功（STATE #17） |
| `shortcuts` | PASS | 810982 | 快捷键模态已打开（STATE #10） |
| `runsdetail` | PASS | 135331 | 运行详情：id + duration 已显示（STATE #5） |
| `runsexport` | PASS | 140761 | 已导出运行记录（STATE #12） |
| `debugcond` | PASS | 134721 | 条件断点：第 1 行条件为 x（STATE #20） |
| `debugattach` | PASS | 168535 | 调试附加：暂停在 compute:1（STATE #15） |
| `debugattachtcp` | PASS | 167733 | TCP attach：暂停在 tcp.py:1（STATE #17） |
| `debugthreads` | PASS | 170418 | 调试线程切换：thread_id=2，帧=worker（STATE #19） |
| `debugcondclear` | PASS | 135986 | 条件断点已清除、断点行仍保留（STATE #35） |
| `debugwatch` | PASS | 169222 | 调试求值：x = 42（STATE #29） |
| `sidebarmenu` | PASS | 118662 | 侧栏右键菜单：新建文件成功（STATE #2） |
| `contentpanel` | PASS | 122692 | 内容面板：大纲显示 compute（STATE #17） |
| `contentclick` | PASS | 122676 | 内容面板点击：跳到大纲条目 compute（STATE #20） |
| `tabclose` | PASS | 107465 | 标签关闭按钮：点击 × 后回到未命名（STATE #9） |
