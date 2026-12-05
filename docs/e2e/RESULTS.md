# E2E 结果（自动生成）

- 日志：`run.log`
- 时间：2026-12-05 17:44
- 结果：**39/39 通过**

| 用例 | 结果 | 字节 | 断言 / 错误 |
|---|---|---|---|
| `startup` | PASS | 856005 | center_nonwhite=1.0000 |
| `menu` | PASS | 1916068 | center_nonwhite=0.9893 |
| `settings` | PASS | 802205 | center_nonwhite=1.0000 |
| `find` | PASS | 860594 | 查找自动完成：total=43，全程没有点击 |
| `terminal` | PASS | 653285 | center_nonwhite=1.0000 |
| `panel` | PASS | 859161 | center_nonwhite=1.0000 |
| `folding` | PASS | 121203 | folded=1，gutter=1,5,6,7,8 |
| `git` | PASS | 119641 | 提交 'e2e commit'，状态栏 '⎇ master'，工作区干净 |
| `multicursor` | PASS | 111777 | 两行同改（STATE #20），一步撤销且 modified 回 false（STATE #25） |
| `settingskeys` | PASS | 856650 | 设置模态键盘：打开（STATE #11）→ 格式化保存开（STATE #14）→ 关闭（STATE #16），正文未被修改 |
| `altclick` | PASS | 116395 | Alt+点击新增光标（行 0,2，STATE #9），两行同改（STATE #10） |
| `foldclick` | PASS | 126397 | 点行号槽折叠（行号 1..6，STATE #6），再点展开（行号 1..8，STATE #7） |
| `gitdiff` | PASS | 153990 | 面板显示 git diff（STATE #20，+++ b/diff_case.py） |
| `altdrag` | PASS | 119161 | Alt+拖拽 3 行矩形选区（STATE #17），输入后 aZa/bZb/cZc（STATE #19） |
| `scissor` | PASS | 856680 | scissor 生效：clip=1584/1882，body=192..8406；区域 ink=0.0693 / 0.0000 / 0.1125 / 0.3645 |
| `debug` | PASS | 142805 | 断点行 2（STATE #12）；暂停 debug_demo.py:2 且 value=42（STATE #21）；继续后结束（STATE #32） |
| `wasm` | PASS | 158644 | WASM 沙箱：demo()=42，log=hello from wasm（STATE #21，面板可见） |
| `notebook` | PASS | 154407 | Notebook：3 单元、输出 42 + hello notebook（STATE #19，面板可见） |
| `ime` | PASS | 136200 | IME 预编辑：STATE.ime.preedit=にほんご（STATE #21，正文光标处绘制） |
| `projectsearch` | PASS | 122409 | 项目搜索：hits=2、cached=2（STATE #3） |
| `schemes` | PASS | 123227 | 方案面板：显示「演示方案」（STATE #5，面板可见） |
| `hunks` | PASS | 160102 | 逐块对比：面板显示 diff（STATE #18，modified=True） |
| `merge` | PASS | 142978 | 三路合并：结果含 theirs 的 value = 99（STATE #15） |
| `longline` | PASS | 172032 | 长行：20000 字符单行，frame_vertices=2274（STATE #1） |
| `treeops` | PASS | 117994 | 侧栏新建文件：出现 untitled.txt（STATE #11） |
| `tabdrag` | PASS | 134985 | 标签拖拽：顺序变为「未命名, debug_demo.py」（STATE #11） |
| `about` | PASS | 801739 | 关于模态已打开（STATE #10） |
| `runs` | PASS | 124145 | 运行记录面板：运行记录 (1)  ↑↓ 选择  Enter 详情  Esc 关闭（STATE #5） |
| `runsdelete` | PASS | 132583 | 运行记录删除：标题变为 运行记录 (0)  ↑↓ 选择  Enter 详情  Esc 关闭（STATE #5） |
| `shortcuts` | PASS | 810841 | 快捷键模态已打开（STATE #16） |
| `runsdetail` | PASS | 134889 | 运行详情：id + duration 已显示（STATE #5） |
| `debugcond` | PASS | 134139 | 条件断点：第 1 行条件为 x（STATE #25） |
| `debugattach` | PASS | 167856 | 调试附加：暂停在 compute:1（STATE #19） |
| `debugthreads` | PASS | 170514 | 调试线程切换：thread_id=2，帧=worker（STATE #21） |
| `debugcondclear` | PASS | 136240 | 条件断点已清除、断点行仍保留（STATE #43） |
| `sidebarmenu` | PASS | 117816 | 侧栏右键菜单：新建文件成功（STATE #2） |
| `contentpanel` | PASS | 122013 | 内容面板：大纲显示 compute（STATE #21） |
| `contentclick` | PASS | 121981 | 内容面板点击：跳到大纲条目 compute（STATE #22） |
| `tabclose` | PASS | 107142 | 标签关闭按钮：点击 × 后回到未命名（STATE #10） |
