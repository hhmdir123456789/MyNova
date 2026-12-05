# E2E 结果（自动生成）

- 日志：`run.log`
- 时间：2026-12-05 17:06
- 结果：**36/36 通过**

| 用例 | 结果 | 字节 | 断言 / 错误 |
|---|---|---|---|
| `startup` | PASS | 855706 | center_nonwhite=1.0000 |
| `menu` | PASS | 879633 | center_nonwhite=1.0000 |
| `settings` | PASS | 801705 | center_nonwhite=1.0000 |
| `find` | PASS | 860277 | 查找自动完成：total=43，全程没有点击 |
| `terminal` | PASS | 652750 | center_nonwhite=1.0000 |
| `panel` | PASS | 858809 | center_nonwhite=1.0000 |
| `folding` | PASS | 120786 | folded=1，gutter=1,5,6,7,8 |
| `git` | PASS | 116169 | 提交 'e2e commit'，状态栏 '⎇ master'，工作区干净 |
| `multicursor` | PASS | 111252 | 两行同改（STATE #15），一步撤销且 modified 回 false（STATE #20） |
| `settingskeys` | PASS | 855718 | 设置模态键盘：打开（STATE #9）→ 格式化保存开（STATE #12）→ 关闭（STATE #14），正文未被修改 |
| `altclick` | PASS | 115873 | Alt+点击新增光标（行 0,2，STATE #8），两行同改（STATE #9） |
| `foldclick` | PASS | 125853 | 点行号槽折叠（行号 1..6，STATE #8），再点展开（行号 1..8，STATE #9） |
| `gitdiff` | PASS | 153441 | 面板显示 git diff（STATE #17，+++ b/diff_case.py） |
| `altdrag` | PASS | 118737 | Alt+拖拽 3 行矩形选区（STATE #11），输入后 aZa/bZb/cZc（STATE #13） |
| `scissor` | PASS | 856343 | scissor 生效：clip=1584/1882，body=192..8406；区域 ink=0.0693 / 0.0000 / 0.1128 / 0.3647 |
| `debug` | PASS | 142417 | 断点行 2（STATE #7）；暂停 debug_demo.py:2 且 value=42（STATE #16）；继续后结束（STATE #27） |
| `wasm` | PASS | 158165 | WASM 沙箱：demo()=42，log=hello from wasm（STATE #17，面板可见） |
| `notebook` | PASS | 154464 | Notebook：3 单元、输出 42 + hello notebook（STATE #21，面板可见） |
| `ime` | PASS | 135157 | IME 预编辑：STATE.ime.preedit=にほんご（STATE #16，正文光标处绘制） |
| `projectsearch` | PASS | 121889 | 项目搜索：hits=2、cached=2（STATE #3） |
| `schemes` | PASS | 118714 | 方案面板：显示「演示方案」（STATE #6，面板可见） |
| `hunks` | PASS | 160124 | 逐块对比：面板显示 diff（STATE #16，modified=True） |
| `merge` | PASS | 143138 | 三路合并：结果含 theirs 的 value = 99（STATE #10） |
| `longline` | PASS | 172140 | 长行：20000 字符单行，frame_vertices=2274（STATE #1） |
| `treeops` | PASS | 117470 | 侧栏新建文件：出现 untitled.txt（STATE #12） |
| `tabdrag` | PASS | 133947 | 标签拖拽：顺序变为「未命名, debug_demo.py」（STATE #6） |
| `about` | PASS | 801180 | 关于模态已打开（STATE #9） |
| `runs` | PASS | 123013 | 运行记录面板：运行记录 (1)  ↑↓ 选择  Enter 详情  Esc 关闭（STATE #5） |
| `debugcond` | PASS | 134164 | 条件断点：第 1 行条件为 x（STATE #22） |
| `debugattach` | PASS | 167950 | 调试附加：暂停在 compute:1（STATE #15） |
| `debugthreads` | PASS | 169384 | 调试线程切换：thread_id=2，帧=worker（STATE #16） |
| `debugcondclear` | PASS | 135147 | 条件断点已清除、断点行仍保留（STATE #36） |
| `sidebarmenu` | PASS | 118048 | 侧栏右键菜单：新建文件成功（STATE #2） |
| `contentpanel` | PASS | 121731 | 内容面板：大纲显示 compute（STATE #21） |
| `contentclick` | PASS | 122107 | 内容面板点击：跳到大纲条目 compute（STATE #15） |
| `tabclose` | PASS | 106501 | 标签关闭按钮：点击 × 后回到未命名（STATE #6） |
