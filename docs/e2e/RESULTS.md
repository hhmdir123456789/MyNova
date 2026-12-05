# E2E 结果（自动生成）

- 日志：`run.log`
- 时间：2026-12-06 03:07
- 结果：**48/48 通过**

| 用例 | 结果 | 字节 | 断言 / 错误 |
|---|---|---|---|
| `startup` | PASS | 856525 | center_nonwhite=1.0000 |
| `menu` | PASS | 880149 | center_nonwhite=1.0000 |
| `settings` | PASS | 802096 | center_nonwhite=1.0000 |
| `find` | PASS | 860867 | 查找自动完成：total=49，全程没有点击 |
| `terminal` | PASS | 653072 | center_nonwhite=1.0000 |
| `panel` | PASS | 859129 | center_nonwhite=1.0000 |
| `folding` | PASS | 121594 | folded=1，gutter=1,5,6,7,8 |
| `git` | PASS | 120313 | 提交 'e2e commit'，状态栏 '⎇ master'，工作区干净 |
| `multicursor` | PASS | 112627 | 两行同改（STATE #14），一步撤销且 modified 回 false（STATE #18） |
| `settingskeys` | PASS | 856593 | 设置模态键盘：打开（STATE #6）→ 格式化保存开（STATE #9）→ 关闭（STATE #11），正文未被修改 |
| `altclick` | PASS | 117166 | Alt+点击新增光标（行 0,2，STATE #5），两行同改（STATE #6） |
| `foldclick` | PASS | 127091 | 点行号槽折叠（行号 1..6，STATE #7），再点展开（行号 1..8，STATE #8） |
| `gitdiff` | PASS | 154225 | 面板显示 git diff（STATE #18，+++ b/diff_case.py） |
| `altdrag` | PASS | 119257 | Alt+拖拽 3 行矩形选区（STATE #11），输入后 aZa/bZb/cZc（STATE #13） |
| `scissor` | PASS | 856586 | scissor 生效：clip=1584/1882，body=192..8406；区域 ink=0.0693 / 0.0000 / 0.1124 / 0.3622 |
| `debug` | PASS | 143589 | 断点行 2（STATE #8）；暂停 debug_demo.py:2 且 value=42（STATE #17）；继续后结束（STATE #28） |
| `wasm` | PASS | 159110 | WASM 沙箱：demo()=42，log=hello from wasm（STATE #16，面板可见） |
| `notebook` | PASS | 154978 | Notebook：3 单元、输出 42 + hello notebook（STATE #16，面板可见） |
| `notebookopen` | PASS | 151841 | Notebook：3 单元、输出 42 + hello notebook（STATE #17，面板可见） |
| `notebookpercent` | PASS | 155721 | Notebook：3 单元、输出 42 + hello notebook（STATE #16，面板可见） |
| `notebooksavepy` | PASS | 162172 | 另存 .py：C:\Users\86545\AppData\Local\Temp\mynova-e2e-savepy.py 含 cell 标记与内容 |
| `notebookexport` | PASS | 160622 | 导出 .ipynb：nbformat=4、3 cells |
| `ime` | PASS | 136176 | IME 预编辑：STATE.ime.preedit=にほんご（STATE #14，正文光标处绘制） |
| `projectsearch` | PASS | 123156 | 项目搜索：hits=2、cached=2（STATE #3） |
| `schemes` | PASS | 123306 | 方案面板：显示「演示方案」（STATE #5，面板可见） |
| `schemeexport` | PASS | 124375 | 导出方案 + 目录列表：scheme-demo.json（STATE #20） |
| `hunks` | PASS | 160222 | 逐块对比：面板显示 diff（STATE #16，modified=True） |
| `merge` | PASS | 143662 | 三路合并：结果含 theirs 的 value = 99（STATE #12） |
| `longline` | PASS | 172726 | 长行：20000 字符单行，frame_vertices=2274（STATE #1） |
| `treeops` | PASS | 118803 | 侧栏新建文件：出现 untitled.txt（STATE #11） |
| `tabdrag` | PASS | 134981 | 标签拖拽：顺序变为「未命名, debug_demo.py」（STATE #9） |
| `about` | PASS | 801271 | 关于模态已打开（STATE #7） |
| `runs` | PASS | 124053 | 运行记录面板：运行记录 (1)  ↑↓ 选择  Enter 详情  Esc 关闭（STATE #4） |
| `runsdelete` | PASS | 133448 | 运行记录删除：标题变为 运行记录 (0)  ↑↓ 选择  Enter 详情  Esc 关闭（STATE #5） |
| `encoding` | PASS | 112794 | 编码切换：UTF-8 重开成功（STATE #19） |
| `shortcuts` | PASS | 810822 | 快捷键模态已打开（STATE #9） |
| `runsdetail` | PASS | 135429 | 运行详情：id + duration 已显示（STATE #6） |
| `runsexport` | PASS | 140753 | 已导出运行记录（STATE #12） |
| `debugcond` | PASS | 134441 | 条件断点：第 1 行条件为 x（STATE #21） |
| `debugattach` | PASS | 168328 | 调试附加：暂停在 compute:1（STATE #16） |
| `debugattachtcp` | PASS | 167679 | TCP attach：暂停在 tcp.py:1（STATE #16） |
| `debugthreads` | PASS | 170271 | 调试线程切换：thread_id=2，帧=worker（STATE #18） |
| `debugcondclear` | PASS | 135872 | 条件断点已清除、断点行仍保留（STATE #38） |
| `debugwatch` | PASS | 168973 | 调试求值：x = 42（STATE #29） |
| `sidebarmenu` | PASS | 118544 | 侧栏右键菜单：新建文件成功（STATE #2） |
| `contentpanel` | PASS | 122693 | 内容面板：大纲显示 compute（STATE #17） |
| `contentclick` | PASS | 122672 | 内容面板点击：跳到大纲条目 compute（STATE #16） |
| `tabclose` | PASS | 107541 | 标签关闭按钮：点击 × 后回到未命名（STATE #7） |
