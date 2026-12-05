# E2E 结果（自动生成）

- 日志：`run.log`
- 时间：2026-12-05 20:20
- 结果：**41/41 通过**

| 用例 | 结果 | 字节 | 断言 / 错误 |
|---|---|---|---|
| `startup` | PASS | 856648 | center_nonwhite=1.0000 |
| `menu` | PASS | 880677 | center_nonwhite=1.0000 |
| `settings` | PASS | 802811 | center_nonwhite=1.0000 |
| `find` | PASS | 861195 | 查找自动完成：total=45，全程没有点击 |
| `terminal` | PASS | 652672 | center_nonwhite=1.0000 |
| `panel` | PASS | 859256 | center_nonwhite=1.0000 |
| `folding` | PASS | 121890 | folded=1，gutter=1,5,6,7,8 |
| `git` | PASS | 120113 | 提交 'e2e commit'，状态栏 '⎇ master'，工作区干净 |
| `multicursor` | PASS | 112382 | 两行同改（STATE #18），一步撤销且 modified 回 false（STATE #23） |
| `settingskeys` | PASS | 856102 | 设置模态键盘：打开（STATE #21）→ 格式化保存开（STATE #24）→ 关闭（STATE #26），正文未被修改 |
| `altclick` | PASS | 116386 | Alt+点击新增光标（行 0,2，STATE #11），两行同改（STATE #12） |
| `foldclick` | PASS | 126360 | 点行号槽折叠（行号 1..6，STATE #14），再点展开（行号 1..8，STATE #15） |
| `gitdiff` | PASS | 118859 | 面板显示 git diff（STATE #26，+++ b/diff_case.py） |
| `altdrag` | PASS | 119323 | Alt+拖拽 3 行矩形选区（STATE #11），输入后 aZa/bZb/cZc（STATE #13） |
| `scissor` | PASS | 856148 | scissor 生效：clip=1584/1882，body=192..8406；区域 ink=0.0693 / 0.0000 / 0.1125 / 0.3650 |
| `debug` | PASS | 142934 | 断点行 2（STATE #11）；暂停 debug_demo.py:2 且 value=42（STATE #20）；继续后结束（STATE #31） |
| `wasm` | PASS | 159325 | WASM 沙箱：demo()=42，log=hello from wasm（STATE #33，面板可见） |
| `notebook` | PASS | 154403 | Notebook：3 单元、输出 42 + hello notebook（STATE #22，面板可见） |
| `ime` | PASS | 135684 | IME 预编辑：STATE.ime.preedit=にほんご（STATE #25，正文光标处绘制） |
| `projectsearch` | PASS | 122391 | 项目搜索：hits=2、cached=2（STATE #3） |
| `schemes` | PASS | 137280 | 方案面板：显示「演示方案」（STATE #5，面板可见） |
| `schemeexport` | PASS | 123950 | 导出方案 + 目录列表：scheme-demo.json（STATE #21） |
| `hunks` | PASS | 160101 | 逐块对比：面板显示 diff（STATE #20，modified=True） |
| `merge` | PASS | 142983 | 三路合并：结果含 theirs 的 value = 99（STATE #18） |
| `longline` | PASS | 172053 | 长行：20000 字符单行，frame_vertices=2274（STATE #1） |
| `treeops` | PASS | 117086 | 侧栏新建文件：出现 untitled.txt（STATE #11） |
| `tabdrag` | PASS | 134962 | 标签拖拽：顺序变为「未命名, debug_demo.py」（STATE #14） |
| `about` | PASS | 802298 | 关于模态已打开（STATE #8） |
| `runs` | PASS | 123538 | 运行记录面板：运行记录 (1)  ↑↓ 选择  Enter 详情  Esc 关闭（STATE #4） |
| `runsdelete` | PASS | 133509 | 运行记录删除：标题变为 运行记录 (0)  ↑↓ 选择  Enter 详情  Esc 关闭（STATE #5） |
| `shortcuts` | PASS | 810745 | 快捷键模态已打开（STATE #15） |
| `runsdetail` | PASS | 131984 | 运行详情：id + duration 已显示（STATE #6） |
| `runsexport` | PASS | 139483 | 已导出运行记录（STATE #12） |
| `debugcond` | PASS | 134700 | 条件断点：第 1 行条件为 x（STATE #26） |
| `debugattach` | PASS | 168507 | 调试附加：暂停在 compute:1（STATE #17） |
| `debugthreads` | PASS | 169826 | 调试线程切换：thread_id=2，帧=worker（STATE #26） |
| `debugcondclear` | PASS | 135612 | 条件断点已清除、断点行仍保留（STATE #46） |
| `sidebarmenu` | PASS | 122196 | 侧栏右键菜单：新建文件成功（STATE #2） |
| `contentpanel` | PASS | 122182 | 内容面板：大纲显示 compute（STATE #21） |
| `contentclick` | PASS | 122031 | 内容面板点击：跳到大纲条目 compute（STATE #24） |
| `tabclose` | PASS | 107779 | 标签关闭按钮：点击 × 后回到未命名（STATE #15） |
