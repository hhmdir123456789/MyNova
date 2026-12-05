# E2E 结果（自动生成）

- 日志：`run.log`
- 时间：2026-12-06 01:26
- 结果：**43/43 通过**

| 用例 | 结果 | 字节 | 断言 / 错误 |
|---|---|---|---|
| `startup` | PASS | 859766 | center_nonwhite=1.0000 |
| `menu` | PASS | 883628 | center_nonwhite=1.0000 |
| `settings` | PASS | 805299 | center_nonwhite=1.0000 |
| `find` | PASS | 864305 | 查找自动完成：total=48，全程没有点击 |
| `terminal` | PASS | 656245 | center_nonwhite=1.0000 |
| `panel` | PASS | 862512 | center_nonwhite=1.0000 |
| `folding` | PASS | 124853 | folded=1，gutter=1,5,6,7,8 |
| `git` | PASS | 123551 | 提交 'e2e commit'，状态栏 '⎇ master'，工作区干净 |
| `multicursor` | PASS | 115869 | 两行同改（STATE #12），一步撤销且 modified 回 false（STATE #17） |
| `settingskeys` | PASS | 859866 | 设置模态键盘：打开（STATE #9）→ 格式化保存开（STATE #12）→ 关闭（STATE #14），正文未被修改 |
| `altclick` | PASS | 120193 | Alt+点击新增光标（行 0,2，STATE #4），两行同改（STATE #5） |
| `foldclick` | PASS | 130127 | 点行号槽折叠（行号 1..6，STATE #4），再点展开（行号 1..8，STATE #5） |
| `gitdiff` | PASS | 157447 | 面板显示 git diff（STATE #17，+++ b/diff_case.py） |
| `altdrag` | PASS | 122313 | Alt+拖拽 3 行矩形选区（STATE #7），输入后 aZa/bZb/cZc（STATE #9） |
| `scissor` | PASS | 859646 | scissor 生效：clip=1584/1882，body=192..8406；区域 ink=0.0693 / 0.0000 / 0.1124 / 0.3631 |
| `debug` | PASS | 146838 | 断点行 2（STATE #6）；暂停 debug_demo.py:2 且 value=42（STATE #15）；继续后结束（STATE #26） |
| `wasm` | PASS | 162497 | WASM 沙箱：demo()=42，log=hello from wasm（STATE #12，面板可见） |
| `notebook` | PASS | 158218 | Notebook：3 单元、输出 42 + hello notebook（STATE #14，面板可见） |
| `ime` | PASS | 139497 | IME 预编辑：STATE.ime.preedit=にほんご（STATE #12，正文光标处绘制） |
| `projectsearch` | PASS | 126187 | 项目搜索：hits=2、cached=2（STATE #3） |
| `schemes` | PASS | 126474 | 方案面板：显示「演示方案」（STATE #6，面板可见） |
| `schemeexport` | PASS | 127944 | 导出方案 + 目录列表：scheme-demo.json（STATE #20） |
| `hunks` | PASS | 163618 | 逐块对比：面板显示 diff（STATE #14，modified=True） |
| `merge` | PASS | 146812 | 三路合并：结果含 theirs 的 value = 99（STATE #9） |
| `longline` | PASS | 175946 | 长行：20000 字符单行，frame_vertices=2274（STATE #1） |
| `treeops` | PASS | 121910 | 侧栏新建文件：出现 untitled.txt（STATE #11） |
| `tabdrag` | PASS | 138242 | 标签拖拽：顺序变为「未命名, debug_demo.py」（STATE #7） |
| `about` | PASS | 804527 | 关于模态已打开（STATE #7） |
| `runs` | PASS | 127337 | 运行记录面板：运行记录 (1)  ↑↓ 选择  Enter 详情  Esc 关闭（STATE #5） |
| `runsdelete` | PASS | 136949 | 运行记录删除：标题变为 运行记录 (0)  ↑↓ 选择  Enter 详情  Esc 关闭（STATE #6） |
| `shortcuts` | PASS | 813837 | 快捷键模态已打开（STATE #9） |
| `runsdetail` | PASS | 138552 | 运行详情：id + duration 已显示（STATE #6） |
| `runsexport` | PASS | 143566 | 已导出运行记录（STATE #13） |
| `debugcond` | PASS | 137911 | 条件断点：第 1 行条件为 x（STATE #21） |
| `debugattach` | PASS | 171538 | 调试附加：暂停在 compute:1（STATE #16） |
| `debugattachtcp` | PASS | 170979 | TCP attach：暂停在 tcp.py:1（STATE #16） |
| `debugthreads` | PASS | 173423 | 调试线程切换：thread_id=2，帧=worker（STATE #18） |
| `debugcondclear` | PASS | 139112 | 条件断点已清除、断点行仍保留（STATE #38） |
| `debugwatch` | PASS | 172275 | 调试求值：x = 42（STATE #29） |
| `sidebarmenu` | PASS | 121782 | 侧栏右键菜单：新建文件成功（STATE #2） |
| `contentpanel` | PASS | 126064 | 内容面板：大纲显示 compute（STATE #17） |
| `contentclick` | PASS | 125869 | 内容面板点击：跳到大纲条目 compute（STATE #19） |
| `tabclose` | PASS | 110770 | 标签关闭按钮：点击 × 后回到未命名（STATE #10） |
