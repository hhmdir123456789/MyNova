# E2E 结果（自动生成）

- 日志：`run.log`
- 时间：2026-12-06 05:13
- 结果：**53/53 通过**

| 用例 | 结果 | 字节 | 断言 / 错误 |
|---|---|---|---|
| `startup` | PASS | 856559 | center_nonwhite=1.0000 |
| `menu` | PASS | 880588 | center_nonwhite=1.0000 |
| `settings` | PASS | 802255 | center_nonwhite=1.0000 |
| `find` | PASS | 861286 | 查找自动完成：total=53，全程没有点击 |
| `terminal` | PASS | 653169 | center_nonwhite=1.0000 |
| `panel` | PASS | 859586 | center_nonwhite=1.0000 |
| `folding` | PASS | 121561 | folded=1，gutter=1,5,6,7,8 |
| `git` | PASS | 120226 | 提交 'e2e commit'，状态栏 '⎇ master'，工作区干净 |
| `multicursor` | PASS | 112554 | 两行同改（STATE #16），一步撤销且 modified 回 false（STATE #21） |
| `settingskeys` | PASS | 856852 | 设置模态键盘：打开（STATE #9）→ 格式化保存开（STATE #12）→ 关闭（STATE #14），正文未被修改 |
| `altclick` | PASS | 116981 | Alt+点击新增光标（行 0,2，STATE #7），两行同改（STATE #8） |
| `foldclick` | PASS | 126867 | 点行号槽折叠（行号 1..6，STATE #7），再点展开（行号 1..8，STATE #8） |
| `gitdiff` | PASS | 154182 | 面板显示 git diff（STATE #21，+++ b/diff_case.py） |
| `altdrag` | PASS | 119024 | Alt+拖拽 3 行矩形选区（STATE #10），输入后 aZa/bZb/cZc（STATE #11） |
| `scissor` | PASS | 856882 | scissor 生效：clip=1584/1882，body=192..8406；区域 ink=0.0693 / 0.0000 / 0.1121 / 0.3662 |
| `debug` | PASS | 143532 | 断点行 2（STATE #8）；暂停 debug_demo.py:2 且 value=42（STATE #17）；继续后结束（STATE #28） |
| `wasm` | PASS | 159027 | WASM 沙箱：demo()=42，log=hello from wasm（STATE #16，面板可见） |
| `notebook` | PASS | 165746 | Notebook：3 单元、输出 42 + hello notebook（STATE #16，面板可见） |
| `notebookopen` | PASS | 169060 | Notebook：3 单元、输出 42 + hello notebook（STATE #16，面板可见） |
| `notebookpercent` | PASS | 170406 | Notebook：3 单元、输出 42 + hello notebook（STATE #15，面板可见） |
| `notebooksavepy` | PASS | 171728 | 另存 .py：C:\Users\86545\AppData\Local\Temp\mynova-e2e-savepy.py 含 cell 标记与内容 |
| `notebookexport` | PASS | 171236 | 导出 .ipynb：nbformat=4、3 cells |
| `notebooksidecar` | PASS | 290001 | Notebook sidecar：C:\Users\86545\AppData\Local\Temp\mynova-notebook-sidecar-5e7206ac66f14ecabc08e83b4d481f0e\.mynova\notebook\demo\outputs.json |
| `notebookcells` | PASS | 168671 | Notebook cell UI：选中第 3 个 cell 并执行（STATE #102） |
| `notebookedit` | PASS | 175270 | cell 增删：count=2、selected=1（STATE #308） |
| `notebookcelledit` | PASS | 150886 | cell 内联编辑：F2 + Ctrl+S 写回（STATE #108） |
| `notebookoutputs` | PASS | 159367 | 富输出：rich-42 展示、JS 省略（STATE #118） |
| `ime` | PASS | 136088 | IME 预编辑：STATE.ime.preedit=にほんご（STATE #14，正文光标处绘制） |
| `projectsearch` | PASS | 123131 | 项目搜索：hits=2、cached=2（STATE #3） |
| `schemes` | PASS | 123158 | 方案面板：显示「演示方案」（STATE #5，面板可见） |
| `schemeexport` | PASS | 124425 | 导出方案 + 目录列表：scheme-demo.json（STATE #19） |
| `hunks` | PASS | 160225 | 逐块对比：面板显示 diff（STATE #15，modified=True） |
| `merge` | PASS | 143510 | 三路合并：结果含 theirs 的 value = 99（STATE #11） |
| `longline` | PASS | 172678 | 长行：20000 字符单行，frame_vertices=2274（STATE #1） |
| `treeops` | PASS | 118540 | 侧栏新建文件：出现 untitled.txt（STATE #10） |
| `tabdrag` | PASS | 135010 | 标签拖拽：顺序变为「未命名, debug_demo.py」（STATE #9） |
| `about` | PASS | 801390 | 关于模态已打开（STATE #8） |
| `runs` | PASS | 123885 | 运行记录面板：运行记录 (1)  ↑↓ 选择  Enter 详情  Esc 关闭（STATE #4） |
| `runsdelete` | PASS | 133158 | 运行记录删除：标题变为 运行记录 (0)  ↑↓ 选择  Enter 详情  Esc 关闭（STATE #5） |
| `encoding` | PASS | 112826 | 编码切换：UTF-8 重开成功（STATE #19） |
| `shortcuts` | PASS | 810779 | 快捷键模态已打开（STATE #9） |
| `runsdetail` | PASS | 135303 | 运行详情：id + duration 已显示（STATE #5） |
| `runsexport` | PASS | 140068 | 已导出运行记录（STATE #12） |
| `debugcond` | PASS | 134560 | 条件断点：第 1 行条件为 x（STATE #20） |
| `debugattach` | PASS | 168312 | 调试附加：暂停在 compute:1（STATE #16） |
| `debugattachtcp` | PASS | 167681 | TCP attach：暂停在 tcp.py:1（STATE #16） |
| `debugthreads` | PASS | 170323 | 调试线程切换：thread_id=2，帧=worker（STATE #18） |
| `debugcondclear` | PASS | 135916 | 条件断点已清除、断点行仍保留（STATE #37） |
| `debugwatch` | PASS | 169081 | 调试求值：x = 42（STATE #29） |
| `sidebarmenu` | PASS | 118629 | 侧栏右键菜单：新建文件成功（STATE #2） |
| `contentpanel` | PASS | 122781 | 内容面板：大纲显示 compute（STATE #17） |
| `contentclick` | PASS | 122653 | 内容面板点击：跳到大纲条目 compute（STATE #19） |
| `tabclose` | PASS | 107530 | 标签关闭按钮：点击 × 后回到未命名（STATE #7） |
