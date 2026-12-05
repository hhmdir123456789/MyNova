# E2E 结果（自动生成）

- 日志：`run.log`
- 时间：2026-12-06 04:08
- 结果：**50/50 通过**

| 用例 | 结果 | 字节 | 断言 / 错误 |
|---|---|---|---|
| `startup` | PASS | 856494 | center_nonwhite=1.0000 |
| `menu` | PASS | 880252 | center_nonwhite=1.0000 |
| `settings` | PASS | 802102 | center_nonwhite=1.0000 |
| `find` | PASS | 861108 | 查找自动完成：total=49，全程没有点击 |
| `terminal` | PASS | 652949 | center_nonwhite=1.0000 |
| `panel` | PASS | 859556 | center_nonwhite=1.0000 |
| `folding` | PASS | 121708 | folded=1，gutter=1,5,6,7,8 |
| `git` | PASS | 120399 | 提交 'e2e commit'，状态栏 '⎇ master'，工作区干净 |
| `multicursor` | PASS | 112472 | 两行同改（STATE #14），一步撤销且 modified 回 false（STATE #19） |
| `settingskeys` | PASS | 856732 | 设置模态键盘：打开（STATE #9）→ 格式化保存开（STATE #12）→ 关闭（STATE #14），正文未被修改 |
| `altclick` | PASS | 117187 | Alt+点击新增光标（行 0,2，STATE #8），两行同改（STATE #9） |
| `foldclick` | PASS | 126910 | 点行号槽折叠（行号 1..6，STATE #8），再点展开（行号 1..8，STATE #9） |
| `gitdiff` | PASS | 154236 | 面板显示 git diff（STATE #20，+++ b/diff_case.py） |
| `altdrag` | PASS | 119047 | Alt+拖拽 3 行矩形选区（STATE #11），输入后 aZa/bZb/cZc（STATE #12） |
| `scissor` | PASS | 856576 | scissor 生效：clip=1584/1882，body=192..8406；区域 ink=0.0693 / 0.0000 / 0.1124 / 0.3639 |
| `debug` | PASS | 143496 | 断点行 2（STATE #9）；暂停 debug_demo.py:2 且 value=42（STATE #15）；继续后结束（STATE #22） |
| `wasm` | PASS | 158984 | WASM 沙箱：demo()=42，log=hello from wasm（STATE #12，面板可见） |
| `notebook` | PASS | 165722 | Notebook：3 单元、输出 42 + hello notebook（STATE #14，面板可见） |
| `notebookopen` | PASS | 168956 | Notebook：3 单元、输出 42 + hello notebook（STATE #18，面板可见） |
| `notebookpercent` | PASS | 170336 | Notebook：3 单元、输出 42 + hello notebook（STATE #13，面板可见） |
| `notebooksavepy` | PASS | 173347 | 另存 .py：C:\Users\86545\AppData\Local\Temp\mynova-e2e-savepy.py 含 cell 标记与内容 |
| `notebookexport` | PASS | 171182 | 导出 .ipynb：nbformat=4、3 cells |
| `notebooksidecar` | PASS | 289365 | Notebook sidecar：C:\Users\86545\AppData\Local\Temp\mynova-notebook-sidecar-27445bc45f9440ef8f8e5f714269ed5a\.mynova\notebook\demo\outputs.json |
| `notebookcells` | PASS | 168560 | Notebook cell UI：选中第 3 个 cell 并执行（STATE #16） |
| `ime` | PASS | 136181 | IME 预编辑：STATE.ime.preedit=にほんご（STATE #11，正文光标处绘制） |
| `projectsearch` | PASS | 123203 | 项目搜索：hits=2、cached=2（STATE #3） |
| `schemes` | PASS | 123189 | 方案面板：显示「演示方案」（STATE #4，面板可见） |
| `schemeexport` | PASS | 124394 | 导出方案 + 目录列表：scheme-demo.json（STATE #13） |
| `hunks` | PASS | 160227 | 逐块对比：面板显示 diff（STATE #12，modified=True） |
| `merge` | PASS | 143666 | 三路合并：结果含 theirs 的 value = 99（STATE #11） |
| `longline` | PASS | 172859 | 长行：20000 字符单行，frame_vertices=2274（STATE #1） |
| `treeops` | PASS | 118642 | 侧栏新建文件：出现 untitled.txt（STATE #8） |
| `tabdrag` | PASS | 135115 | 标签拖拽：顺序变为「未命名, debug_demo.py」（STATE #11） |
| `about` | PASS | 801492 | 关于模态已打开（STATE #8） |
| `runs` | PASS | 124058 | 运行记录面板：运行记录 (1)  ↑↓ 选择  Enter 详情  Esc 关闭（STATE #4） |
| `runsdelete` | PASS | 133645 | 运行记录删除：标题变为 运行记录 (0)  ↑↓ 选择  Enter 详情  Esc 关闭（STATE #5） |
| `encoding` | PASS | 112799 | 编码切换：UTF-8 重开成功（STATE #14） |
| `shortcuts` | PASS | 856348 | 快捷键模态已打开（STATE #6） |
| `runsdetail` | PASS | 135555 | 运行详情：id + duration 已显示（STATE #5） |
| `runsexport` | PASS | 140755 | 已导出运行记录（STATE #10） |
| `debugcond` | PASS | 134608 | 条件断点：第 1 行条件为 x（STATE #16） |
| `debugattach` | PASS | 168333 | 调试附加：暂停在 compute:1（STATE #12） |
| `debugattachtcp` | PASS | 167813 | TCP attach：暂停在 tcp.py:1（STATE #17） |
| `debugthreads` | PASS | 170276 | 调试线程切换：thread_id=2，帧=worker（STATE #17） |
| `debugcondclear` | PASS | 135877 | 条件断点已清除、断点行仍保留（STATE #26） |
| `debugwatch` | PASS | 169107 | 调试求值：x = 42（STATE #25） |
| `sidebarmenu` | PASS | 123101 | 侧栏右键菜单：新建文件成功（STATE #2） |
| `contentpanel` | PASS | 122698 | 内容面板：大纲显示 compute（STATE #10） |
| `contentclick` | PASS | 122676 | 内容面板点击：跳到大纲条目 compute（STATE #14） |
| `tabclose` | PASS | 130849 | 标签关闭按钮：点击 × 后回到未命名（STATE #7） |
