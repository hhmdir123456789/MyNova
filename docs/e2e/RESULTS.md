# E2E 结果（自动生成）

- 日志：`run.log`
- 时间：2026-12-06 03:39
- 结果：**49/49 通过**

| 用例 | 结果 | 字节 | 断言 / 错误 |
|---|---|---|---|
| `startup` | PASS | 853129 | center_nonwhite=1.0000 |
| `menu` | PASS | 880099 | center_nonwhite=1.0000 |
| `settings` | PASS | 802115 | center_nonwhite=1.0000 |
| `find` | PASS | 861231 | 查找自动完成：total=50，全程没有点击 |
| `terminal` | PASS | 652827 | center_nonwhite=1.0000 |
| `panel` | PASS | 859273 | center_nonwhite=1.0000 |
| `folding` | PASS | 121603 | folded=1，gutter=1,5,6,7,8 |
| `git` | PASS | 120578 | 提交 'e2e commit'，状态栏 '⎇ master'，工作区干净 |
| `multicursor` | PASS | 112518 | 两行同改（STATE #14），一步撤销且 modified 回 false（STATE #19） |
| `settingskeys` | PASS | 856575 | 设置模态键盘：打开（STATE #9）→ 格式化保存开（STATE #12）→ 关闭（STATE #14），正文未被修改 |
| `altclick` | PASS | 116951 | Alt+点击新增光标（行 0,2，STATE #9），两行同改（STATE #10） |
| `foldclick` | PASS | 126827 | 点行号槽折叠（行号 1..6，STATE #8），再点展开（行号 1..8，STATE #9） |
| `gitdiff` | PASS | 154216 | 面板显示 git diff（STATE #21，+++ b/diff_case.py） |
| `altdrag` | PASS | 118969 | Alt+拖拽 3 行矩形选区（STATE #10），输入后 aZa/bZb/cZc（STATE #12） |
| `scissor` | PASS | 856613 | scissor 生效：clip=1584/1882，body=192..8406；区域 ink=0.0693 / 0.0000 / 0.1124 / 0.3629 |
| `debug` | PASS | 143661 | 断点行 2（STATE #8）；暂停 debug_demo.py:2 且 value=42（STATE #17）；继续后结束（STATE #28） |
| `wasm` | PASS | 158947 | WASM 沙箱：demo()=42，log=hello from wasm（STATE #17，面板可见） |
| `notebook` | PASS | 155053 | Notebook：3 单元、输出 42 + hello notebook（STATE #16，面板可见） |
| `notebookopen` | PASS | 158164 | Notebook：3 单元、输出 42 + hello notebook（STATE #16，面板可见） |
| `notebookpercent` | PASS | 158973 | Notebook：3 单元、输出 42 + hello notebook（STATE #16，面板可见） |
| `notebooksavepy` | PASS | 162082 | 另存 .py：C:\Users\86545\AppData\Local\Temp\mynova-e2e-savepy.py 含 cell 标记与内容 |
| `notebookexport` | PASS | 160539 | 导出 .ipynb：nbformat=4、3 cells |
| `notebooksidecar` | PASS | 278640 | Notebook sidecar：C:\Users\86545\AppData\Local\Temp\mynova-notebook-sidecar-f77a85f9b4054ae9b538775fffba4485\.mynova\notebook\demo\outputs.json |
| `ime` | PASS | 136236 | IME 预编辑：STATE.ime.preedit=にほんご（STATE #14，正文光标处绘制） |
| `projectsearch` | PASS | 119586 | 项目搜索：hits=2、cached=2（STATE #3） |
| `schemes` | PASS | 119772 | 方案面板：显示「演示方案」（STATE #5，面板可见） |
| `schemeexport` | PASS | 124752 | 导出方案 + 目录列表：scheme-demo.json（STATE #18） |
| `hunks` | PASS | 160120 | 逐块对比：面板显示 diff（STATE #16，modified=True） |
| `merge` | PASS | 143575 | 三路合并：结果含 theirs 的 value = 99（STATE #11） |
| `longline` | PASS | 172711 | 长行：20000 字符单行，frame_vertices=2274（STATE #1） |
| `treeops` | PASS | 115431 | 侧栏新建文件：出现 untitled.txt（STATE #11） |
| `tabdrag` | PASS | 135090 | 标签拖拽：顺序变为「未命名, debug_demo.py」（STATE #9） |
| `about` | PASS | 801402 | 关于模态已打开（STATE #8） |
| `runs` | PASS | 124117 | 运行记录面板：运行记录 (1)  ↑↓ 选择  Enter 详情  Esc 关闭（STATE #5） |
| `runsdelete` | PASS | 133261 | 运行记录删除：标题变为 运行记录 (0)  ↑↓ 选择  Enter 详情  Esc 关闭（STATE #5） |
| `encoding` | PASS | 112852 | 编码切换：UTF-8 重开成功（STATE #18） |
| `shortcuts` | PASS | 810620 | 快捷键模态已打开（STATE #9） |
| `runsdetail` | PASS | 135321 | 运行详情：id + duration 已显示（STATE #5） |
| `runsexport` | PASS | 140946 | 已导出运行记录（STATE #12） |
| `debugcond` | PASS | 134546 | 条件断点：第 1 行条件为 x（STATE #20） |
| `debugattach` | PASS | 168303 | 调试附加：暂停在 compute:1（STATE #15） |
| `debugattachtcp` | PASS | 167743 | TCP attach：暂停在 tcp.py:1（STATE #16） |
| `debugthreads` | PASS | 167037 | 调试线程切换：thread_id=2，帧=worker（STATE #19） |
| `debugcondclear` | PASS | 135877 | 条件断点已清除、断点行仍保留（STATE #36） |
| `debugwatch` | PASS | 169039 | 调试求值：x = 42（STATE #30） |
| `sidebarmenu` | PASS | 118538 | 侧栏右键菜单：新建文件成功（STATE #2） |
| `contentpanel` | PASS | 122792 | 内容面板：大纲显示 compute（STATE #17） |
| `contentclick` | PASS | 122652 | 内容面板点击：跳到大纲条目 compute（STATE #18） |
| `tabclose` | PASS | 107521 | 标签关闭按钮：点击 × 后回到未命名（STATE #7） |
