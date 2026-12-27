# MyNova 窗口 E2E 冒烟用例（59 类，含 4 条 opt-in：startup / menu / settings / find / terminal / panel /
# folding / git / multicursor / settingskeys / altclick / foldclick / gitdiff / altdrag /
# scissor / debug / wasm / notebook / ime / projectsearch / schemes / hunks / merge / longline / treeops / contentpanel / contentclick / tabclose / tabdrag / about / runs / debugcond / debugattach / sidebarmenu / debugthreads / debugcondclear / runsdelete / shortcuts / runsdetail / runsexport / schemeexport；opt-in：debug-real / ssh）。
#
# 依赖（已构建好，脚本不会重新编译主应用）：
#   target\debug\mynova-app.exe
#   tools\e2e\target\debug\e2e.exe
#
# 每条用例都会：Start-Process 启动 mynova-app（打开用例文件）
#   → 按 PID + 标题锁定窗口 → 把窗口摆到屏幕内 → 发按键/点击 → 截图
#   → 校验 e2e 退出码 / PNG 是否生成 / 白帧比例 / 标题未被改成 "*"（按键漏进正文）
#   → 解析应用 stderr 里的 STATE JSON 做语义断言（折叠行号、Git 提交、多光标同改）
#   → 只杀掉本用例启动的进程。
#
# 用例文件：默认 README.md；用例可用 Fixture 指定 tools\e2e\fixtures\ 下的文件，
# 命令行 -File 可临时覆盖**所有**用例打开的文件（逐个手工复现时用）。
#
# 桌面互斥：本脚本会在 %TEMP%\mynova-desktop-e2e.lock 上拿锁再跑 GUI 用例，
# 避免和其它子代理/用户的自动化同时抢前台导致按键串窗。锁内容为 pid/时间戳/用例名；
# 其它脚本可复用同一路径同一格式（见 docs/e2e/README.md「桌面互斥」）。
#
# 用法：
#   pwsh -File tools\e2e\cases.ps1
#   pwsh -File tools\e2e\cases.ps1 -OutDir docs\e2e -SettleMs 800
#   pwsh -File tools\e2e\cases.ps1 -File tools\e2e\fixtures\fold.py
#   pwsh -File tools\e2e\cases.ps1 -LockWaitSec 0 -NoLock   # 明确知道桌面空闲时跳过锁
[CmdletBinding()]
param(
    # 仓库根目录（默认从脚本位置推两层）
    [string]$Root = '',
    # 截图输出目录
    [string]$OutDir = '',
    # 应用 exe（默认现有 debug 构建，禁止本脚本触发主应用编译）
    [string]$AppExe = '',
    # e2e CLI
    [string]$E2eExe = '',
    # 等待窗口出现的最长时间
    [int]$WaitMs = 12000,
    # 每次按键/截图之间的稳定等待。首帧渲染在字体加载完成后才出来，
    # 现有构建实测 first render ~2.7s，所以默认给足 3s。
    [int]$SettleMs = 3000,
    # 物理像素窗口矩形 x,y,w,h；窗口原始位置在 1536 宽屏幕下会伸出屏幕右侧，
    # 导致右对齐的菜单栏/下拉被裁掉，所以先移动并缩小。
    [string]$WindowRect = '0,0,1900,1000',
    # e2e 按键序列中相邻两条描述之间的等待（毫秒）。
    # 400ms 是实测在共享桌面上抢前台也不容易丢 SHIFT/串窗的经验值。
    [int]$KeyDelayMs = 400,
    # 桌面锁文件（默认 %TEMP%\mynova-desktop-e2e.lock）
    [string]$LockPath = '',
    # 等锁最长时间（秒）；超时以退出码 2 结束，不会在没锁的情况下开跑
    [int]$LockWaitSec = 600,
    # 锁超过这个秒数视为陈旧锁并接管
    [int]$LockStaleSec = 600,
    # 明确跳过桌面锁（仅当确认桌面空闲时使用）
    [switch]$NoLock,
    # 覆盖所有用例打开的文件（绝对路径或相对 Root）；空 = 各用例自己的 Fixture/README.md
    [string]$File = '',
    # fixture 目录（默认 tools\e2e\fixtures）
    [string]$FixtureDir = '',
    # 白帧判定的中心非白比例下限；新用例会在用例内单独提高
    [double]$MinNonWhite = 0.005,
    # 只跑指定用例（逗号分隔、支持通配符），如 -Only folding,git,multicursor
    [string]$Only = '',
    # 快档：只跑标记 Fast 的语义用例（约 10 条，2 分钟）；全量留给里程碑/CI
    [switch]$Fast,
    [switch]$Full
)

$ErrorActionPreference = 'Stop'

if (-not $Root) {
    $Root = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
}
if (-not $OutDir) {
    $OutDir = Join-Path $Root 'docs\e2e'
}
if (-not $AppExe) { $AppExe = Join-Path $Root 'target\debug\mynova-app.exe' }
if (-not $E2eExe) { $E2eExe = Join-Path $Root 'tools\e2e\target\debug\e2e.exe' }
if (-not $LockPath) { $LockPath = Join-Path $env:TEMP 'mynova-desktop-e2e.lock' }
if (-not $FixtureDir) { $FixtureDir = Join-Path $Root 'tools\e2e\fixtures' }

if (-not (Test-Path -LiteralPath $AppExe)) {
    throw "找不到应用 exe: $AppExe（不重新构建主应用，请先确认现有构建存在）"
}
if (-not (Test-Path -LiteralPath $E2eExe)) {
    throw "找不到 e2e.exe: $E2eExe（先在 tools\e2e 下 cargo build）"
}
if (-not (Test-Path -LiteralPath (Join-Path $Root 'README.md'))) {
    throw "找不到 README.md（Root=$Root）"
}
$OutDir = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($OutDir)
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null

# 自动化时关掉 IME：Windows 开着输入法时按键会被送进 IME，
# 应用只会收到 Named(Process)，Alt+E / 字母都不可靠。
$env:MYNOVA_IME = '0'
# 让应用每帧往 stderr 打一行 `STATE {...}` JSON：用例据此断言"画面内容"
# （可见行号/行文本/光标数/Git 摘要），而不是只看截图非白。
$env:MYNOVA_DEBUG_STATE = '1'
# 隔离崩溃备份目录：否则用户真实备份里的旧 .bak 会在启动时弹「恢复最近备份」，
# 把后续按键吃掉（E2E 实测过一次串到旧文件）。恢复功能由 recovery.ps1 专测。
$e2eBackupDir = Join-Path $env:TEMP ("mynova-e2e-backup-" + [System.IO.Path]::GetRandomFileName())
New-Item -ItemType Directory -Force -Path $e2eBackupDir | Out-Null
$env:MYNOVA_BACKUP_DIR = $e2eBackupDir
# 隔离用户设置/会话：否则上一次运行留下的 recent 文件/文件夹、窗口高度、
# format_on_save 会串进下一轮（实测会造成恢复标签/窗口尺寸不同、用例顺序相关失败）。
$e2eSettings = Join-Path $env:TEMP ("mynova-e2e-settings-" + [System.IO.Path]::GetRandomFileName() + ".json")
$env:MYNOVA_SETTINGS = $e2eSettings
# 默认不写 Notebook sidecar（避免把 .mynova 写进 fixtures）；notebooksidecar 用例单独打开。
$env:MYNOVA_NOTEBOOK_SIDECAR = '0'

# ── 桌面互斥锁 ──────────────────────────────────────────────────

function Read-DesktopLock {
    if (-not (Test-Path -LiteralPath $LockPath)) { return $null }
    $info = [pscustomobject]@{
        Raw = ''
        Pid = 0
        At  = [datetime]::MinValue
        Case = ''
    }
    try {
        $info.Raw = [System.IO.File]::ReadAllText($LockPath)
    }
    catch {
        return $null
    }
    # 兼容两种锁格式：
    #   本脚本:      pid=1234\n ts=<ISO>\n case=cases.ps1
    #   recovery.ps1: recovery.ps1 pid=1234 at <ISO>        （单行，原子 CreateNew 创建）
    if ($info.Raw -match 'pid=(\d+)') { $info.Pid = [int]$Matches[1] }
    $tsText = $null
    if ($info.Raw -match 'ts=([^\s;]+)') { $tsText = $Matches[1] }
    elseif ($info.Raw -match '\bat\s+([0-9T:\.\+\-Z]+)') { $tsText = $Matches[1] }
    if ($tsText) {
        $parsed = [datetime]::MinValue
        if ([datetime]::TryParse($tsText, [cultureinfo]::InvariantCulture, [System.Globalization.DateTimeStyles]::RoundtripKind, [ref]$parsed)) {
            $info.At = $parsed
        }
    }
    if ($info.Raw -match 'case=(.+?)\s*$') { $info.Case = $Matches[1] }
    if ($info.At -eq [datetime]::MinValue) {
        # 内容不完整/格式不认识：退化为文件修改时间，避免永远等不到陈旧判定
        try { $info.At = (Get-Item -LiteralPath $LockPath).LastWriteTime } catch { $info.At = Get-Date }
    }
    return $info
}

function New-DesktopLockFile {
    # 用 CreateNew + FileShare.None 原子建锁：两个脚本同时抢只会有一个成功。
    $text = @(
        "pid=$PID"
        "ts=$((Get-Date).ToString('o'))"
        "case=cases.ps1"
    ) -join "`n"
    $bytes = [System.Text.UTF8Encoding]::new($false).GetBytes($text)
    try {
        $fs = [System.IO.File]::Open(
            $LockPath,
            [System.IO.FileMode]::CreateNew,
            [System.IO.FileAccess]::Write,
            [System.IO.FileShare]::None)
    }
    catch [System.IO.IOException] {
        return $false
    }
    try {
        $fs.Write($bytes, 0, $bytes.Length)
        $fs.Flush()
    }
    finally {
        $fs.Dispose()
    }
    return $true
}

function Remove-DesktopLock {
    if (-not (Test-Path -LiteralPath $LockPath)) { return }
    $info = Read-DesktopLock
    # 只删自己创建的锁；pid=0（格式不认识）时不动，避免误删别人的锁。
    if ($null -ne $info -and $info.Pid -eq $PID) {
        Remove-Item -LiteralPath $LockPath -Force -ErrorAction SilentlyContinue
    }
}

function Acquire-DesktopLock {
    $deadline = (Get-Date).AddSeconds($LockWaitSec)
    while ($true) {
        if (New-DesktopLockFile) {
            Write-Host "桌面锁: 已获取 $LockPath"
            return $true
        }
        $info = Read-DesktopLock
        if ($null -eq $info) {
            Start-Sleep -Milliseconds 200
            continue
        }
        $ageSec = ((Get-Date) - $info.At).TotalSeconds
        if ($ageSec -gt $LockStaleSec) {
            Write-Host ("桌面锁: 接管 {0:N0}s 前的陈旧锁（pid={1}, case={2}）" -f $ageSec, $info.Pid, $info.Case)
            Remove-Item -LiteralPath $LockPath -Force -ErrorAction SilentlyContinue
            continue
        }
        if ((Get-Date) -ge $deadline) {
            Write-Host ("桌面锁: 等待 {0}s 仍被 pid={1} 占用（case={2}），放弃" -f $LockWaitSec, $info.Pid, $info.Case) -ForegroundColor Yellow
            return $false
        }
        Write-Host ("桌面锁: 被 pid={0} 占用（case={1}，{2:N0}s 前），等待中..." -f $info.Pid, $info.Case, $ageSec)
        Start-Sleep -Milliseconds 2000
    }
}

# ── 用例文件 / 状态断言 ────────────────────────────────────────

function Resolve-CaseFile {
    param($Case)
    if ($File) {
        if ([System.IO.Path]::IsPathRooted($File)) { return $File }
        return (Join-Path $Root $File)
    }
    if ($Case['Fixture']) { return (Join-Path $FixtureDir $Case['Fixture']) }
    return (Join-Path $Root 'README.md')
}

# 读应用 stderr 里的 STATE JSON 行（MYNOVA_DEBUG_STATE=1 时每帧一行）。
function Read-StateObjects {
    param([string]$LogPath)
    $objects = @()
    if (-not (Test-Path -LiteralPath $LogPath)) { return $objects }
    foreach ($line in @(Get-Content -LiteralPath $LogPath -Encoding UTF8 -ErrorAction SilentlyContinue)) {
        if ($line -notmatch '^STATE (.+)$') { continue }
        try { $objects += ($Matches[1] | ConvertFrom-Json) } catch { }
    }
    return $objects
}

# 折叠：用「视图」菜单（ALT+V 打开，第 8 项）折叠第 1 行的 def 块。
# fold.py 第 1 个 def 占 1–4 行，折叠后行号应变成 1,5,6,...
function Assert-FoldingState {
    param($Ctx)
    $states = @($Ctx.States)
    if ($states.Count -eq 0) { throw '没有收到 STATE 行（MYNOVA_DEBUG_STATE 没生效？）' }
    $last = $states[-1]
    $gutter = @($last.gutter)
    if ($gutter.Count -lt 2) { throw "可见行号不足：$($gutter -join ',')" }
    if ($gutter[0] -ne 1 -or $gutter[1] -ne 5) {
        throw "折叠后行号应以 1,5 开头，实际 $($gutter -join ',')"
    }
    if ([int]$last.folded -lt 1) { throw "folded=$($last.folded)（没有折叠任何块）" }
    return "folded=$($last.folded)，gutter=$($gutter -join ',')"
}

# Git：在 %TEMP% 的临时仓库里造 1 个基线提交 + 1 个未提交改动，
# 应用里「Git 提交」输入 e2e commit，断言仓库出现第 2 个提交且工作区干净。
function New-GitFixture {
    $dir = Join-Path $env:TEMP ("mynova-git-e2e-" + [System.IO.Path]::GetRandomFileName())
    New-Item -ItemType Directory -Force -Path $dir | Out-Null
    # 原生命令的 stderr 一律丢进 $null：脚本开了 $ErrorActionPreference=Stop，
    # `2>&1` 会把 git 的 "LF will be replaced by CRLF" 警告变成终止性错误。
    git -C $dir init -q 2>$null | Out-Null
    git -C $dir config user.email 'e2e@example.com' 2>$null
    git -C $dir config user.name 'e2e' 2>$null
    git -C $dir config core.autocrlf false 2>$null
    $file = Join-Path $dir 'git_case.py'
    [System.IO.File]::WriteAllText($file, "print('base')`n", [System.Text.UTF8Encoding]::new($false))
    git -C $dir add -A 2>$null | Out-Null
    git -C $dir commit -q -m 'base' 2>$null | Out-Null
    [System.IO.File]::WriteAllText($file, "print('changed')`n", [System.Text.UTF8Encoding]::new($false))
    $script:gitRepo = $dir
    return $file
}

# Git diff 接 UI：同样的临时仓库，但**不提交**改动，让「与磁盘比较」走 git diff。
function New-GitDiffFixture {
    $dir = Join-Path $env:TEMP ("mynova-gitdiff-e2e-" + [System.IO.Path]::GetRandomFileName())
    New-Item -ItemType Directory -Force -Path $dir | Out-Null
    git -C $dir init -q 2>$null | Out-Null
    git -C $dir config user.email 'e2e@example.com' 2>$null
    git -C $dir config user.name 'e2e' 2>$null
    git -C $dir config core.autocrlf false 2>$null
    $file = Join-Path $dir 'diff_case.py'
    [System.IO.File]::WriteAllText($file, "print('base')`n", [System.Text.UTF8Encoding]::new($false))
    git -C $dir add -A 2>$null | Out-Null
    git -C $dir commit -q -m 'base' 2>$null | Out-Null
    [System.IO.File]::WriteAllText($file, "print('changed')`n", [System.Text.UTF8Encoding]::new($false))
    $script:gitDiffRepo = $dir
    return $file
}

function Assert-GitCase {
    param($Ctx)
    $repo = $script:gitRepo
    if (-not $repo) { throw '临时仓库未创建' }
    if (-not $repo.StartsWith($env:TEMP, [System.StringComparison]::OrdinalIgnoreCase)) {
        throw "拒绝在临时目录外断言 Git 提交：$repo"
    }
    $log = @(git -C $repo log --format='%s' 2>$null)
    if ($LASTEXITCODE -ne 0) { throw "git log 失败：$($log -join ' ')" }
    if ($log.Count -ne 2) { throw "提交数应为 2，实际 $($log.Count)：$($log -join ' / ')" }
    # 宿主 CapsLock 可能为 ON，模态里输入的是大写，所以忽略大小写断言。
    if ($log[0] -notmatch '(?i)^e2e commit$') { throw "最新提交信息不对：$($log[0])" }
    $dirty = @(git -C $repo status --porcelain 2>$null | Where-Object { $_ -match '\S' })
    if ($dirty.Count -ne 0) { throw "提交后工作区应干净：$($dirty -join '; ')" }
    $states = @($Ctx.States)
    if ($states.Count -eq 0) { throw '没有收到 STATE 行（MYNOVA_DEBUG_STATE 没生效？）' }
    $last = $states[-1]
    if ("$($last.git)" -notmatch '⎇\s+(master|main)$') {
        throw "提交后状态栏 Git 摘要应为「⎇ 分支」且无 ±N，实际 '$($last.git)'"
    }
    return "提交 '$($log[0])'，状态栏 '$($last.git)'，工作区干净"
}

# 多光标：Ctrl+Shift+P → 别名 add cursor → 添加光标向下 → 输入 X。
# 断言 STATE 里出现 lines=Xaaa/Xbbb（两行同改，cursors=2），随后 Ctrl+Z
# 一次撤销回到 aaa/bbb（history 里是 compound Edit）。
function Assert-MulticursorCase {
    param($Ctx)
    $states = @($Ctx.States)
    if ($states.Count -eq 0) { throw '没有收到 STATE 行（MYNOVA_DEBUG_STATE 没生效？）' }
    $typedIndex = -1
    for ($i = 0; $i -lt $states.Count; $i++) {
        $s = $states[$i]
        $lines = @($s.lines)
        if ($lines.Count -ge 2 -and $lines[0].ToLower() -eq 'xaaa' -and $lines[1].ToLower() -eq 'xbbb' -and @($s.cursors).Count -eq 2) {
            $typedIndex = $i
            break
        }
    }
    if ($typedIndex -lt 0) {
        throw "没有观察到两行同改（期望 lines=xaaa,xbbb 且 cursors=2）"
    }
    $undoneIndex = -1
    for ($i = $typedIndex + 1; $i -lt $states.Count; $i++) {
        $s = $states[$i]
        $lines = @($s.lines)
        # 撤销回到保存点：标题的 `*` 也要一起消失（modified 必须变回 false）。
        if ($lines.Count -ge 2 -and $lines[0] -eq 'aaa' -and $lines[1] -eq 'bbb' -and $s.modified -eq $false) {
            $undoneIndex = $i
            break
        }
    }
    if ($undoneIndex -lt 0) { throw '一步撤销后没有回到 aaa/bbb（或 modified 没有清掉）' }
    return "两行同改（STATE #$typedIndex），一步撤销且 modified 回 false（STATE #$undoneIndex）"
}

# 设置模态键盘：打开后按字母不能被正文吃掉；↓ 选择「格式化保存」并 Enter，
# 再 ↓ + Enter 选「关闭」。断言 settings.open 的变化与 modified 始终为 false。
function Assert-SettingsKeysCase {
    param($Ctx)
    $states = @($Ctx.States)
    if ($states.Count -eq 0) { throw '没有收到 STATE 行（MYNOVA_DEBUG_STATE 没生效？）' }
    $openIndex = -1
    for ($i = 0; $i -lt $states.Count; $i++) {
        if (@($states[$i].settings)[0].open) { $openIndex = $i; break }
    }
    if ($openIndex -lt 0) { throw '设置模态没有打开（settings.open 一直为 false）' }
    if (@($states[$openIndex].settings)[0].format_on_save) { throw '打开时格式化保存不应已开启' }
    $toggled = -1
    for ($i = $openIndex + 1; $i -lt $states.Count; $i++) {
        $s = @($states[$i].settings)[0]
        if ($s.open -and $s.format_on_save) { $toggled = $i; break }
    }
    if ($toggled -lt 0) { throw '↓+Enter 没有切换「保存时格式化」' }
    $closed = -1
    for ($i = $toggled + 1; $i -lt $states.Count; $i++) {
        if (-not @($states[$i].settings)[0].open) { $closed = $i; break }
    }
    if ($closed -lt 0) { throw '↓+Enter 没有关闭设置模态' }
    # 模态期间按的字母绝不能改正文。
    $leaked = @($states | Where-Object { $_.modified -eq $true })
    if ($leaked.Count -gt 0) { throw "模态打开时按键漏进了正文（modified=true，STATE #$($leaked.Count) 条）" }
    return "设置模态键盘：打开（STATE #$openIndex）→ 格式化保存开（STATE #$toggled）→ 关闭（STATE #$closed），正文未被修改"
}

# Alt+点击：第 3 行行中心点一下（带 ALT），断言出现第 2 个光标；
# 随后输入 Y，断言两行同时出现 Y（主光标行 + 点击行）。
function Assert-AltClickCase {
    param($Ctx)
    $states = @($Ctx.States)
    if ($states.Count -eq 0) { throw '没有收到 STATE 行（MYNOVA_DEBUG_STATE 没生效？）' }
    $clicked = -1
    for ($i = 0; $i -lt $states.Count; $i++) {
        $cursors = @($states[$i].cursors)
        if ($cursors.Count -eq 2 -and $cursors[0] -ne $cursors[1]) { $clicked = $i; break }
    }
    if ($clicked -lt 0) { throw 'Alt+点击后没有出现第二个光标（cursors 仍 <2 或两光标同行）' }
    $cursorLines = @($states[$clicked].cursors)
    $typed = -1
    for ($i = $clicked + 1; $i -lt $states.Count; $i++) {
        $lines = @($states[$i].lines)
        $hit = @(0..($lines.Count - 1) | Where-Object { $lines[$_] -match 'Y' })
        if ($hit.Count -eq 2 -and $hit -contains 0) { $typed = $i; break }
    }
    if ($typed -lt 0) { throw '输入 Y 后没有两行同时出现 Y（只有一行被改）' }
    return "Alt+点击新增光标（行 $($cursorLines -join ',')，STATE #$clicked），两行同改（STATE #$typed）"
}

# 行号槽折叠标记：点第 6 行（def second）的标记 → 行号 1..6 + folded_starts 含 6；
# 再点同一位置 → 展开回 1..8。
function Assert-FoldClickCase {
    param($Ctx)
    $states = @($Ctx.States)
    if ($states.Count -eq 0) { throw '没有收到 STATE 行（MYNOVA_DEBUG_STATE 没生效？）' }
    $foldedAt = -1
    for ($i = 0; $i -lt $states.Count; $i++) {
        $gutter = @($states[$i].gutter)
        $folded = @($states[$i].folded_starts)
        if ($gutter.Count -eq 6 -and $gutter[5] -eq 6 -and $folded -contains 6) { $foldedAt = $i; break }
    }
    if ($foldedAt -lt 0) { throw '点行号槽标记后行号应为 1..6 且 folded_starts 含 6' }
    $openedAt = -1
    for ($i = $foldedAt + 1; $i -lt $states.Count; $i++) {
        $gutter = @($states[$i].gutter)
        $folded = @($states[$i].folded_starts)
        if ($gutter.Count -eq 8 -and $gutter[7] -eq 8 -and $folded.Count -eq 0) { $openedAt = $i; break }
    }
    if ($openedAt -lt 0) { throw '再点一次标记后没有展开回 1..8' }
    return "点行号槽折叠（行号 1..6，STATE #$foldedAt），再点展开（行号 1..8，STATE #$openedAt）"
}

# 查找：不做任何点击，靠防抖到期后的自动重绘出结果（以前 find 用例需要点一下正文）。
function Assert-FindCase {
    param($Ctx)
    $states = @($Ctx.States)
    if ($states.Count -eq 0) { throw '没有收到 STATE 行（MYNOVA_DEBUG_STATE 没生效？）' }
    $last = $states[-1]
    if ([int]$last.find.total -lt 1) { throw "查找没有结果（total=$($last.find.total)）" }
    if (@($last.find.pending)[0] -eq $true) { throw '查找防抖仍然 pending（没有自动重绘）' }
    return "查找自动完成：total=$($last.find.total)，全程没有点击"
}

# Git diff 接 UI：临时仓库里有已提交的 base + 未提交改动，面板要显示 git diff 的 patch。
function Assert-GitDiffCase {
    param($Ctx)
    $repo = $script:gitDiffRepo
    if (-not $repo) { throw '临时仓库未创建' }
    if (-not $repo.StartsWith($env:TEMP, [System.StringComparison]::OrdinalIgnoreCase)) {
        throw "拒绝在临时目录外断言 Git diff：$repo"
    }
    $diff = @(git -C $repo diff 2>$null)
    if ($LASTEXITCODE -ne 0 -or @($diff | Where-Object { $_ -match '\S' }).Count -eq 0) {
        throw "临时仓库没有 diff 输出：$($diff -join ' / ')"
    }
    $states = @($Ctx.States)
    if ($states.Count -eq 0) { throw '没有收到 STATE 行' }
    $shown = -1
    for ($i = 0; $i -lt $states.Count; $i++) {
        $panel = @($states[$i].panel)[0]
        if (-not $panel.visible) { continue }
        $lines = @($panel.lines)
        $hasHeader = @($lines | Where-Object { $_ -match '^diff --git ' }).Count -gt 0
        $hasPlus = @($lines | Where-Object { $_ -match "^\+\s*print\('changed'\)" }).Count -gt 0
        if ($hasHeader -and $hasPlus) { $shown = $i; break }
    }
    if ($shown -lt 0) { throw '底部面板里没有 git diff 的 diff --git / +print(changed) 行' }
    return "面板显示 git diff（STATE #$shown，$(($diff | Where-Object { $_ -match '^\+' } | Select-Object -First 1))）"
}

# Alt+拖拽：第 1 行第 1 列 → 第 3 行第 2 列的矩形选区（3 行），输入后三行同时替换。
function Assert-AltDragCase {
    param($Ctx)
    $states = @($Ctx.States)
    if ($states.Count -eq 0) { throw '没有收到 STATE 行' }
    $dragged = -1
    for ($i = 0; $i -lt $states.Count; $i++) {
        $s = $states[$i]
        $cursors = @($s.cursors)
        if ($cursors.Count -eq 3 -and ($cursors -join ',') -eq '0,1,2' -and [int]$s.extra_selections -eq 2) {
            $dragged = $i
            break
        }
    }
    if ($dragged -lt 0) { throw 'Alt+拖拽后没有 3 行光标 + 2 个额外选区' }
    $typed = -1
    for ($i = $dragged + 1; $i -lt $states.Count; $i++) {
        $lines = @($states[$i].lines)
        if ($lines.Count -ge 3 -and
            $lines[0].ToLower() -eq 'aza' -and
            $lines[1].ToLower() -eq 'bzb' -and
            $lines[2].ToLower() -eq 'czc') {
            $typed = $i
            break
        }
    }
    if ($typed -lt 0) { throw '输入 Z 后三行没有同时替换（期望 aZa/bZb/cZc）' }
    return "Alt+拖拽 3 行矩形选区（STATE #$dragged），输入后 aZa/bZb/cZc（STATE #$typed）"
}

# 内容面板点击：点大纲第一行，跳到 def compute（状态栏 + 光标位置）。
function Assert-ContentClickCase {
    param($Ctx)
    $states = @($Ctx.States)
    if ($states.Count -eq 0) { throw '没有收到 STATE 行（MYNOVA_DEBUG_STATE 没生效？）' }
    $hit = -1
    for ($i = 0; $i -lt $states.Count; $i++) {
        if ("$($states[$i].status)" -match '跳到 def compute') { $hit = $i; break }
    }
    if ($hit -lt 0) {
        throw "点大纲行后没有跳到 compute（最后 status：$($states[-1].status)）"
    }
    return "内容面板点击：跳到大纲条目 compute（STATE #$hit）"
}

# 侧栏新建文件：命令面板 tree new file → 侧栏出现 untitled.txt。
function Assert-TreeCreateCase {
    param($Ctx)
    $states = @($Ctx.States)
    if ($states.Count -eq 0) { throw '没有收到 STATE 行（MYNOVA_DEBUG_STATE 没生效？）' }
    $hit = -1
    for ($i = 0; $i -lt $states.Count; $i++) {
        $rows = @($states[$i].sidebar.rows)
        if ($rows -contains 'untitled.txt') { $hit = $i; break }
    }
    if ($hit -lt 0) {
        $rows = @($states[-1].sidebar.rows) -join ', '
        throw "侧栏没有出现新建的 untitled.txt（最后 rows：$rows）"
    }
    return "侧栏新建文件：出现 untitled.txt（STATE #$hit）"
}

# 右侧 Content 面板：命令面板 content outline → 大纲里出现 compute。
function Assert-ContentPanelCase {
    param($Ctx)
    $states = @($Ctx.States)
    if ($states.Count -eq 0) { throw '没有收到 STATE 行（MYNOVA_DEBUG_STATE 没生效？）' }
    $hit = -1
    for ($i = 0; $i -lt $states.Count; $i++) {
        $panel = $states[$i].right_panel
        if ($null -eq $panel) { continue }
        if ("$($panel.mode)" -ne 'outline') { continue }
        $lines = @($panel.lines) -join "`n"
        if ($lines -match 'compute') { $hit = $i; break }
    }
    if ($hit -lt 0) { throw "右侧面板没有进入大纲或没有 compute（最后 $($states[-1].right_panel.mode)）" }
    return "内容面板：大纲显示 compute（STATE #$hit）"
}

# 标签关闭按钮：点标签右侧 ×，回到单个「未命名」标签。
function Assert-TabCloseCase {
    param($Ctx)
    $states = @($Ctx.States)
    if ($states.Count -eq 0) { throw '没有收到 STATE 行（MYNOVA_DEBUG_STATE 没生效？）' }
    $hit = -1
    for ($i = 0; $i -lt $states.Count; $i++) {
        $tabs = @($states[$i].tabs)
        if ($tabs.Count -eq 1 -and $tabs[0] -eq '未命名') { $hit = $i; break }
    }
    if ($hit -lt 0) {
        $tabs = @($states[-1].tabs) -join ', '
        throw "点标签关闭按钮后没有回到「未命名」（最后 tabs：$tabs）"
    }
    return "标签关闭按钮：点击 × 后回到未命名（STATE #$hit）"
}

# 标签拖拽：两个标签交换顺序。
function Assert-TabDragCase {
    param($Ctx)
    $states = @($Ctx.States)
    $hit = -1
    for ($i = 0; $i -lt $states.Count; $i++) {
        $tabs = @($states[$i].tabs)
        if ($tabs.Count -eq 2 -and $tabs[0] -match '^未命名' -and $tabs[1] -eq 'debug_demo.py') { $hit = $i; break }
    }
    if ($hit -lt 0) { throw "标签拖拽后顺序不对（最后 $(@($states[-1].tabs) -join ', ')）" }
    return "标签拖拽：顺序变为「未命名, debug_demo.py」（STATE #$hit）"
}

# 关于模态。
function Assert-AboutCase {
    param($Ctx)
    $states = @($Ctx.States)
    for ($i = 0; $i -lt $states.Count; $i++) {
        if ($states[$i].about -eq $true) { return "关于模态已打开（STATE #$i）" }
    }
    throw '没有观察到 about=true'
}

# 运行记录面板。
function Assert-RunsCase {
    param($Ctx)
    $states = @($Ctx.States)
    for ($i = 0; $i -lt $states.Count; $i++) {
        if ("$($states[$i].panel.title)" -match '^运行记录') { return "运行记录面板：$($states[$i].panel.title)（STATE #$i）" }
    }
    throw "没有打开运行记录面板（最后 title=$($states[-1].panel.title)）"
}

# 键盘快捷键模态。
function Assert-ShortcutsCase {
    param($Ctx)
    $states = @($Ctx.States)
    for ($i = 0; $i -lt $states.Count; $i++) {
        if ($states[$i].shortcuts -eq $true) { return "快捷键模态已打开（STATE #$i）" }
    }
    throw '没有观察到 shortcuts=true'
}

# 运行详情：Enter 后显示 id/duration/output。
function Assert-RunDetailCase {
    param($Ctx)
    $states = @($Ctx.States)
    for ($i = 0; $i -lt $states.Count; $i++) {
        $lines = @($states[$i].panel.lines) -join "`n"
        if ($lines -match 'id: run-demo' -and $lines -match 'duration:') {
            return "运行详情：id + duration 已显示（STATE #$i）"
        }
    }
    throw "没有看到运行详情（最后 lines=$(@($states[-1].panel.lines) -join ' | ')）"
}

# 导出方案 + 导出目录：状态栏提示，随后面板列出 scheme-demo.json。
function Assert-SchemeExportCase {
    param($Ctx)
    $states = @($Ctx.States)
    $sawExport = $false
    for ($i = 0; $i -lt $states.Count; $i++) {
        if (-not $sawExport -and "$($states[$i].status)" -match '已导出方案') {
            $sawExport = $true
            continue
        }
        if ($sawExport -and "$($states[$i].panel.title)" -match '^导出目录') {
            $lines = @($states[$i].panel.lines) -join "`n"
            if ($lines -match 'scheme-demo\.json') {
                return "导出方案 + 目录列表：scheme-demo.json（STATE #$i）"
            }
        }
    }
    throw "没有看到导出方案/导出目录（最后 title=$($states[-1].panel.title)）"
}

# 导出运行记录：状态栏出现「已导出运行记录」。
function Assert-RunsExportCase {
    param($Ctx)
    $states = @($Ctx.States)
    for ($i = 0; $i -lt $states.Count; $i++) {
        if ("$($states[$i].status)" -match '已导出运行记录') { return "已导出运行记录（STATE #$i）" }
    }
    throw "没有看到导出提示（最后 status=$($states[-1].status)）"
}

# TCP DAP mock：验证 MYNOVA_DAP_TCP 传输（debugpy debugServer 模式的替身）。
function New-DapTcpServer {
    $ErrorActionPreference = 'Continue'
    $script:dapTcpPid = $null
    $log = Join-Path $env:TEMP ("mynova-dap-tcp-" + [guid]::NewGuid().ToString('N') + ".log")
    $proc = Start-Process -FilePath 'python' -ArgumentList @('tools\mock_dap_tcp.py', '5682') `
        -WorkingDirectory $Root -PassThru -WindowStyle Hidden `
        -RedirectStandardOutput $log -RedirectStandardError ($log + '.err')
    $script:dapTcpPid = $proc.Id
    for ($i = 0; $i -lt 40; $i++) {
        if (Get-NetTCPConnection -State Listen -LocalPort 5682 -ErrorAction SilentlyContinue) {
            return (Join-Path $FixtureDir 'debug_demo.py')
        }
        Start-Sleep -Milliseconds 250
    }
    throw "mock TCP DAP 没有监听 5682（日志：$log）"
}

function Remove-DapTcpServer {
    if ($script:dapTcpPid) {
        taskkill /PID $script:dapTcpPid /T /F 2>$null | Out-Null
        $script:dapTcpPid = $null
    }
}

# 调试求值 + 断点列表：evaluate 返回 42，面板出现 ● 断点行。
function Assert-DebugWatchCase {
    param($Ctx)
    $states = @($Ctx.States)
    for ($i = 0; $i -lt $states.Count; $i++) {
        $debug = $states[$i].debug
        $lines = @($states[$i].panel.lines) -join "`n"
        if ("$($debug.eval_result)" -match '42' -and $lines -match '●') {
            return "调试求值：$($debug.eval_result)（STATE #$i）"
        }
    }
    throw "没有看到求值结果或断点列表（最后 eval=$($states[-1].debug.eval_result)）"
}

# TCP attach：状态应 active 且停在 mock 的 tcp.py:1。
function Assert-AttachTcpCase {
    param($Ctx)
    $states = @($Ctx.States)
    for ($i = 0; $i -lt $states.Count; $i++) {
        $debug = $states[$i].debug
        if ($debug.active -and "$($debug.stopped_at)" -match 'tcp\.py:1$') {
            return "TCP attach：暂停在 $($debug.stopped_at)（STATE #$i）"
        }
    }
    throw "TCP attach 没有暂停（最后 status=$($states[-1].debug.status)，active=$($states[-1].debug.active)）"
}

# 真实 attach：等 app 的 adapter 开始监听后，由 attach_wait.py 启动目标连过去。
function New-RealAttachTarget {
    $ErrorActionPreference = 'Continue'
    $fixture = Join-Path $FixtureDir 'attach_demo.py'
    $pidFile = Join-Path $env:TEMP ("mynova-attachpid-" + [guid]::NewGuid().ToString('N') + ".txt")
    $script:realAttachPidFile = $pidFile
    $script:realAttachLauncher = Start-Process -FilePath 'python' -ArgumentList @(
        'tools\attach_wait.py', '5679', $fixture, $pidFile
    ) -WorkingDirectory $Root -PassThru -WindowStyle Hidden
    return $fixture
}

function Remove-RealAttachTarget {
    $ErrorActionPreference = 'Continue'
    if ($script:realAttachPidFile -and (Test-Path -LiteralPath $script:realAttachPidFile)) {
        $childPid = Get-Content -LiteralPath $script:realAttachPidFile -ErrorAction SilentlyContinue
        if ($childPid) {
            taskkill /PID $childPid /T /F 2>$null | Out-Null
        }
    }
    if ($script:realAttachLauncher) {
        taskkill /PID $script:realAttachLauncher.Id /T /F 2>$null | Out-Null
        $script:realAttachLauncher = $null
    }
}

# 真实 attach：暂停在 attach_demo.py:1。
function Assert-RealAttachCase {
    param($Ctx)
    $states = @($Ctx.States)
    for ($i = 0; $i -lt $states.Count; $i++) {
        $debug = $states[$i].debug
        if ($debug.active -and "$($debug.stopped_at)" -match 'attach_demo\.py:1$') {
            return "真实 attach：暂停在 $($debug.stopped_at)（STATE #$i）"
        }
    }
    throw "真实 attach 没有暂停（最后 status=$($states[-1].debug.status)，active=$($states[-1].debug.active)）"
}

# SSH 读远程文件：状态栏提示 + 标签名 remote_demo.py。
function Assert-SshReadCase {
    param($Ctx)
    $states = @($Ctx.States)
    for ($i = 0; $i -lt $states.Count; $i++) {
        $tabs = @($states[$i].tabs) -join ','
        if ("$($states[$i].status)" -match '远程文件已读取' -and $tabs -match 'remote_demo') {
            return "SSH 读远程文件：remote_demo.py 已打开（STATE #$i）"
        }
    }
    throw "没有读取远程文件（最后 status=$($states[-1].status)）"
}

# cell 内联编辑：F2 把 cell 放进编辑器，Ctrl+S 写回。
function Assert-NotebookCellEditCase {
    param($Ctx)
    $states = @($Ctx.States)
    $doc = $env:MYNOVA_NOTEBOOK
    $text = Get-Content -LiteralPath $doc -Raw -Encoding UTF8
    if ($text -match 'value = 42') { throw '编辑后源文件仍是旧内容' }
    if ($text -notmatch '99') { throw '源文件没有编辑后的 99' }
    for ($i = 0; $i -lt $states.Count; $i++) {
        if ("$($states[$i].status)" -match 'cell 已写回源文件') {
            return "cell 内联编辑：F2 + Ctrl+S 写回（STATE #$i）"
        }
    }
    throw "没有看到写回状态（最后 status=$($states[-1].status)）"
}

# Shift+Enter：运行当前 cell 并前进到下一格（Jupyter 习惯）。
function Assert-NotebookAdvanceCase {
    param($Ctx)
    $states = @($Ctx.States)
    for ($i = 0; $i -lt $states.Count; $i++) {
        $notebook = $states[$i].notebook
        if ([int]$notebook.selected -eq 1 -and "$($states[$i].status)" -match '单元 1 执行完成') {
            return "Shift+Enter：执行单元 1 并前进到 2（STATE #$i）"
        }
    }
    throw "没有看到 Shift+Enter 前进（最后 selected=$($states[-1].notebook.selected) status=$($states[-1].status)）"
}

# 图片内嵌：STATE.notebook.image 记录像素尺寸。
function Assert-NotebookImageCase {
    param($Ctx)
    $states = @($Ctx.States)
    for ($i = 0; $i -lt $states.Count; $i++) {
        $image = $states[$i].notebook.image
        if ($null -ne $image -and [int]$image[0] -eq 8 -and [int]$image[1] -eq 4 -and "$($states[$i].status)" -match '内嵌图片') {
            return "图片内嵌：8×4 RGB（STATE #$i）"
        }
    }
    throw "没有看到内嵌图片（最后 image=$($states[-1].notebook.image)）"
}

# 富输出白名单：只显示 text/plain，JS 输出被省略。
function Assert-NotebookOutputsCase {
    param($Ctx)
    $states = @($Ctx.States)
    for ($i = 0; $i -lt $states.Count; $i++) {
        $lines = @($states[$i].panel.lines) -join "`n"
        if ($lines -match 'rich-42' -and $lines -match '\[table\] a \| b' -and $lines -match 'script output' -and $lines -notmatch 'alert\(1\)') {
            return "富输出：rich-42 展示、JS 省略（STATE #$i）"
        }
    }
    throw "没有看到白名单富输出（最后 lines=$(@($states[-1].panel.lines) -join '|')）"
}

# Notebook cell 增删：临时副本上删两个 cell、再加一个，验证写回源文件。
function Assert-NotebookEditCase {
    param($Ctx)
    $states = @($Ctx.States)
    $doc = $env:MYNOVA_NOTEBOOK
    if (-not $doc) { throw 'MYNOVA_NOTEBOOK 未设置' }
    $text = Get-Content -LiteralPath $doc -Raw -Encoding UTF8
    if ($text -match 'value = 42') { throw '删除后源文件仍含 value = 42' }
    if ($text -notmatch 'print\(') { throw '源文件丢了 print cell' }
    $marks = ([regex]::Matches($text, '# %%')).Count
    if ($marks -ne 2) { throw "源文件 cell 标记数=$marks" }
    for ($i = 0; $i -lt $states.Count; $i++) {
        $notebook = $states[$i].notebook
        if ([int]$notebook.count -eq 2 -and [int]$notebook.selected -eq 1) {
            return "cell 增删：count=2、selected=1（STATE #$i）"
        }
    }
    throw "没有看到增删后的 count/selected（最后 count=$($states[-1].notebook.count) selected=$($states[-1].notebook.selected)）"
}

# Notebook cell UI：↓ 选择第 3 个 cell，Enter 单 cell 执行。
function Assert-NotebookCellCase {
    param($Ctx)
    $states = @($Ctx.States)
    for ($i = 0; $i -lt $states.Count; $i++) {
        $notebook = $states[$i].notebook
        $lines = @($states[$i].panel.lines) -join "`n"
        if ([int]$notebook.selected -eq 2 -and $lines -match '单元 3/3' -and "$($states[$i].status)" -match '单元 3 执行完成') {
            return "Notebook cell UI：选中第 3 个 cell 并执行（STATE #$i）"
        }
    }
    throw "没有看到 cell 选择/执行（最后 selected=$($states[-1].notebook.selected) status=$($states[-1].status)）"
}

# Notebook sidecar：输出写到 .mynova/notebook/<stem>/outputs.json。
function Assert-NotebookSidecarCase {
    param($Ctx)
    $doc = $env:MYNOVA_NOTEBOOK
    if (-not $doc) { throw 'MYNOVA_NOTEBOOK 未设置' }
    $dir = Split-Path -Parent $doc
    $side = Join-Path $dir '.mynova\notebook\demo\outputs.json'
    if (-not (Test-Path -LiteralPath $side)) { throw "sidecar 不存在：$side" }
    $text = Get-Content -LiteralPath $side -Raw -Encoding UTF8
    if ($text -notmatch '42' -or $text -notmatch 'hello notebook') {
        throw "sidecar 内容不对：$text"
    }
    return "Notebook sidecar：$side"
}

# Notebook 另存 .py：输出文件含 # %% 与 cell 内容。
function Assert-NotebookSavePyCase {
    param($Ctx)
    $path = $env:MYNOVA_NOTEBOOK_OUT
    if (-not (Test-Path -LiteralPath $path)) { throw "另存 .py 没有生成文件：$path" }
    $text = Get-Content -LiteralPath $path -Raw -Encoding UTF8
    if ($text -notmatch '# %%') { throw '.py 输出里没有 # %% cell 标记' }
    if ($text -notmatch 'hello notebook') { throw '.py 输出里没有 hello notebook' }
    return "另存 .py：$path 含 cell 标记与内容"
}

# Notebook 导出 .ipynb：JSON 可解析、nbformat=4、3 个 cell。
function Assert-NotebookExportCase {
    param($Ctx)
    $path = $env:MYNOVA_NOTEBOOK_OUT
    if (-not (Test-Path -LiteralPath $path)) { throw "导出 .ipynb 没有生成文件：$path" }
    $json = Get-Content -LiteralPath $path -Raw -Encoding UTF8 | ConvertFrom-Json
    if ([int]$json.nbformat -ne 4) { throw "导出 nbformat=$($json.nbformat)" }
    $count = @($json.cells).Count
    if ($count -ne 3) { throw "导出 cells=$count" }
    return "导出 .ipynb：nbformat=4、3 cells"
}

# 编码切换：GBK fixture 按 UTF-8 重开后 STATE.encoding 变化。
function Assert-EncodingCase {
    param($Ctx)
    $states = @($Ctx.States)
    for ($i = 0; $i -lt $states.Count; $i++) {
        if ("$($states[$i].encoding)" -eq 'UTF-8' -and "$($states[$i].status)" -match '已按 UTF-8 重新打开') {
            return "编码切换：UTF-8 重开成功（STATE #$i）"
        }
    }
    throw "没有看到按 UTF-8 重开（最后 encoding=$($states[-1].encoding)）"
}

# 运行记录删除：临时副本里删除唯一一条记录，标题应变成「运行记录 (0)」。
function Assert-RunsDeleteCase {
    param($Ctx)
    $states = @($Ctx.States)
    for ($i = 0; $i -lt $states.Count; $i++) {
        if ("$($states[$i].panel.title)" -match '^运行记录 \(0\)') {
            return "运行记录删除：标题变为 $($states[$i].panel.title)（STATE #$i）"
        }
    }
    throw "没有观察到运行记录被删除（最后 title=$($states[-1].panel.title)）"
}

# 条件断点：输入 x 后 STATE.debug.conditions["2"] == "x"。
function Assert-ConditionCase {
    param($Ctx)
    $states = @($Ctx.States)
    for ($i = 0; $i -lt $states.Count; $i++) {
        $debug = $states[$i].debug
        if ("$($debug.conditions.'1')" -match '^(?i)x$') { return "条件断点：第 1 行条件为 x（STATE #$i）" }
    }
    throw "没有设置条件断点（最后 conditions=$($states[-1].debug.conditions | ConvertTo-Json -Compress)）"
}

# 调试附加：mock 适配器停在 mock.py:1。
function Assert-AttachCase {
    param($Ctx)
    $states = @($Ctx.States)
    for ($i = 0; $i -lt $states.Count; $i++) {
        $debug = $states[$i].debug
        if ($debug.active -and "$($debug.stopped_at)" -match ':1$') { return "调试附加：暂停在 $($debug.stopped_at)（STATE #$i）" }
    }
    throw "没有观察到附加后的暂停（最后 status=$($states[-1].debug.status)）"
}

# 侧栏右键菜单 → 新建文件。
function Assert-SidebarMenuCase {
    param($Ctx)
    $states = @($Ctx.States)
    for ($i = 0; $i -lt $states.Count; $i++) {
        if (@($states[$i].sidebar.rows) -contains 'untitled.txt') { return "侧栏右键菜单：新建文件成功（STATE #$i）" }
    }
    throw '侧栏右键菜单没有创建 untitled.txt'
}

# 调试线程切换：↓ 选中 Worker 线程，Enter 切换后 stackTrace 返回 worker。
function Assert-DebugThreadCase {
    param($Ctx)
    $states = @($Ctx.States)
    for ($i = 0; $i -lt $states.Count; $i++) {
        $debug = $states[$i].debug
        if ([int]$debug.thread_id -eq 2 -and (@($debug.frame_names) -contains 'worker')) {
            return "调试线程切换：thread_id=2，帧=$(@($debug.frame_names) -join ',')（STATE #$i）"
        }
    }
    throw "没有切到 Worker 线程（最后 thread_id=$($states[-1].debug.thread_id)，帧=$(@($states[-1].debug.frame_names) -join ',')）"
}

# 清除条件断点：先设置条件 x，再执行 breakpoint clear condition，条件清空。
function Assert-ConditionClearCase {
    param($Ctx)
    $states = @($Ctx.States)
    $sawCondition = $false
    for ($i = 0; $i -lt $states.Count; $i++) {
        $debug = $states[$i].debug
        if (-not $sawCondition) {
            if ("$($debug.conditions.'1')" -match '^(?i)x$') { $sawCondition = $true }
            continue
        }
        $count = @($debug.conditions.PSObject.Properties).Count
        if ($count -eq 0 -and (@($debug.breakpoints) -contains 1)) {
            return "条件断点已清除、断点行仍保留（STATE #$i）"
        }
    }
    throw "没有观察到条件被清除（最后 conditions=$($states[-1].debug.conditions | ConvertTo-Json -Compress)）"
}

# 逐块对比：改一行后命令面板 hunks，底部面板显示 diff 块。
function Assert-HunksCase {
    param($Ctx)
    $states = @($Ctx.States)
    if ($states.Count -eq 0) { throw '没有收到 STATE 行（MYNOVA_DEBUG_STATE 没生效？）' }
    $hit = -1
    for ($i = 0; $i -lt $states.Count; $i++) {
        $panel = $states[$i].panel
        if ($null -eq $panel -or -not $panel.visible) { continue }
        $joined = (@($panel.lines) -join "`n")
        if ($joined -match 'Zdef|逐块对比') { $hit = $i; break }
    }
    if ($hit -lt 0) { throw '逐块对比面板没有出现 diff 内容' }
    return "逐块对比：面板显示 diff（STATE #$hit，modified=$($states[$hit].modified)）"
}

# 三路合并：MYNOVA_MERGE_THEIRS 指定 theirs，结果进新标签。
function Assert-MergeCase {
    param($Ctx)
    $states = @($Ctx.States)
    if ($states.Count -eq 0) { throw '没有收到 STATE 行（MYNOVA_DEBUG_STATE 没生效？）' }
    $hit = -1
    for ($i = 0; $i -lt $states.Count; $i++) {
        $lines = @($states[$i].lines)
        if ($lines | Where-Object { $_ -match 'value = 99' }) { $hit = $i; break }
    }
    if ($hit -lt 0) { throw '三路合并结果里没有 theirs 的 value = 99' }
    return "三路合并：结果含 theirs 的 value = 99（STATE #$hit）"
}

# 长行顶点压测：20000 字符单行，顶点数必须被右裁剪限制住（<= 20000）。
function Assert-LonglineCase {
    param($Ctx)
    $states = @($Ctx.States)
    if ($states.Count -eq 0) { throw '没有收到 STATE 行（MYNOVA_DEBUG_STATE 没生效？）' }
    $hit = -1
    for ($i = 0; $i -lt $states.Count; $i++) {
        $vertices = [int]$states[$i].frame_vertices
        $lineCount = @($states[$i].lines).Count
        if ($vertices -gt 0 -and $vertices -le 20000 -and $lineCount -eq 1) { $hit = $i; break }
    }
    if ($hit -lt 0) {
        $last = "vertices=$($states[-1].frame_vertices), lines=$(@($states[-1].lines).Count)"
        throw "长行没有满足顶点上限或行数不对（最后：$last）"
    }
    return "长行：20000 字符单行，frame_vertices=$($states[$hit].frame_vertices)（STATE #$hit）"
}

# 项目搜索（侧栏）：打开 fixtures/project 文件夹 → Ctrl+Shift+F → 输入 def，
# 断言命中 2 个文件，且后续字符走内容缓存（search.cached>=2）。
function Assert-ProjectSearchCase {
    param($Ctx)
    $states = @($Ctx.States)
    if ($states.Count -eq 0) { throw '没有收到 STATE 行（MYNOVA_DEBUG_STATE 没生效？）' }
    $hit = -1
    for ($i = 0; $i -lt $states.Count; $i++) {
        $search = $states[$i].search
        if ($null -eq $search) { continue }
        if ([int]$search.hits -ge 2 -and [int]$search.cached -ge 2) { $hit = $i; break }
    }
    if ($hit -lt 0) {
        $last = $states[-1].search | ConvertTo-Json -Compress
        throw "项目搜索没有命中 2 个文件或没有走缓存（最后：$last）"
    }
    return "项目搜索：hits=$($states[$hit].search.hits)、cached=$($states[$hit].search.cached)（STATE #$hit）"
}

# 方案面板：打开 fixtures/project（含 .mynova/schemes/demo.json）→ 命令面板 schemes，
# 面板里必须出现 "演示方案"。
function Assert-SchemesCase {
    param($Ctx)
    $states = @($Ctx.States)
    if ($states.Count -eq 0) { throw '没有收到 STATE 行（MYNOVA_DEBUG_STATE 没生效？）' }
    $hit = -1
    for ($i = 0; $i -lt $states.Count; $i++) {
        $panel = $states[$i].panel
        if ($null -eq $panel -or -not $panel.visible) { continue }
        $lines = @($panel.lines)
        if ($lines | Where-Object { $_ -match '演示方案' }) { $hit = $i; break }
    }
    if ($hit -lt 0) {
        $lines = @($states[-1].panel.lines) -join ' | '
        throw "方案面板没有显示演示方案（最后 panel.lines：$lines）"
    }
    return "方案面板：显示「演示方案」（STATE #$hit，面板可见）"
}

# IME 内联预编辑：命令面板注入预编辑串（与真实 Ime::Preedit 同一渲染路径）。
function Assert-ImeCase {
    param($Ctx)
    $states = @($Ctx.States)
    if ($states.Count -eq 0) { throw '没有收到 STATE 行（MYNOVA_DEBUG_STATE 没生效？）' }
    $hit = -1
    for ($i = 0; $i -lt $states.Count; $i++) {
        $ime = $states[$i].ime
        if ($null -eq $ime) { continue }
        if ("$($ime.preedit)" -eq 'にほんご') { $hit = $i; break }
    }
    if ($hit -lt 0) {
        $last = $states[-1].ime | ConvertTo-Json -Compress
        throw "没有观察到 IME 预编辑串（最后：$last）"
    }
    return "IME 预编辑：STATE.ime.preedit=にほんご（STATE #$hit，正文光标处绘制）"
}

# SSH（opt-in）：系统 OpenSSH 客户端连本地 fixture 服务端（asyncssh），远端回标记。
function Assert-SshCase {
    param($Ctx)
    $states = @($Ctx.States)
    if ($states.Count -eq 0) { throw '没有收到 STATE 行（MYNOVA_DEBUG_STATE 没生效？）' }
    $hit = -1
    for ($i = 0; $i -lt $states.Count; $i++) {
        $remote = $states[$i].remote
        if ($null -eq $remote) { continue }
        if (-not $remote.connected) { continue }
        if ("$($remote.stdout)" -notmatch 'mynova-ssh-ok') { continue }
        if (-not $states[$i].panel.visible) { continue }
        $hit = $i
        break
    }
    if ($hit -lt 0) {
        $last = $states[-1].remote | ConvertTo-Json -Compress
        throw "SSH 没有连接成功或缺少标记输出（最后：$last）"
    }
    return "SSH：连接 $($states[$hit].remote.target) 成功，远端输出含 mynova-ssh-ok（STATE #$hit）"
}

# Notebook：解析 nbformat 4 + Python 内核逐个执行代码单元，断言 3 单元/42/hello notebook。
function Assert-NotebookCase {
    param($Ctx)
    $states = @($Ctx.States)
    if ($states.Count -eq 0) { throw '没有收到 STATE 行（MYNOVA_DEBUG_STATE 没生效？）' }
    $hit = -1
    for ($i = 0; $i -lt $states.Count; $i++) {
        $notebook = $states[$i].notebook
        if ($null -eq $notebook) { continue }
        if ([int]$notebook.cells -ne 3) { continue }
        $outputs = @($notebook.outputs)
        if ($outputs -notcontains '42') { continue }
        if (-not ($outputs | Where-Object { $_ -match 'hello notebook' })) { continue }
        if (-not $states[$i].panel.visible) { continue }
        $hit = $i
        break
    }
    if ($hit -lt 0) {
        $last = $states[-1].notebook | ConvertTo-Json -Compress
        throw "Notebook 演示没有 3 个单元或缺少 42/hello notebook（最后：$last）"
    }
    return "Notebook：3 单元、输出 42 + hello notebook（STATE #$hit，面板可见）"
}

# WASM 沙箱：命令面板跑内置 demo（fuel 上限、无 WASI），断言 demo()=42 + 日志 + 面板。
function Assert-WasmCase {
    param($Ctx)
    $states = @($Ctx.States)
    if ($states.Count -eq 0) { throw '没有收到 STATE 行（MYNOVA_DEBUG_STATE 没生效？）' }
    $hit = -1
    for ($i = 0; $i -lt $states.Count; $i++) {
        $wasm = $states[$i].wasm
        if ($null -eq $wasm) { continue }
        if ([int]$wasm.value -ne 42) { continue }
        if (@($wasm.logs) -notcontains 'hello from wasm') { continue }
        if (-not $states[$i].panel.visible) { continue }
        $hit = $i
        break
    }
    if ($hit -lt 0) {
        $last = $states[-1].wasm
        throw "WASM 沙箱没有返回 demo()=42 或缺少日志/面板（最后 value=$($last.value), logs=$(@($last.logs) -join '; ')）"
    }
    return "WASM 沙箱：demo()=42，log=hello from wasm（STATE #$hit，面板可见）"
}

# 真实 debugpy 联调（opt-in）：需要 `pip install debugpy`，默认不跑，用 -Only debug-real。
function Assert-RealDebugCase {
    param($Ctx)
    $states = @($Ctx.States)
    if ($states.Count -eq 0) { throw '没有收到 STATE 行（MYNOVA_DEBUG_STATE 没生效？）' }
    $stoppedAt = -1
    for ($i = 0; $i -lt $states.Count; $i++) {
        $debug = $states[$i].debug
        if (-not $debug.active) { continue }
        if ("$($debug.stopped_at)" -notmatch 'debug_demo\.py:3$') { continue }
        if (@($debug.variables) -contains 'value = 42  (int)') {
            $stoppedAt = $i
            break
        }
    }
    if ($stoppedAt -lt 0) {
        $last = $states[-1].debug
        throw "真实 debugpy 没有停在 debug_demo.py:3 或变量不对（最后 status=$($last.status), stopped_at=$($last.stopped_at), vars=$(@($last.variables) -join '; ')）"
    }
    $endedAt = -1
    for ($i = $stoppedAt + 1; $i -lt $states.Count; $i++) {
        if (-not $states[$i].debug.active) { $endedAt = $i; break }
    }
    if ($endedAt -lt 0) { throw '真实 debugpy debug continue 后没有 terminated' }
    return "真实 debugpy：暂停 debug_demo.py:3、value=42（STATE #$stoppedAt）；continue 后结束（STATE #$endedAt）"
}

# scissor：正文与覆盖层拆 draw call，只有正文段设 scissor。
# 证据 = MYNOVA_DEBUG_RENDER 的 SCISSOR 行 + 4 个像素区域断言（正文有字/面板空白/
# 面板文字/状态栏文字都还在）。
function Assert-ScissorCase {
    param($Ctx)
    $lines = @(Get-Content -LiteralPath $Ctx.AppLog -Encoding UTF8 -ErrorAction SilentlyContinue |
        Where-Object { $_ -match '^SCISSOR ' })
    if ($lines.Count -eq 0) { throw '没有 SCISSOR 调试行（MYNOVA_DEBUG_RENDER 没生效？）' }
    $last = $lines[-1]
    if ($last -notmatch 'body=(\d+)\.\.(\d+) clip=(-?\d+) width=(\d+) height=(\d+) applied=(\w+)') {
        throw "SCISSOR 行格式不对：$last"
    }
    $bodyStart = [int]$matches[1]
    $bodyEnd = [int]$matches[2]
    $clip = [int]$matches[3]
    $width = [int]$matches[4]
    $applied = $matches[6]
    if ($bodyEnd -le $bodyStart) { throw "正文顶点区间为空：$last" }
    if ($applied -ne 'true') { throw "scissor 没有生效：$last" }
    if ($clip -le 0 -or $clip -ge $width) { throw "clip 不合理：$last" }
    $state = @($Ctx.States)[-1]
    $client = @($state.view.client)
    if ([int]$client[0] -ne $width) {
        throw "STATE.view.client 宽度 $($client[0]) 与 SCISSOR 的 $width 不一致"
    }
    if ([int][double]$state.view.clip_right -ne $clip) {
        throw "STATE.view.clip_right 与 SCISSOR 的 clip=$clip 不一致"
    }
    $inks = @($Ctx.E2eLines | Where-Object { $_ -match 'region ink=([0-9.]+)' } |
        ForEach-Object { $matches[1] })
    return "scissor 生效：clip=$clip/$width，body=$bodyStart..$bodyEnd；区域 ink=$($inks -join ' / ')"
}

# 调试（DAP）：F9 在第 2 行打断点 → 命令面板 debug start（mock 适配器）→ 停在
# debug_demo.py:2 且变量 value=42 → debug continue → 适配器 terminated。
function Assert-DebugCase {
    param($Ctx)
    $states = @($Ctx.States)
    if ($states.Count -eq 0) { throw '没有收到 STATE 行（MYNOVA_DEBUG_STATE 没生效？）' }
    $breakpointAt = -1
    for ($i = 0; $i -lt $states.Count; $i++) {
        if (@($states[$i].debug.breakpoints) -contains 2) { $breakpointAt = $i; break }
    }
    if ($breakpointAt -lt 0) { throw 'F9 后 STATE.debug.breakpoints 里没有第 2 行' }
    $stoppedAt = -1
    for ($i = $breakpointAt; $i -lt $states.Count; $i++) {
        $debug = $states[$i].debug
        if (-not $debug.active) { continue }
        if ("$($debug.stopped_at)" -notmatch 'debug_demo\.py:2$') { continue }
        if ([int]$debug.highlight_line -ne 2) { continue }
        if (@($debug.threads) -notcontains 'MainThread (1)') { continue }
        if (@($debug.variables) -contains 'value = 42  (int)') {
            $stoppedAt = $i
            break
        }
    }
    if ($stoppedAt -lt 0) {
        $last = $states[-1].debug
        throw "调试没有停在第 2 行或变量不对（最后 status=$($last.status), stopped_at=$($last.stopped_at)）"
    }
    $endedAt = -1
    for ($i = $stoppedAt + 1; $i -lt $states.Count; $i++) {
        if (-not $states[$i].debug.active) { $endedAt = $i; break }
    }
    if ($endedAt -lt 0) { throw 'debug continue 后没有收到 terminated（debug.active 仍为 true）' }
    return "断点行 2（STATE #$breakpointAt）；暂停 debug_demo.py:2 且 value=42（STATE #$stoppedAt）；继续后结束（STATE #$endedAt）"
}

# ── 单条用例执行 ───────────────────────────────────────────────

function Invoke-MyNovaCaseOnce {
    param($Case)

    $name = $Case.Name

    $steps = $Case['Steps']
    if (-not $steps) {
        $steps = @(@{
            Keys   = $Case['Keys']
            Click  = $Case['Click']
            PostMs = $Case['PostMs']
            Png    = "$name.png"
        })
    }

    $pngs = @()
    foreach ($step in $steps) {
        $pngName = if ($step['Png']) { $step['Png'] } else { "$name.png" }
        $pngs += (Join-Path $OutDir $pngName)
    }
    $appLog = Join-Path $OutDir "$name.app.log"
    $appOut = Join-Path $OutDir "$name.app.stdout.log"
    $e2eLog = Join-Path $OutDir "$name.log"
    # 上一次尝试的 app 可能还占着日志文件：先杀本轮记录的旧 PID，再尽力删；删不掉就换文件名。
    foreach ($oldPid in @($script:casePids)) {
        if ($oldPid -and (Get-Process -Id $oldPid -ErrorAction SilentlyContinue)) {
            Stop-Process -Id $oldPid -Force -ErrorAction SilentlyContinue
        }
    }
    $script:casePids = @()
    foreach ($path in (@($appLog, $appOut, $e2eLog) + $pngs)) {
        if (Test-Path -LiteralPath $path) {
            try {
                Remove-Item -LiteralPath $path -Force -ErrorAction Stop
            } catch {
                if ($path -eq $appLog) { $appLog = Join-Path $OutDir ("$name." + (Get-Random) + ".app.log") }
                if ($path -eq $appOut) { $appOut = Join-Path $OutDir ("$name." + (Get-Random) + ".app.stdout.log") }
            }
        }
    }

    $result = [pscustomobject]@{
        Name   = $name
        Ok     = $false
        Path   = ($pngs -join ', ')
        Bytes  = 0
        Ratio  = ''
        Detail = ''
        Error  = ''
    }

    $proc = $null
    $e2eLines = @()
    $envBackup = @{}
    try {
        # 用例文件在 try 里解析：Prepare 失败（例如 git 不可用）也要记成该用例
        # FAIL，而不是中断整个脚本。
        $openFile = Resolve-CaseFile $Case
        if ($Case['Prepare']) { $openFile = & $Case['Prepare'] }
        if (-not (Test-Path -LiteralPath $openFile)) { throw "找不到用例文件: $openFile" }
        $openFile = (Resolve-Path -LiteralPath $openFile).Path

        # 可选：以"文件夹"启动（侧栏/项目搜索/方案面板用例），而不是打开单个文件。
        $startTarget = $openFile
        if ($Case['Folder']) {
            $folder = [string]$Case['Folder']
            if (-not [System.IO.Path]::IsPathRooted($folder)) {
                $folder = Join-Path $FixtureDir $folder
            }
            if (-not (Test-Path -LiteralPath $folder -PathType Container)) {
                throw "找不到用例文件夹: $folder"
            }
            $startTarget = (Resolve-Path -LiteralPath $folder).Path
        }
        # 可选：把 fixture 文件夹复制到临时目录再启动（会改文件的用例，如删除运行记录）。
        $script:caseCopyDir = $null
        if ($Case['FolderCopy']) {
            $source = Join-Path $FixtureDir ([string]$Case['FolderCopy'])
            $copy = Join-Path $env:TEMP ("mynova-e2e-copy-" + [System.IO.Path]::GetRandomFileName())
            Copy-Item -LiteralPath $source -Destination $copy -Recurse -Force
            $script:caseCopyDir = $copy
            $startTarget = $copy
        }
        $windowTitle = if ($Case['Title']) {
            [string]$Case['Title']
        } elseif ($Case['Folder'] -or $Case['FolderCopy']) {
            '未命名 - MyNova 编辑器'
        } else {
            ([System.IO.Path]::GetFileName($openFile)) + ' - MyNova 编辑器'
        }

        # 用例级环境变量（如 MYNOVA_DEBUG_RENDER=1），跑完恢复。
        if ($Case['Env']) {
            foreach ($key in @($Case['Env'].Keys)) {
                $envBackup[$key] = [Environment]::GetEnvironmentVariable($key)
                $value = $Case['Env'][$key]
                if ($value -is [scriptblock]) { $value = & $value }
                [Environment]::SetEnvironmentVariable($key, [string]$value)
            }
        }

        Write-Host "== 用例 $name =="
        Write-Host "   文件: $openFile"
        if ($Case['Expect']) { Write-Host "   期望: $($Case['Expect'])" }

        # 每条用例开始前清空崩溃备份目录：上一条用例被强杀时可能留下 .bak，
        # 新进程会弹「恢复最近备份」模态挡住按键（hunks/debug 曾因此偶发失败）。
        if ($e2eBackupDir -and (Test-Path -LiteralPath $e2eBackupDir)) {
            Get-ChildItem -LiteralPath $e2eBackupDir -Force -ErrorAction SilentlyContinue |
                Remove-Item -Recurse -Force -ErrorAction SilentlyContinue
        }

        # 重定向应用 stdout/stderr：留下启动日志，也作为 STATE 断言的来源。
        $proc = Start-Process -FilePath $AppExe -ArgumentList ('"' + $startTarget + '"') `
            -WorkingDirectory $Root -PassThru `
            -RedirectStandardOutput $appOut -RedirectStandardError $appLog
        $script:casePids += $proc.Id
        Write-Host "   启动 mynova-app pid=$($proc.Id)"
        # 就绪探针：等应用首帧渲染完成（stdout 的 MYNOVA_READY），
        # 避免在首帧前发键导致 Ctrl+Shift+P 丢进正文。
        $readyDeadline = (Get-Date).AddSeconds(12)
        $appReady = $false
        while ((Get-Date) -lt $readyDeadline) {
            if (Test-Path -LiteralPath $appOut) {
                $readyText = Get-Content -LiteralPath $appOut -Raw -ErrorAction SilentlyContinue
                if ($readyText -match 'MYNOVA_READY') { $appReady = $true; break }
            }
            Start-Sleep -Milliseconds 80
        }
        if (-not $appReady) { Write-Host '   [WARN] 12s 内没看到 MYNOVA_READY，继续按原 settle 流程' }
        $stepIndex = 0
        foreach ($step in $steps) {
            $stepIndex += 1
            $png = $pngs[$stepIndex - 1]
            $stdout = Join-Path $OutDir "$name.$stepIndex.stdout.tmp"
            $stderr = Join-Path $OutDir "$name.$stepIndex.stderr.tmp"
            foreach ($path in @($stdout, $stderr)) {
                if (Test-Path -LiteralPath $path) { Remove-Item -LiteralPath $path -Force }
            }

            $minRatio = if ($step['MinNonWhite']) { [double]$step['MinNonWhite'] }
                        elseif ($Case['MinNonWhite']) { [double]$Case['MinNonWhite'] }
                        else { [double]$MinNonWhite }

            $keys = [string]$step['Keys']

            $e2eArgs = @(
                '--pid', [string]$proc.Id,
                '--wait-ms', [string]$WaitMs,
                '--settle-ms', [string]$SettleMs,
                '--window-rect', $WindowRect,
                '--key-delay-ms', [string]$KeyDelayMs,
                '--app-stderr', $appLog,
                '--min-nonwhite-ratio', [string]$minRatio,
                '--out', $png
            )
            # 只有第一步用标题精确锁定；后续步骤正文可能被改（标题多出 "*"），
            # 这时只按 pid 找窗口，避免把"已修改"误判成"窗口不存在"。
            if ($stepIndex -eq 1) { $e2eArgs += @('--title', $windowTitle) }
            # 注意：hashtable 上没有某 key 时 `$step.Keys` 会掉到 Hashtable 的 .NET
            # 属性（这里会拿到 KeyCollection），必须用索引器 `$step['Keys']`。
            if ($keys) { $e2eArgs += @('--keys', $keys) }
            # Click 可以是固定 "x,y"，也可以是脚本块：用应用自己上报的 layout
            # （行高/行号槽标记范围）算坐标，避免把布局常量复制进脚本。
            $click = $step['Click']
            if ($click -is [scriptblock]) {
                $click = & $click ([pscustomobject]@{
                    States = @(Read-StateObjects -LogPath $appLog)
                })
            }
            if ($click) { $e2eArgs += @('--click', [string]$click) }
            if ($step['ClickModifiers']) {
                $e2eArgs += @('--click-modifiers', [string]$step['ClickModifiers'])
            }
            # Drag 也支持脚本块（用 layout 的 text_left/char_w 现算列坐标）。
            $drag = $step['Drag']
            if ($drag -is [scriptblock]) {
                $drag = & $drag ([pscustomobject]@{
                    States = @(Read-StateObjects -LogPath $appLog)
                })
            }
            if ($drag) { $e2eArgs += @('--drag', [string]$drag) }
            if ($step['RightClick']) { $e2eArgs += @('--right-click', [string]$step['RightClick']) }
            if ($step['DragModifiers']) {
                $e2eArgs += @('--drag-modifiers', [string]$step['DragModifiers'])
            }
            # Region 同样支持脚本块：用 layout 现算"要检查哪一块像素"。
            $region = $step['Region']
            if ($region -is [scriptblock]) {
                $region = & $region ([pscustomobject]@{
                    States = @(Read-StateObjects -LogPath $appLog)
                })
            }
            if ($region) { $e2eArgs += @('--region', [string]$region) }
            if ($null -ne $step['RegionMaxInk']) {
                $e2eArgs += @('--region-max-ink', [string]$step['RegionMaxInk'])
            }
            if ($null -ne $step['RegionMinInk']) {
                $e2eArgs += @('--region-min-ink', [string]$step['RegionMinInk'])
            }
            if ($step['PostMs'] -gt 0) { $e2eArgs += @('--post-keys-ms', [string]$step['PostMs']) }

            if ($env:MYNOVA_DEBUG_ARGS) { Write-Host ("   args> " + ($e2eArgs -join ' | ')) }

            # 用 Start-Process 重定向，避免 PowerShell 5.1 把原生 stderr 当成
            # terminating error（$ErrorActionPreference=Stop 时 2>&1 会提前抛异常）。
            $quoted = foreach ($arg in $e2eArgs) {
                if ($arg -match '\s') { '"' + $arg.Replace('"', '\"') + '"' } else { $arg }
            }
            $e2eProc = Start-Process -FilePath $E2eExe -ArgumentList ($quoted -join ' ') `
                -Wait -PassThru -RedirectStandardOutput $stdout -RedirectStandardError $stderr
            $code = $e2eProc.ExitCode
            $outLines = @(Get-Content -LiteralPath $stdout -ErrorAction SilentlyContinue)
            $errLines = @(Get-Content -LiteralPath $stderr -ErrorAction SilentlyContinue)
            foreach ($line in (@($outLines) + @($errLines))) { Write-Host "   e2e> $line" }
            $e2eLines += @($outLines) + @($errLines)
            Remove-Item -LiteralPath $stdout, $stderr -Force -ErrorAction SilentlyContinue

            if ($code -ne 0) {
                throw "第 $stepIndex 步 e2e 退出码 $code（窗口/按键/白帧检查失败）"
            }
            if (-not (Test-Path -LiteralPath $png)) {
                throw "第 $stepIndex 步截图未生成: $png"
            }
            $info = Get-Item -LiteralPath $png
            if ($info.Length -lt 10000) {
                throw "第 $stepIndex 步截图过小（疑似白帧/未绘制）: $($info.Length) bytes"
            }
            $ratioLine = @($errLines | Where-Object { $_ -match 'center_nonwhite=([0-9.]+)' }) |
                Select-Object -Last 1
            if ($ratioLine -and ($ratioLine -match 'center_nonwhite=([0-9.]+)')) {
                $result.Ratio = $Matches[1]
            }
            $result.Bytes = $info.Length
        }

        if (-not $Case['AllowModified']) {
            # 标题校验：按键若漏进正文，MyNova 会给标题加 "*"。
            # 本脚本所有用例的按键都应落在命令面板 / 查找栏 / 菜单 / 终端里，
            # 正文不应被改（multicursor 用例主动改正文，用 AllowModified 显式放行）。
            Start-Sleep -Milliseconds 200
            $winProc = Get-Process -Id $proc.Id -ErrorAction SilentlyContinue
            if ($winProc) {
                $winProc.Refresh()
                if ($winProc.MainWindowTitle -match '^\*') {
                    throw "编辑器标题出现 '*'（$($winProc.MainWindowTitle)）：按键进了正文，目标 UI（命令面板/查找栏/菜单）没有打开或按键串窗"
                }
            }
        }

        # 语义断言：读 STATE（应用还活着时读，确保最后几帧已落盘）。
        $states = @(Read-StateObjects -LogPath $appLog)
        $ctx = [pscustomobject]@{
            Name    = $name
            Pngs    = $pngs
            OutDir  = $OutDir
            AppLog  = $appLog
            E2eLines = $e2eLines
            States  = $states
            OpenFile = $openFile
        }
        if ($Case['Check']) {
            $result.Detail = (& $Case['Check'] $ctx)
        } else {
            $result.Detail = "center_nonwhite=$($result.Ratio)"
        }
        $result.Ok = $true
        Write-Host ("   [PASS] {0} bytes, {1}" -f $result.Bytes, $result.Detail)
    }
    catch {
        $result.Error = $_.Exception.Message
        $category = '其他'
        if ($result.Error -match "标题出现 '\*'") { $category = '按键进正文(标题*)' }
        elseif ($result.Error -match '模态没有打开') { $category = '模态未打开' }
        elseif ($result.Error -match '窗口|焦点|前台') { $category = '窗口/焦点' }
        elseif ($result.Error -match '白帧|内容为空') { $category = '白帧/渲染' }
        $current = [int]($script:failCategories[$category])
        $script:failCategories[$category] = $current + 1
        Write-Host "   [FAIL] $($result.Error)"
    }
    finally {
        if ($e2eLines.Count -gt 0) {
            $e2eLines | Set-Content -LiteralPath $e2eLog -Encoding UTF8
        }
        if ($proc) {
            Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue
            Wait-Process -Id $proc.Id -Timeout 3 -ErrorAction SilentlyContinue
            Start-Sleep -Milliseconds 200
        }
        if ($Case['Cleanup']) { & $Case['Cleanup'] }
        if ($script:caseCopyDir -and (Test-Path -LiteralPath $script:caseCopyDir)) {
            Remove-Item -LiteralPath $script:caseCopyDir -Recurse -Force -ErrorAction SilentlyContinue
        }
        $script:caseCopyDir = $null
        foreach ($key in @($envBackup.Keys)) {
            [Environment]::SetEnvironmentVariable($key, $envBackup[$key])
        }
    }
    return $result
}

# 有并发 GUI 活动（别的 Agent/用户在用桌面）时前台可能被抢走，重试一次。
function Invoke-MyNovaCase {
    param($Case)
    $last = $null
    for ($attempt = 1; $attempt -le 2; $attempt++) {
        if ($attempt -gt 1) {
            $script:retryCount += 1
            Write-Host "   重试 $($Case.Name)（第 $attempt 次）"
            Start-Sleep -Milliseconds 800
        }
        $last = Invoke-MyNovaCaseOnce -Case $Case
        if ($last.Ok) { return $last }
    }
    return $last
}



$cases = @(
    @{
        Name   = 'startup'
        Fast        = $true
        Keys   = 'ESC'
        Click  = ''
        PostMs = 0
        Expect = 'README 正文 + 标签栏 + 菜单栏（右侧 Content 面板可见）'
    },
    @{
        Name   = 'tshighlight'
        Fast        = $true
        Fixture = 'debug_demo.py'
        Keys   = 'ESC'
        PostMs = 500
        Png    = 'tshighlight.png'
        Expect = 'Tree-sitter Python：def/函数名/字符串/数字/注释语义着色'
    },
    @{
        Name   = 'jsonsyntax'
        Fast        = $true
        Fixture = 'syntax.json'
        Keys   = 'ESC'
        PostMs = 500
        Png    = 'jsonsyntax.png'
        Expect = 'Tree-sitter JSON：key 字符串/数字/布尔着色'
    },
    @{
        Name   = 'minimap'
        Fast        = $true
        Keys   = 'ESC'
        Click  = '1500,600'
        PostMs = 600
        Png    = 'minimap.png'
        Check  = {
            param($ctx)
            $line = [int](@(@($ctx.States)[-1].cursors)[0])
            if ($line -lt 50) { throw "点击 minimap 后光标仍在第 $line 行" }
        }
        Expect = 'Minimap：右侧缩略条 + 点击跳到大文件后段'
    },
    @{
        Name   = 'themejson'
        Fast        = $true
        Fixture = 'debug_demo.py'
        Env    = @{ MYNOVA_THEME = (Join-Path $FixtureDir 'theme.json') }
        Keys   = 'ESC'
        PostMs = 600
        Png    = 'themejson.png'
        Check  = {
            param($ctx)
            $state = @($ctx.States)[-1]
            if (-not $state.custom_theme) { throw 'theme.json 没有被加载' }
            $bg = ($state.theme_bg -join ',')
            if ($bg -ne '16,20,24') { throw "背景色不是 #101418（$bg）" }
        }
        Expect = '主题 JSON：MYNOVA_THEME 覆盖背景/关键字/注释颜色'
    },
    @{
        Name   = 'inlay'
        Fast        = $true
        Fixture = 'inlay.py'
        Keys   = 'ESC'
        PostMs = 600
        Png    = 'inlay.png'
        Check  = {
            param($ctx)
            $count = [int](@($ctx.States)[-1].inlay_hints)
            if ($count -lt 4) { throw "Inlay Hints 数量不足（$count）" }
        }
        Expect = 'Inlay Hints：字面量赋值行末显示 : int/: str/: list/: bool'
    },
    @{
        Name   = 'agentpanel'
        Fast        = $true
        Fixture = 'debug_demo.py'
        Prepare = {
            $root = (Get-Location).Path
            $dir = Join-Path $root '.mynova\agent\proposals'
            New-Item -ItemType Directory -Force -Path $dir | Out-Null
            $proposal = @{
                id = 'e2e-proposal'
                path = '.mynova/agent/e2e-out.txt'
                content = "AGENT OK`n"
                reason = 'e2e proposal'
                created_at = 0
            } | ConvertTo-Json
            [System.IO.File]::WriteAllText((Join-Path $dir 'e2e-proposal.json'), $proposal)
            $agents = @{ agents = @(
                @{ name = 'coder'; role = 'coder'; status = 'busy'; task = '写核心代码' },
                @{ name = 'tester'; role = 'tester'; status = 'waiting'; task = '等待执行测试' }
            ) } | ConvertTo-Json -Depth 4
            [System.IO.File]::WriteAllText((Join-Path $root '.mynova\agent\agents.json'), $agents)
            $script:agentOut = Join-Path $root '.mynova\agent\e2e-out.txt'
            return (Join-Path $root 'tools\e2e\fixtures\debug_demo.py')
        }
        Cleanup = {
            $root = (Get-Location).Path
            Remove-Item -LiteralPath (Join-Path $root '.mynova\agent\e2e-out.txt') -Force -ErrorAction SilentlyContinue
            Remove-Item -LiteralPath (Join-Path $root '.mynova\agent\proposals\e2e-proposal.json') -Force -ErrorAction SilentlyContinue
        }
        Steps = @(
            @{ Keys = 'ESC,CTRL+SHIFT+P,agent,SPACE,proposals,ENTER'; PostMs = 900; Png = 'agentpanel.png' },
            @{ Keys = 'ENTER'; PostMs = 900; Png = 'agentapply.png' }
        )
        Check = {
            param($ctx)
            $out = Join-Path (Get-Location).Path '.mynova\agent\e2e-out.txt'
            if (-not (Test-Path -LiteralPath $out)) { throw '批准后文件没有落盘' }
            $content = Get-Content -LiteralPath $out -Raw
            if ($content -notmatch 'AGENT OK') { throw "落盘内容不对：$content" }
        }
        Expect = 'AI 提案面板：列出提案，Enter 批准并写入 .mynova/agent/e2e-out.txt'
    },
    @{
        Name   = 'agentdiff'
        Fast        = $true
        Fixture = 'debug_demo.py'
        Prepare = {
            $root = (Get-Location).Path
            $dir = Join-Path $root '.mynova\agent\proposals'
            New-Item -ItemType Directory -Force -Path $dir | Out-Null
            $base = Join-Path $root '.mynova\agent\e2e-diff.txt'
            [System.IO.File]::WriteAllText($base, "a`nb`nc`nd`n")
            $proposal = @{
                id = 'e2e-diff'
                path = '.mynova/agent/e2e-diff.txt'
                content = "a`nB`nc`nD`n"
                reason = 'diff e2e'
                created_at = 0
            } | ConvertTo-Json
            [System.IO.File]::WriteAllText((Join-Path $dir 'e2e-diff.json'), $proposal)
            return (Join-Path $root 'tools\e2e\fixtures\debug_demo.py')
        }
        Cleanup = {
            $root = (Get-Location).Path
            Remove-Item -LiteralPath (Join-Path $root '.mynova\agent\e2e-diff.txt') -Force -ErrorAction SilentlyContinue
            Remove-Item -LiteralPath (Join-Path $root '.mynova\agent\proposals\e2e-diff.json') -Force -ErrorAction SilentlyContinue
        }
        Steps = @(
            @{ Keys = 'ESC,CTRL+SHIFT+P,agent,SPACE,proposals,ENTER'; PostMs = 900 },
            @{ Keys = 'D'; PostMs = 900; Png = 'agentdiff.png' },
            @{ Keys = 'V'; PostMs = 900; Png = 'agentdiff-side.png' },
            @{ Keys = 'A,ENTER'; PostMs = 900; Png = 'agentdiff-applied.png' }
        )
        Check = {
            param($ctx)
            $out = Join-Path (Get-Location).Path '.mynova\agent\e2e-diff.txt'
            $content = Get-Content -LiteralPath $out -Raw
            if ($content -ne "a`nb`nc`nD`n") { throw "hunk 拒绝后内容不对：$content" }
            $root = (Get-Location).Path
            $backup = Get-ChildItem (Join-Path $root '.mynova\diff') -Recurse -File -ErrorAction SilentlyContinue
            if (-not $backup) { throw "Diff 应用没有生成备份" }
            $audit = Join-Path $root '.mynova\audit.log'
            if (-not (Test-Path $audit) -or (Get-Content -LiteralPath $audit -Raw) -notmatch 'agent_diff_apply') { throw "Diff 应用没有写 audit" }
        }
        Expect = 'AI Diff：D 打开红删绿增面板，A 拒绝 hunk 1，Enter 只应用 hunk 2'
    },
    @{
        Name   = 'aigen'
        AllowModified = $true
        Fast   = $true
        Fixture = 'debug_demo.py'
        Env    = @{
            MYNOVA_LLM_URL   = 'http://127.0.0.1:18765/v1/chat/completions'
            MYNOVA_LLM_KEY   = 'test-key'
            MYNOVA_LLM_MODEL = 'mock'
        }
        Prepare = {
            $ErrorActionPreference = 'Continue'
            $p = Start-Process -FilePath python -ArgumentList @('tools\mock_llm.py','18765') -WorkingDirectory $Root -PassThru -WindowStyle Hidden
            $script:llmMockPid = $p.Id
            for ($i = 0; $i -lt 40; $i++) {
                if (Get-NetTCPConnection -State Listen -LocalPort 18765 -ErrorAction SilentlyContinue) { break }
                Start-Sleep -Milliseconds 250
            }
            return (Join-Path $Root 'tools\e2e\fixtures\debug_demo.py')
        }
        Cleanup = {
            $ErrorActionPreference = 'Continue'
            if ($script:llmMockPid) { Stop-Process -Id $script:llmMockPid -Force -ErrorAction SilentlyContinue }
        }
        Steps  = @(
            @{ Keys = 'ESC,CTRL+SHIFT+P,ai,SPACE,generate,ENTER'; PostMs = 900 },
            @{ Keys = 'todo,SPACE,app,ENTER'; PostMs = 1800; Png = 'aigen.png' }
        )
        Check  = {
            param($ctx)
            $last = $ctx.States[-1]
            if (-not ($last.tabs -contains 'generated.html')) { throw "没有生成标签页：$($last.tabs -join ',')" }
            $text = (@($last.lines) -join "`n")
            if ($text -notmatch 'Mock App') { throw "生成内容未进入编辑器" }
        }
        Expect = 'AI：生成应用 → mock LLM 返回 HTML（带代码围栏）→ 新标签 generated.html'
    },
    @{
        Name   = 'aigenoffline'
        AllowModified = $true
        Fast   = $true
        Fixture = 'debug_demo.py'
        Steps  = @(
            @{ Keys = 'ESC,CTRL+SHIFT+P,ai,SPACE,offline,ENTER'; PostMs = 900 },
            @{ Keys = 'ledger,SPACE,app,ENTER'; PostMs = 1500; Png = 'aigen-offline.png' }
        )
        Check  = {
            param($ctx)
            $last = $ctx.States[-1]
            if (-not ($last.tabs -contains 'generated.html')) { throw "没有生成标签页：$($last.tabs -join ',')" }
            $text = (@($last.lines) -join "`n")
            if ($text -notmatch '总账管理') { throw "离线模板内容未进入编辑器" }
        }
        Expect = 'AI：离线生成应用 → 无需 LLM，模板生成总账管理 → generated.html'
    },
    @{
        Name   = 'aigenmulti'
        AllowModified = $true
        Fast   = $true
        Fixture = 'debug_demo.py'
        Steps  = @(
            @{ Keys = 'ESC,CTRL+SHIFT+P,ai,SPACE,offline,ENTER'; PostMs = 900 },
            @{ Keys = 'ledger,ENTER'; PostMs = 1500 },
            @{ Keys = 'CTRL+SHIFT+P,multi,SPACE,file,ENTER'; PostMs = 1500; Png = 'aigen-multi.png' }
        )
        Check  = {
            param($ctx)
            $root = (Get-Location).Path
            $dir = Get-ChildItem $root -Directory -Filter 'generated_app*' | Sort-Object Name | Select-Object -Last 1
            if (-not $dir) { throw '没有生成 generated_app 目录' }
            $index = Join-Path $dir.FullName 'index.html'
            $css = Join-Path $dir.FullName 'style.css'
            $js = Join-Path $dir.FullName 'app.js'
            foreach ($f in @($index, $css, $js)) { if (-not (Test-Path $f)) { throw "缺少 $f" } }
            $html = Get-Content -LiteralPath $index -Raw
            if ($html -notmatch 'href="style.css"' -or $html -notmatch 'src="app.js"') { throw 'index 未引用拆分后的 css/js' }
            if ((Get-Item $css).Length -le 0 -or (Get-Item $js).Length -le 0) { throw 'css/js 为空' }
        }
        Cleanup = {
            $root = (Get-Location).Path
            Get-ChildItem $root -Directory -Filter 'generated_app*' -ErrorAction SilentlyContinue | Remove-Item -Recurse -Force -ErrorAction SilentlyContinue
        }
        Expect = 'AI 离线生成总账 → AI：保存为多文件项目 → generated_app/index.html + style.css + app.js'
    },
    @{
        Name   = 'aigeninline'
        AllowModified = $true
        Fast   = $true
        Fixture = 'debug_demo.py'
        Steps  = @(
            @{ Keys = 'ESC,CTRL+SHIFT+P,ai,SPACE,offline,ENTER'; PostMs = 900 },
            @{ Keys = 'ledger,ENTER'; PostMs = 1500 },
            @{ Keys = 'CTRL+SHIFT+P,preview,SPACE,inline,ENTER'; PostMs = 12000; Png = 'aigen-inline.png' }
        )
        Check  = {
            param($ctx)
            $last = $ctx.States[-1]
            $title = "$($last.panel.title)"
            if ($title -notmatch '图片预览') { throw "内置预览面板未打开：$title" }
        }
        Expect = 'AI：离线生成总账 → AI：内置预览（Edge headless 截图）→ 底部图片预览面板'
    },
    @{
        Name   = 'pythonenv'
        Fast        = $true
        Fixture = 'debug_demo.py'
        Env    = @{ MYNOVA_PYTHON = 'python' }
        Keys   = 'ESC'
        PostMs = 500
        Png    = 'pythonenv.png'
        Check  = {
            param($ctx)
            $state = @($ctx.States)[-1]
            $labels = @($state.python_envs) -join ','
            if ($labels -notmatch 'MYNOVA_PYTHON') { throw "没有选中 MYNOVA_PYTHON 环境（$labels）" }
            if ($state.status -notmatch 'Python') { throw "状态栏没有 Python 环境（$($state.status)）" }
        }
        Expect = 'Python 环境探测：MYNOVA_PYTHON 出现在下拉与状态栏'
    },
    @{
        Name   = 'workspaceedit'
        Fast        = $true
        Fixture = 'debug_demo.py'
        Env    = @{ MYNOVA_LSP = ("python " + (Join-Path $Root 'tools\mock_lsp.py')) }
        AllowModified = $true
        Prepare = {
            $root = (Get-Location).Path
            [System.IO.File]::WriteAllText((Join-Path $root 'tools\e2e\fixtures\rename_second.py'), "print(compute())`n")
            return (Join-Path $root 'tools\e2e\fixtures\debug_demo.py')
        }
        Cleanup = {
            $root = (Get-Location).Path
            Remove-Item -LiteralPath (Join-Path $root 'tools\e2e\fixtures\rename_second.py') -Force -ErrorAction SilentlyContinue
            git -C $root checkout -- tools/e2e/fixtures/debug_demo.py 2>$null
        }
        Steps = @(
            @{ Keys = 'ESC,CTRL+G,1,ENTER,RIGHT,RIGHT,RIGHT,RIGHT,CTRL+SHIFT+P,rename,SPACE,symbol,ENTER'; PostMs = 500 },
            @{ Keys = 'calc,ENTER'; PostMs = 1500; Png = 'workspaceedit.png' }
        )
        Check = {
            param($ctx)
            $state = @($ctx.States)[-1]
            $first = (@($state.lines) -join "`n")
            if ($first -notmatch 'def calc\(\)') { throw "第一处没有重命名：$first" }
            $root = (Get-Location).Path
            $second = Get-Content -LiteralPath (Join-Path $root 'tools\e2e\fixtures\rename_second.py') -Raw
            if ($second -notmatch 'calc\(\)') { throw "第二处没有重命名：$second" }
        }
        Expect = 'LSP WorkspaceEdit：一次重命名同时改 debug_demo.py 与 rename_second.py'
    },
    @{
        Name   = 'autoimport'
        Fast        = $true
        Fixture = 'debug_demo.py'
        Env    = @{ MYNOVA_LSP = ("python " + (Join-Path $Root 'tools\mock_lsp.py')) }
        AllowModified = $true
        Steps = @(
            @{ Keys = 'ESC,CTRL+SHIFT+P,auto,SPACE,import,ENTER'; PostMs = 500 },
            @{ Keys = 'ENTER'; PostMs = 900; Png = 'autoimport.png' }
        )
        Check = {
            param($ctx)
            $lines = @(@($ctx.States)[-1].lines)
            if ($lines.Count -eq 0 -or $lines[0] -notmatch 'import os') {
                throw "没有自动导入：$($lines -join ' / ')"
            }
        }
        Expect = '自动导入：codeAction only=source.organizeImports，插入 import os'
    },
    @{
        Name   = 'extractfunc'
        Fast        = $true
        Fixture = 'debug_demo.py'
        AllowModified = $true
        Steps = @(
            @{ Keys = 'ESC,CTRL+G,2,ENTER'; PostMs = 300 },
            @{ Keys = 'CTRL+SHIFT+P,extract,SPACE,function,ENTER'; PostMs = 400 },
            @{ Keys = 'taken,ENTER'; PostMs = 900; Png = 'extractfunc.png' }
        )
        Check = {
            param($ctx)
            $state = @($ctx.States)[-1]
            $text = (@($state.lines) -join "`n")
            if ($text -notmatch 'def taken\(\):') { throw "没有生成函数：$text" }
            if ($text -notmatch 'taken\(\)') { throw "没有替换为调用：$text" }
        }
        Expect = '提取函数：当前行 → 命令面板 extract function → def + 调用'
    },
    @{
        Name   = 'tomlsyntax'
        Fast        = $true
        Fixture = 'syntax.toml'
        Keys   = 'ESC'
        PostMs = 500
        Png    = 'tomlsyntax.png'
        Expect = 'Tree-sitter TOML：key/字符串/数字/布尔/注释着色'
    },
    @{
        Name   = 'mdsyntax'
        Fast        = $true
        Fixture = 'syntax.md'
        Keys   = 'ESC'
        PostMs = 500
        Png    = 'mdsyntax.png'
        Expect = 'Tree-sitter Markdown：标题/代码块/引用着色'
    },
    @{
        Name   = 'menu'
        Fast        = $true
        Keys   = 'ESC,CTRL+SHIFT+P,toggle,ENTER,ALT+E'
        Click  = ''
        PostMs = 600
        Expect = '右上角「编辑」下拉（撤销/重做/…）；状态栏「已隐藏右侧面板」'
    },
    @{
        Name   = 'settings'
        Fast        = $true
        Keys   = 'ESC,CTRL+SHIFT+P,settings,ENTER'
        Click  = ''
        PostMs = 600
        Expect = '居中「设置」模态：主题、保存时格式化、切换主题/格式化保存/关闭'
    },
    @{
        # CAPS LOCK 会影响 e2e 打出的字母大小写（winit 收到 Character("M")），
        # 所以先用 ALT+C 关掉「区分大小写」，查询串大小写都不影响命中。
        # 文件 15121 字符 > 2000，查找被防抖 120ms；应用在 about_to_wait 里
        # 用 WaitUntil 唤醒并 request_redraw，**不需要再点正文**（本轮验证）。
        Name   = 'find'
        Fast        = $true
        Keys   = 'ESC,CTRL+F,ALT+C,mynova'
        Click  = ''
        PostMs = 900
        Check  = { param($ctx) Assert-FindCase $ctx }
        Expect = '顶部查找栏「查找: MYNOVA  1/N」 + 正文黄色命中高亮（无点击，靠防抖自动重绘）'
    },
    @{
        # F6 打开 PTY 终端，输入 echo e2e + Enter；e2e 发完按键后额外等 2s 让 shell 回显。
        Name   = 'terminal'
        Keys   = 'ESC,F6,echo,SPACE,e2e,ENTER'
        Click  = ''
        PostMs = 2000
        Expect = '底部终端面板（PTY cmd.exe）+ 命令回显 / 输出 E2E'
    },
    @{
        Name        = 'terminaltabs'
        Fixture     = 'debug_demo.py'
        MinNonWhite = 0.2
        Steps       = @(
            @{ Keys = 'ESC,F6,echo,SPACE,t1,ENTER'; PostMs = 1800 },
            @{ Keys = 'CTRL+SHIFT+T,echo,SPACE,t2,ENTER'; PostMs = 1800 },
            @{ Keys = 'CTRL+SHIFT+1'; PostMs = 1200; Png = 'terminaltabs.png' }
        )
        Check = {
            param($ctx)
            $term = @($ctx.States)[-1].terminal
            if ([int]$term.total -ne 2) { throw "终端数量不是 2（$($term.total)）" }
            $text = ($term.rows -join ' ')
            if ($text -notmatch 't1') { throw "切回第一个终端后没有看到 t1 输出（$text）" }
        }
        Expect = '多终端：Ctrl+Shift+T 新建，Ctrl+Shift+1 切回；两个 PTY 输出互不覆盖'
    },
    @{
        Name        = 'terminalsplit'
        Fixture     = 'debug_demo.py'
        MinNonWhite = 0.2
        Steps       = @(
            @{ Keys = 'ESC,F6,echo,SPACE,left1,ENTER'; PostMs = 1500 },
            @{ Keys = 'CTRL+SHIFT+D'; PostMs = 1500 },
            @{ Keys = 'echo,SPACE,left2,ENTER'; PostMs = 1200 },
            @{ Keys = 'CTRL+SHIFT+J,echo,SPACE,right1,ENTER'; PostMs = 1500; Png = 'terminalsplit.png' }
        )
        Check = {
            param($ctx)
            $state = @($ctx.States)[-1]
            if (-not $state.terminal_split) { throw '终端没有进入分屏' }
            $focused = (@($state.terminal.rows) -join ' ')
            $other = (@($state.terminal_secondary_rows) -join ' ')
            if ($focused -notmatch 'right1') { throw "当前焦点窗没有 right1（$focused）" }
            if ($other -notmatch 'left2') { throw "另一窗没有 left2（$other）" }
        }
        Expect = '终端左右分屏：左窗 left1/left2，Ctrl+Shift+J 切焦点后右窗 right1'
    },
    @{
        # 命令面板别名 「toggle right panel」 -> 「切换右侧面板」。
        # 注意 e2e 的词形 token 会被当成具名键（right = 方向键 Right），
        # 所以 right 必须拆成 r,i,g,h,t 逐字符输入。
        Name   = 'panel'
        Keys   = 'ESC,CTRL+SHIFT+P,toggle,SPACE,r,i,g,h,t,SPACE,p,a,n,e,l,ENTER'
        Click  = ''
        PostMs = 900
        Expect = '右侧面板收起为图标栏；状态栏「已隐藏右侧面板」'
    },
    @{
        # 折叠：ALT+V 打开「视图」菜单（第 8 项是「折叠/展开当前块」），
        # 初始选中第 1 项，7×DOWN → ENTER。fold.py 第 1 个 def 占 1–4 行，
        # 折叠后可见行号应为 1,5,6,7,8。
        Name      = 'folding'
        Fast        = $true
        Fixture   = 'fold.py'
        MinNonWhite = 0.2
        Steps     = @(@{
            Keys   = 'ESC,ALT+V,DOWN,DOWN,DOWN,DOWN,DOWN,DOWN,DOWN,ENTER'
            PostMs = 800
            Png    = 'folding.png'
        })
        Check  = { param($ctx) Assert-FoldingState $ctx }
        Expect = '第 1 行 def 折叠为一行，行号 1→5；状态栏「已折叠」'
    },
    @{
        # Git：临时仓库（git init 在 %TEMP%），先把「未提交改动」提交掉。
        # 面板别名 git commit → 「Git 提交」模态，输入 e2e commit 后 Enter。
        Name      = 'git'
        Prepare   = { New-GitFixture }
        Cleanup   = { if ($script:gitRepo -and (Test-Path -LiteralPath $script:gitRepo)) { Remove-Item -LiteralPath $script:gitRepo -Recurse -Force -ErrorAction SilentlyContinue } }
        MinNonWhite = 0.2
        Steps     = @(
            # 打开提交模态与输入信息分两步：模态没打开就打字会落进正文（曾把标题打成 "*"）。
            @{ Keys = 'ESC,CTRL+SHIFT+P,git,SPACE,commit,ENTER'; PostMs = 700; Png = 'git-modal.png' },
            @{ Keys = 'e2e,SPACE,commit,ENTER'; PostMs = 1200; Png = 'git.png' }
        )
        Check  = { param($ctx) Assert-GitCase $ctx }
        Expect = '模态提交成功：临时仓库第 2 个提交 = e2e commit；状态栏 ⎇ 分支（无 ±N）'
    },
    @{
        # 多光标：命令面板 add cursor → 添加光标向下 → 输入 X（两行同改），
        # 再一步 CTRL+Z 撤销回原文。两张截图 + STATE 顺序断言双证据。
        Name      = 'multicursor'
        Fixture   = 'multi.py'
        AllowModified = $true
        MinNonWhite = 0.2
        Steps     = @(
            @{ Keys = 'ESC,CTRL+SHIFT+P,add,SPACE,cursor,ENTER,X'; PostMs = 700; Png = 'multicursor-typed.png' },
            @{ Keys = 'CTRL+Z'; PostMs = 700; Png = 'multicursor.png' }
        )
        Check  = { param($ctx) Assert-MulticursorCase $ctx }
        Expect = '两行同时插入 X（两个光标），一次 CTRL+Z 两行同时复原'
    },
    @{
        # 设置模态键盘：以前按键会漏进正文。现在打开后按 a（应被吞掉）、
        # ↓+Enter 切「格式化保存」、再 ↓+Enter 选「关闭」。
        Name        = 'settingskeys'
        MinNonWhite = 0.2
        Steps       = @(
            @{ Keys = 'ESC,CTRL+SHIFT+P,settings,ENTER'; PostMs = 600; Png = 'settingskeys-open.png' },
            @{ Keys = 'a'; PostMs = 400; Png = 'settingskeys-swallow.png' },
            @{ Keys = 'DOWN,ENTER'; PostMs = 400; Png = 'settingskeys-format.png' },
            @{ Keys = 'DOWN,ENTER'; PostMs = 400; Png = 'settingskeys-closed.png' }
        )
        Check  = { param($ctx) Assert-SettingsKeysCase $ctx }
        Expect = '模态期间字母不改正文；↓+Enter 切格式化保存并刷新状态栏；再 ↓+Enter 关闭'
    },
    @{
        # Alt+点击：在正文第 3 行行中心按下 ALT 再点，新增第二个光标；
        # 随后输入 Y，两行同时插入。点击坐标由 STATE.layout 现算，不写死布局。
        Name          = 'altclick'
        Fixture       = 'multi.py'
        AllowModified = $true
        MinNonWhite   = 0.2
        Steps         = @(
            @{ Keys = 'ESC'; PostMs = 400; Png = 'altclick-before.png' },
            @{
                Click = {
                    param($ctx)
                    $layout = @($ctx.States)[-1].layout
                    $y = [double]$layout.top + [double]$layout.pad_top + 2.5 * [double]$layout.line_h
                    "400,$([int][math]::Round($y))"
                }
                ClickModifiers = 'ALT'
                PostMs         = 500
                Png            = 'altclick.png'
            },
            @{ Keys = 'Y'; PostMs = 500; Png = 'altclick-typed.png' }
        )
        Check  = { param($ctx) Assert-AltClickCase $ctx }
        Expect = 'Alt+点击正文新增光标（cursors=2），输入 Y 后点击行与主光标行同时出现 Y'
    },
    @{
        # 行号槽折叠标记：点第 6 行（def second）的 "-" 折叠成 1..6，再点变回 1..8。
        Name        = 'foldclick'
        Fixture     = 'fold.py'
        MinNonWhite = 0.2
        Steps       = @(
            @{ Keys = 'ESC'; PostMs = 400; Png = 'foldclick-before.png' },
            @{
                Click = {
                    param($ctx)
                    $layout = @($ctx.States)[-1].layout
                    $x = [int][math]::Round(([double]$layout.fold[0] + [double]$layout.fold[1]) / 2)
                    $y = [double]$layout.top + [double]$layout.pad_top + 5.5 * [double]$layout.line_h
                    "$x,$([int][math]::Round($y))"
                }
                # 折叠后第 7/8 行所在的那块应该是空白：像素级验证，而不只看行号。
                Region = {
                    param($ctx)
                    $l = @($ctx.States)[-1].layout
                    $y = [double]$l.top + [double]$l.pad_top + 6 * [double]$l.line_h
                    "120,$([int][math]::Round($y)),560,$([int][math]::Round(2 * [double]$l.line_h))"
                }
                RegionMaxInk = 0.005
                PostMs = 600
                Png    = 'foldclick.png'
            },
            @{
                Click = {
                    param($ctx)
                    $layout = @($ctx.States)[-1].layout
                    $x = [int][math]::Round(([double]$layout.fold[0] + [double]$layout.fold[1]) / 2)
                    $y = [double]$layout.top + [double]$layout.pad_top + 5.5 * [double]$layout.line_h
                    "$x,$([int][math]::Round($y))"
                }
                # 展开后同一块重新出现 "c = 3" / "return c"：墨迹比例必须 > 1%。
                Region = {
                    param($ctx)
                    $l = @($ctx.States)[-1].layout
                    $y = [double]$l.top + [double]$l.pad_top + 6 * [double]$l.line_h
                    "120,$([int][math]::Round($y)),560,$([int][math]::Round(2 * [double]$l.line_h))"
                }
                RegionMinInk = 0.01
                PostMs = 600
                Png    = 'foldclick-open.png'
            }
        )
        Check  = { param($ctx) Assert-FoldClickCase $ctx }
        Expect = '点第 6 行折叠标记 → 行号 1..6（folded_starts=6）；再点 → 行号 1..8'
    },
    @{
        # git diff 接 UI：临时仓库有已提交 base + 未提交改动 → 面板显示 patch。
        Name        = 'gitdiff'
        Fast        = $true
        Prepare     = { New-GitDiffFixture }
        Cleanup     = { if ($script:gitDiffRepo -and (Test-Path -LiteralPath $script:gitDiffRepo)) { Remove-Item -LiteralPath $script:gitDiffRepo -Recurse -Force -ErrorAction SilentlyContinue } }
        MinNonWhite = 0.2
        Steps       = @(@{
            Keys   = 'ESC,CTRL+SHIFT+P,compare,SPACE,with,SPACE,disk,ENTER'
            PostMs = 900
            Png    = 'gitdiff.png'
        })
        Check  = { param($ctx) Assert-GitDiffCase $ctx }
        Expect = '底部面板显示 git diff（diff --git / +print(changed)），状态栏「git diff：+1 -1」'
    },
    @{
        # Alt+拖拽：第 1 行第 1 列 → 第 3 行第 2 列的 3 行矩形选区，输入 Z 三行同改。
        Name          = 'altdrag'
        Fixture       = 'multi.py'
        AllowModified = $true
        MinNonWhite   = 0.2
        Steps         = @(
            @{ Keys = 'ESC'; PostMs = 400; Png = 'altdrag-before.png' },
            @{
                Drag = {
                    param($ctx)
                    $l = @($ctx.States)[-1].layout
                    $textLeft = [double]$l.text_left
                    $charW = [double]$l.char_w
                    $line0 = [double]$l.top + [double]$l.pad_top + 0.5 * [double]$l.line_h
                    $line2 = [double]$l.top + [double]$l.pad_top + 2.5 * [double]$l.line_h
                    $x1 = [int][math]::Round($textLeft + 1.2 * $charW)
                    $x2 = [int][math]::Round($textLeft + 2.2 * $charW)
                    "$x1,$([int][math]::Round($line0)),$x2,$([int][math]::Round($line2))"
                }
                DragModifiers = 'ALT'
                PostMs        = 500
                Png           = 'altdrag.png'
            },
            @{ Keys = 'Z'; PostMs = 500; Png = 'altdrag-typed.png' }
        )
        Check  = { param($ctx) Assert-AltDragCase $ctx }
        Expect = 'Alt+拖拽 3 行矩形选区（extra_selections=2），输入 Z 后 aZa/bZb/cZc'
    },
    @{
        # P0-02：正文与覆盖层拆成两次 draw call，只对正文段 set_scissor_rect。
        # 证据 = SCISSOR 调试行 + 4 个像素区域：正文有字、面板空白、面板文字在、状态栏在。
        Name        = 'scissor'
        Env         = @{ MYNOVA_DEBUG_RENDER = '1' }
        MinNonWhite = 0.2
        Steps       = @(
            @{ Keys = 'ESC'; PostMs = 400; Png = 'scissor.png' },
            @{
                Region = {
                    param($ctx)
                    # 正文列（裁剪线左侧）必须有字；固定取 120..520，避开右侧空白。
                    "120,290,400,40"
                }
                RegionMinInk = 0.02
                PostMs = 300
                Png = 'scissor-body.png'
            },
            @{
                Region = {
                    param($ctx)
                    $v = @($ctx.States)[-1].view
                    $clip = [int][double]$v.clip_right
                    "$($clip + 20),290,40,40"
                }
                RegionMaxInk = 0.005
                PostMs = 300
                Png = 'scissor-panel-empty.png'
            },
            @{
                Region = {
                    param($ctx)
                    $v = @($ctx.States)[-1].view
                    $clip = [int][double]$v.clip_right
                    "$($clip + 10),50,220,170"
                }
                RegionMinInk = 0.02
                PostMs = 300
                Png = 'scissor-panel-text.png'
            },
            @{
                Region = {
                    param($ctx)
                    $v = @($ctx.States)[-1].view
                    $h = [int][double](@($v.client)[1])
                    "20,$($h - 33),800,25"
                }
                RegionMinInk = 0.05
                PostMs = 300
                Png = 'scissor-status.png'
            }
        )
        Check  = { param($ctx) Assert-ScissorCase $ctx }
        Expect = 'SCISSOR 行证明正文段设了 scissor；正文列有字、面板空白、面板/状态栏不被裁'
    },
    @{
        # 调试垂直切片：F9 断点 → debug start（mock DAP）→ 暂停并显示变量 → continue 结束。
        Name        = 'debug'
        Fast        = $true
        Fixture     = 'debug_demo.py'
        Env         = @{ MYNOVA_DAP = ("python " + (Join-Path $Root 'tools\mock_dap.py')) }
        MinNonWhite = 0.2
        Steps       = @(
            @{ Keys = 'ESC,DOWN,F9'; PostMs = 500; Png = 'debug-breakpoint.png' },
            @{ Keys = 'CTRL+SHIFT+P,debug,SPACE,start,ENTER'; PostMs = 2000; Png = 'debug.png' },
            @{ Keys = 'CTRL+SHIFT+P,debug,SPACE,continue,ENTER'; PostMs = 1200; Png = 'debug-continued.png' }
        )
        Check  = { param($ctx) Assert-DebugCase $ctx }
        Expect = 'F9 断点行 2；debug start 后暂停 debug_demo.py:2 且 value=42；debug continue 后 terminated'
    },
    @{
        Name        = 'debugtimeline'
        Fast        = $true
        Fixture     = 'debug_demo.py'
        Env         = @{ MYNOVA_DAP = ("python " + (Join-Path $Root 'tools\mock_dap.py')) }
        MinNonWhite = 0.2
        Steps       = @(
            @{ Keys = 'ESC,DOWN,F9'; PostMs = 500 },
            @{ Keys = 'CTRL+SHIFT+P,debug,SPACE,start,ENTER'; PostMs = 2000 },
            @{ Keys = 'CTRL+SHIFT+P,debug,SPACE,step,ENTER'; PostMs = 1500 },
            @{ Keys = 'CTRL+SHIFT+P,debug,SPACE,timeline,ENTER'; PostMs = 1000; Png = 'debugtimeline.png' }
        )
        Check = {
            param($ctx)
            $state = @($ctx.States)[-1]
            if ([int]$state.debug.snapshots -lt 2) { throw "快照数量不足（$($state.debug.snapshots)）" }
            if (-not $state.debug.timeline) { throw '时间轴面板没有打开' }
        }
        Expect = 'TTD：调试暂停/单步后记录变量快照，打开调试时间轴面板'
    },
    @{
        # WASM 沙箱垂直切片：命令面板跑内置 demo，断言返回值/日志/面板。
        Name        = 'wasm'
        Fixture     = 'debug_demo.py'
        MinNonWhite = 0.2
        Steps       = @(
            @{ Keys = 'ESC,CTRL+SHIFT+P,wasm,SPACE,sandbox,ENTER'; PostMs = 1500; Png = 'wasm.png' }
        )
        Check  = { param($ctx) Assert-WasmCase $ctx }
        Expect = 'WASM 沙箱：demo()=42、log=hello from wasm、面板显示；无 WASI'
    },
    @{
        # Notebook 垂直切片：解析 nbformat 4 + Python 内核执行代码单元。
        Name        = 'notebook'
        Fixture     = 'debug_demo.py'
        MinNonWhite = 0.2
        Steps       = @(
            @{ Keys = 'ESC,CTRL+SHIFT+P,notebook,SPACE,demo,ENTER'; PostMs = 2500; Png = 'notebook.png' }
        )
        Check  = { param($ctx) Assert-NotebookCase $ctx }
        Expect = 'Notebook 演示：3 个单元、代码单元输出 42 与 hello notebook、面板显示'
    },
    @{
        Name        = 'notebookfold'
        Fixture     = 'debug_demo.py'
        MinNonWhite = 0.2
        Steps       = @(
            @{ Keys = 'ESC,CTRL+SHIFT+P,notebook,SPACE,demo,ENTER'; PostMs = 2500 },
            @{ Keys = 'z'; PostMs = 600; Png = 'notebookfold.png' }
        )
        Check = {
            param($ctx)
            $lines = @(@($ctx.States)[-1].panel.lines)
            if (-not ($lines -match '已折叠')) { throw "Notebook 输出未折叠（$($lines -join ' | ')）" }
        }
        Expect = 'Notebook 输出折叠：按 Z 后只显示首行 + 已折叠 N 行'
    },
    @{
        # 打开真实 .ipynb（MYNOVA_NOTEBOOK 指定），而不是内置 demo。
        Name        = 'notebookopen'
        Fixture     = 'debug_demo.py'
        Env         = @{ MYNOVA_NOTEBOOK = (Join-Path $FixtureDir 'demo.ipynb') }
        MinNonWhite = 0.2
        Steps       = @(
            @{ Keys = 'ESC,CTRL+SHIFT+P,notebook,SPACE,open,ENTER'; PostMs = 3000; Png = 'notebookopen.png' }
        )
        Check  = { param($ctx) Assert-NotebookCase $ctx }
        Expect = 'Notebook：打开 fixture demo.ipynb，3 单元输出 42/hello notebook'
    },
    @{
        # 文本 cell 源（py:percent）：MYNOVA_NOTEBOOK 指向 cells.py。
        Name        = 'notebookpercent'
        Fixture     = 'debug_demo.py'
        Env         = @{ MYNOVA_NOTEBOOK = (Join-Path $FixtureDir 'cells.py') }
        MinNonWhite = 0.2
        Steps       = @(
            @{ Keys = 'ESC,CTRL+SHIFT+P,notebook,SPACE,open,ENTER'; PostMs = 3000; Png = 'notebookpercent.png' }
        )
        Check  = { param($ctx) Assert-NotebookCase $ctx }
        Expect = 'Notebook：py:percent cells.py，3 单元输出 42/hello notebook'
    },
    @{
        # 文本 cell 源另存为 .py（MYNOVA_NOTEBOOK_OUT 指定输出路径）。
        Name        = 'notebooksavepy'
        Fixture     = 'debug_demo.py'
        Env         = @{
            MYNOVA_NOTEBOOK     = (Join-Path $FixtureDir 'cells.py')
            MYNOVA_NOTEBOOK_OUT = (Join-Path $env:TEMP 'mynova-e2e-savepy.py')
        }
        Cleanup     = { Remove-Item (Join-Path $env:TEMP 'mynova-e2e-savepy.py') -Force -ErrorAction SilentlyContinue }
        MinNonWhite = 0.2
        Steps       = @(
            @{ Keys = 'ESC,CTRL+SHIFT+P,notebook,SPACE,open,ENTER'; PostMs = 3000 },
            @{ Keys = 'CTRL+SHIFT+P,notebook,SPACE,save,SPACE,py,ENTER'; PostMs = 800; Png = 'notebooksavepy.png' }
        )
        Check  = { param($ctx) Assert-NotebookSavePyCase $ctx }
        Expect = 'Notebook：另存 .py 含 # %% 与内容'
    },
    @{
        # ipynb 导出（MYNOVA_NOTEBOOK_OUT 指定输出路径）。
        Name        = 'notebookexport'
        Fixture     = 'debug_demo.py'
        Env         = @{
            MYNOVA_NOTEBOOK     = (Join-Path $FixtureDir 'demo.ipynb')
            MYNOVA_NOTEBOOK_OUT = (Join-Path $env:TEMP 'mynova-e2e-export.ipynb')
        }
        Cleanup     = { Remove-Item (Join-Path $env:TEMP 'mynova-e2e-export.ipynb') -Force -ErrorAction SilentlyContinue }
        MinNonWhite = 0.2
        Steps       = @(
            @{ Keys = 'ESC,CTRL+SHIFT+P,notebook,SPACE,open,ENTER'; PostMs = 3000 },
            @{ Keys = 'CTRL+SHIFT+P,notebook,SPACE,export,SPACE,ipynb,ENTER'; PostMs = 800; Png = 'notebookexport.png' }
        )
        Check  = { param($ctx) Assert-NotebookExportCase $ctx }
        Expect = 'Notebook：导出 .ipynb（nbformat 4、3 cells）'
    },
    @{
        # Notebook sidecar：临时副本打开，执行后输出写 .mynova/notebook/demo/outputs.json。
        Name        = 'notebooksidecar'
        Prepare     = {
            $ErrorActionPreference = 'Continue'
            $dir = Join-Path $env:TEMP ("mynova-notebook-sidecar-" + [guid]::NewGuid().ToString('N'))
            New-Item -ItemType Directory -Force -Path $dir | Out-Null
            Copy-Item -LiteralPath (Join-Path $FixtureDir 'demo.ipynb') -Destination (Join-Path $dir 'demo.ipynb') -Force
            $script:notebookSidecarDir = $dir
            return (Join-Path $dir 'demo.ipynb')
        }
        Cleanup     = {
            if ($script:notebookSidecarDir -and (Test-Path -LiteralPath $script:notebookSidecarDir)) {
                Remove-Item -LiteralPath $script:notebookSidecarDir -Recurse -Force -ErrorAction SilentlyContinue
            }
        }
        Env         = @{
            MYNOVA_NOTEBOOK         = { Join-Path $script:notebookSidecarDir 'demo.ipynb' }
            MYNOVA_NOTEBOOK_SIDECAR = '1'
        }
        MinNonWhite = 0.2
        Steps       = @(
            @{ Keys = 'ESC,CTRL+SHIFT+P,notebook,SPACE,open,ENTER'; PostMs = 3000; Png = 'notebooksidecar.png' }
        )
        Check  = { param($ctx) Assert-NotebookSidecarCase $ctx }
        Expect = 'Notebook：sidecar outputs.json 含 42/hello notebook'
    },
    @{
        # cell UI：↑/↓ 选择 + Enter 单 cell 执行。
        Name        = 'notebookcells'
        Fixture     = 'debug_demo.py'
        Env         = @{ MYNOVA_NOTEBOOK = (Join-Path $FixtureDir 'cells.py') }
        MinNonWhite = 0.2
        Steps       = @(
            @{ Keys = 'ESC,CTRL+SHIFT+P,notebook,SPACE,open,ENTER'; PostMs = 3000 },
            @{ Keys = 'DOWN,DOWN,ENTER'; PostMs = 2000; Png = 'notebookcells.png' }
        )
        Check  = { param($ctx) Assert-NotebookCellCase $ctx }
        Expect = 'Notebook cell UI：选中第 3 cell 并执行'
    },
    @{
        # Shift+Enter：运行当前 cell 并前进。
        Name        = 'notebookadvance'
        Prepare     = {
            $ErrorActionPreference = 'Continue'
            $dir = Join-Path $env:TEMP ("mynova-notebook-advance-" + [guid]::NewGuid().ToString('N'))
            New-Item -ItemType Directory -Force -Path $dir | Out-Null
            Copy-Item -LiteralPath (Join-Path $FixtureDir 'cells.py') -Destination (Join-Path $dir 'cells.py') -Force
            $script:notebookAdvanceDir = $dir
            return (Join-Path $dir 'cells.py')
        }
        Cleanup     = {
            if ($script:notebookAdvanceDir -and (Test-Path -LiteralPath $script:notebookAdvanceDir)) {
                Remove-Item -LiteralPath $script:notebookAdvanceDir -Recurse -Force -ErrorAction SilentlyContinue
            }
        }
        Env         = @{ MYNOVA_NOTEBOOK = { Join-Path $script:notebookAdvanceDir 'cells.py' } }
        MinNonWhite = 0.2
        Steps       = @(
            @{ Keys = 'ESC,CTRL+SHIFT+P,notebook,SPACE,open,ENTER'; PostMs = 2500 },
            @{ Keys = 'SHIFT+ENTER'; PostMs = 1500; Png = 'notebookadvance.png' }
        )
        Check  = { param($ctx) Assert-NotebookAdvanceCase $ctx }
        Expect = 'Notebook Shift+Enter 前进'
    },
    @{
        # cell 增删 + 写回：临时副本上删 2 个、加 1 个。
        Name        = 'notebookedit'
        Prepare     = {
            $ErrorActionPreference = 'Continue'
            $dir = Join-Path $env:TEMP ("mynova-notebook-edit-" + [guid]::NewGuid().ToString('N'))
            New-Item -ItemType Directory -Force -Path $dir | Out-Null
            Copy-Item -LiteralPath (Join-Path $FixtureDir 'cells.py') -Destination (Join-Path $dir 'cells.py') -Force
            $script:notebookEditDir = $dir
            return (Join-Path $dir 'cells.py')
        }
        Cleanup     = {
            if ($script:notebookEditDir -and (Test-Path -LiteralPath $script:notebookEditDir)) {
                Remove-Item -LiteralPath $script:notebookEditDir -Recurse -Force -ErrorAction SilentlyContinue
            }
        }
        Env         = @{ MYNOVA_NOTEBOOK = { Join-Path $script:notebookEditDir 'cells.py' } }
        MinNonWhite = 0.2
        Steps       = @(
            @{ Keys = 'ESC,CTRL+SHIFT+P,notebook,SPACE,open,ENTER'; PostMs = 2500 },
            @{ Keys = 'CTRL+SHIFT+P,notebook,SPACE,remove,SPACE,cell,ENTER'; PostMs = 700 },
            @{ Keys = 'CTRL+SHIFT+P,notebook,SPACE,remove,SPACE,cell,ENTER'; PostMs = 700 },
            @{ Keys = 'CTRL+SHIFT+P,notebook,SPACE,add,SPACE,cell,ENTER'; PostMs = 700; Png = 'notebookedit.png' }
        )
        Check  = { param($ctx) Assert-NotebookEditCase $ctx }
        Expect = 'Notebook cell 增删并写回'
    },
    @{
        # cell 内联编辑：F2 进编辑器，Ctrl+A 替换，Ctrl+S 写回。
        Name        = 'notebookcelledit'
        Prepare     = {
            $ErrorActionPreference = 'Continue'
            $dir = Join-Path $env:TEMP ("mynova-notebook-celledit-" + [guid]::NewGuid().ToString('N'))
            New-Item -ItemType Directory -Force -Path $dir | Out-Null
            Copy-Item -LiteralPath (Join-Path $FixtureDir 'cells.py') -Destination (Join-Path $dir 'cells.py') -Force
            $script:notebookCellEditDir = $dir
            return (Join-Path $dir 'cells.py')
        }
        Cleanup     = {
            if ($script:notebookCellEditDir -and (Test-Path -LiteralPath $script:notebookCellEditDir)) {
                Remove-Item -LiteralPath $script:notebookCellEditDir -Recurse -Force -ErrorAction SilentlyContinue
            }
        }
        Env         = @{ MYNOVA_NOTEBOOK = { Join-Path $script:notebookCellEditDir 'cells.py' } }
        MinNonWhite = 0.2
        Steps       = @(
            @{ Keys = 'ESC,CTRL+SHIFT+P,notebook,SPACE,open,ENTER'; PostMs = 2500 },
            @{ Keys = 'F2,CTRL+A,9,9,CTRL+S'; PostMs = 1200; Png = 'notebookcelledit.png' }
        )
        Check  = { param($ctx) Assert-NotebookCellEditCase $ctx }
        Expect = 'Notebook cell 内联编辑并写回'
    },
    @{
        # 富输出白名单：文件里已有 text/plain + JS 输出。
        Name        = 'notebookoutputs'
        Fixture     = 'debug_demo.py'
        Env         = @{ MYNOVA_NOTEBOOK = (Join-Path $FixtureDir 'outputs.ipynb') }
        MinNonWhite = 0.2
        Steps       = @(
            @{ Keys = 'ESC,CTRL+SHIFT+P,notebook,SPACE,open,ENTER'; PostMs = 2000 },
            @{ Keys = 'CTRL+SHIFT+P,notebook,SPACE,show,SPACE,outputs,ENTER'; PostMs = 800; Png = 'notebookoutputs.png' }
        )
        Check  = { param($ctx) Assert-NotebookOutputsCase $ctx }
        Expect = 'Notebook 富输出白名单'
    },
    @{
        # 图片内嵌：image.ipynb 里 8×4 PNG，命令后按像素内嵌。
        Name        = 'notebookimage'
        Fixture     = 'debug_demo.py'
        Env         = @{ MYNOVA_NOTEBOOK = (Join-Path $FixtureDir 'image.ipynb') }
        MinNonWhite = 0.2
        Steps       = @(
            @{ Keys = 'ESC,CTRL+SHIFT+P,notebook,SPACE,open,ENTER'; PostMs = 2000 },
            @{ Keys = 'CTRL+SHIFT+P,notebook,SPACE,inline,SPACE,image,ENTER'; PostMs = 1000; Png = 'notebookimage.png' }
        )
        Check  = { param($ctx) Assert-NotebookImageCase $ctx }
        Expect = 'Notebook 图片内嵌 8×4'
    },
    @{
        # SSH 垂直切片（opt-in，需要 asyncssh 起本地 fixture 服务端）：
        # 系统 OpenSSH 客户端 → 127.0.0.1:2222 → 远端回 mynova-ssh-ok。
        #   powershell -File tools\e2e\cases.ps1 -Only ssh
        Name        = 'ssh'
        OptIn       = $true
        Fixture     = 'debug_demo.py'
        Env         = @{
            MYNOVA_SSH_TARGET = 'mynova@127.0.0.1:2222'
            MYNOVA_SSH_KEY    = (Join-Path $env:TEMP 'mynova-ssh-e2e-key')
        }
        Prepare     = {
            $ErrorActionPreference = 'Continue'
            $key = Join-Path $env:TEMP 'mynova-ssh-e2e-key'
            python -c "import asyncssh" 2>$null
            if ($LASTEXITCODE -ne 0) {
                python -m pip install asyncssh 2>$null | Out-Null
            }
            Remove-Item $key -Force -ErrorAction SilentlyContinue
            python -c "import asyncssh; open(r'$key','wb').write(asyncssh.generate_private_key('ssh-ed25519').export_private_key())"
            $server = Start-Process -FilePath python -ArgumentList @('tools\ssh_fixture_server.py', '2222') `
                -WorkingDirectory $Root -PassThru -WindowStyle Hidden
            $script:sshServerPid = $server.Id
            Start-Sleep -Seconds 2
            return (Join-Path $Root 'tools\e2e\fixtures\debug_demo.py')
        }
        Cleanup     = {
            $ErrorActionPreference = 'Continue'
            if ($script:sshServerPid) { Stop-Process -Id $script:sshServerPid -Force -ErrorAction SilentlyContinue }
            Remove-Item (Join-Path $env:TEMP 'mynova-ssh-e2e-key') -Force -ErrorAction SilentlyContinue
        }
        MinNonWhite = 0.2
        Steps       = @(
            @{ Keys = 'ESC,CTRL+SHIFT+P,ssh,SPACE,demo,ENTER'; PostMs = 2500; Png = 'ssh.png' }
        )
        Check  = { param($ctx) Assert-SshCase $ctx }
        Expect = 'SSH 演示：连接 127.0.0.1:2222，远端输出 mynova-ssh-ok，面板显示'
    },
    @{
        # SSH 读取远程文件（opt-in，同 ssh fixture）：cat remote_demo.py → 本地副本标签。
        Name        = 'sshread'
        OptIn       = $true
        Prepare     = {
            $ErrorActionPreference = 'Continue'
            $key = Join-Path $env:TEMP 'mynova-ssh-e2e-key'
            python -c "import asyncssh" 2>$null
            if ($LASTEXITCODE -ne 0) {
                python -m pip install asyncssh 2>$null | Out-Null
            }
            Remove-Item $key -Force -ErrorAction SilentlyContinue
            python -c "import asyncssh; open(r'$key','wb').write(asyncssh.generate_private_key('ssh-ed25519').export_private_key())"
            $server = Start-Process -FilePath python -ArgumentList @('tools\ssh_fixture_server.py', '2222') `
                -WorkingDirectory $Root -PassThru -WindowStyle Hidden
            $script:sshServerPid = $server.Id
            Start-Sleep -Seconds 2
            return (Join-Path $Root 'tools\e2e\fixtures\debug_demo.py')
        }
        Cleanup     = {
            $ErrorActionPreference = 'Continue'
            if ($script:sshServerPid) { Stop-Process -Id $script:sshServerPid -Force -ErrorAction SilentlyContinue }
            Remove-Item (Join-Path $env:TEMP 'mynova-ssh-e2e-key') -Force -ErrorAction SilentlyContinue
        }
        Env         = @{
            MYNOVA_SSH_TARGET = 'mynova@127.0.0.1:2222'
            MYNOVA_SSH_KEY    = (Join-Path $env:TEMP 'mynova-ssh-e2e-key')
            MYNOVA_SSH_REMOTE = 'remote_demo.py'
        }
        MinNonWhite = 0.2
        Steps       = @(
            @{ Keys = 'ESC,CTRL+SHIFT+P,ssh,SPACE,read,ENTER'; PostMs = 3000; Png = 'sshread.png' }
        )
        Check  = { param($ctx) Assert-SshReadCase $ctx }
        Expect = 'SSH 读远程文件：remote_demo.py'
    },
    @{
        # IME 内联预编辑：命令面板注入预编辑串（与真实 Ime::Preedit 同一渲染路径）。
        Name        = 'ime'
        Fixture     = 'debug_demo.py'
        MinNonWhite = 0.2
        Steps       = @(
            @{ Keys = 'ESC,CTRL+SHIFT+P,ime,SPACE,demo,ENTER'; PostMs = 800; Png = 'ime.png' }
        )
        Check  = { param($ctx) Assert-ImeCase $ctx }
        Expect = 'IME 预编辑：STATE.ime.preedit=にほんご，正文光标处显示预编辑串'
    },
    @{
        # 侧栏项目搜索：文件夹启动 → Ctrl+Shift+F → def，验证命中与 mtime 缓存。
        Name        = 'projectsearch'
        Folder      = 'project'
        MinNonWhite = 0.2
        Steps       = @(
            @{ Keys = 'ESC,CTRL+SHIFT+F,d,e,f'; PostMs = 900; Png = 'projectsearch.png' }
        )
        Check  = { param($ctx) Assert-ProjectSearchCase $ctx }
        Expect = '项目搜索：命中 a.py/b.py 两处（hits>=2），后续输入走缓存（cached>=2）'
    },
    @{
        # 方案面板：文件夹里带 .mynova/schemes/demo.json，命令面板 schemes 打开面板。
        Name        = 'schemes'
        Folder      = 'project'
        MinNonWhite = 0.2
        Steps       = @(
            @{ Keys = 'ESC,CTRL+SHIFT+P,schemes,ENTER'; PostMs = 800; Png = 'schemes.png' }
        )
        Check  = { param($ctx) Assert-SchemesCase $ctx }
        Expect = '方案面板：显示「演示方案」（来自 .mynova/schemes/demo.json）'
    },
    @{
        # 导出方案：临时副本里写 .mynova/exports/scheme-demo.json。
        Name        = 'schemeexport'
        FolderCopy  = 'project'
        Prepare     = { return (Join-Path $FixtureDir 'project\a.py') }
        MinNonWhite = 0.2
        Steps       = @(
            @{ Keys = 'ESC,CTRL+SHIFT+P,schemes,ENTER'; PostMs = 500 },
            @{ Keys = 'CTRL+SHIFT+P,export,SPACE,scheme,ENTER'; PostMs = 700 },
            @{ Keys = 'CTRL+SHIFT+P,exports,ENTER'; PostMs = 600; Png = 'schemeexport.png' }
        )
        Check  = { param($ctx) Assert-SchemeExportCase $ctx }
        Expect = '状态栏「已导出方案」+ 导出目录列出 scheme-demo.json'
    },
    @{
        # 逐块对比：先改一行（标题带 *），命令面板 hunks 打开底部 diff 面板。
        Name          = 'hunks'
        Fixture       = 'debug_demo.py'
        AllowModified = $true
        MinNonWhite   = 0.2
        Steps         = @(
            # 先 ESC：前一条用例被强杀时可能留下恢复提示模态，会吞掉按键。
            @{ Keys = 'ESC,Z'; PostMs = 300; Png = 'hunks-edited.png' },
            @{ Keys = 'CTRL+SHIFT+P,hunks,ENTER'; PostMs = 800; Png = 'hunks.png' }
        )
        Check  = { param($ctx) Assert-HunksCase $ctx }
        Expect = '逐块对比：改一行后 hunks 面板显示 diff（Zdef 行）'
    },
    @{
        # 三路合并：MYNOVA_MERGE_THEIRS 指定 theirs（绕过文件选择框），结果进新标签。
        Name          = 'merge'
        Fixture       = 'debug_demo.py'
        AllowModified = $true
        Env           = @{ MYNOVA_MERGE_THEIRS = (Join-Path $FixtureDir 'merge_theirs.py') }
        MinNonWhite   = 0.2
        Steps         = @(
            @{ Keys = 'ESC,CTRL+SHIFT+P,merge,ENTER'; PostMs = 900; Png = 'merge.png' }
        )
        Check  = { param($ctx) Assert-MergeCase $ctx }
        Expect = '三路合并：结果里出现 theirs 的 value = 99'
    },
    @{
        # 长行顶点压测：20000 字符单行，顶点数必须被右裁剪限制（<= 20000）。
        Name        = 'longline'
        MinNonWhite = 0.2
        Prepare     = {
            $path = Join-Path $env:TEMP 'mynova-longline-e2e.py'
            $line = ('x' * 20000) + "`n"
            [System.IO.File]::WriteAllText($path, $line, [System.Text.UTF8Encoding]::new($false))
            return $path
        }
        Steps       = @(
            @{ Keys = 'ESC'; PostMs = 600; Png = 'longline.png' }
        )
        Check  = { param($ctx) Assert-LonglineCase $ctx }
        Expect = '长行：20000 字符单行，frame_vertices<=20000 且行数=1'
    },
    @{
        # 侧栏新建文件：文件夹启动 → 命令面板 tree new file。
        Name        = 'treeops'
        Fast        = $true
        Folder      = 'project'
        Prepare     = {
            Get-ChildItem (Join-Path $FixtureDir 'project') -Filter 'untitled*' -File -ErrorAction SilentlyContinue |
                Remove-Item -Force -ErrorAction SilentlyContinue
            return (Join-Path $FixtureDir 'project\a.py')
        }
        Cleanup     = {
            Get-ChildItem (Join-Path $FixtureDir 'project') -Filter 'untitled*' -File -ErrorAction SilentlyContinue |
                Remove-Item -Force -ErrorAction SilentlyContinue
        }
        MinNonWhite = 0.2
        Steps       = @(
            @{ Keys = 'ESC,CTRL+SHIFT+P,tree,SPACE,new,SPACE,file,ENTER'; PostMs = 800; Png = 'treeops.png' }
        )
        Check  = { param($ctx) Assert-TreeCreateCase $ctx }
        Expect = '侧栏新建文件：命令后出现 untitled.txt'
    },
    @{
        # 标签拖拽重排：Ctrl+N 开第二个标签，把第一个拖到第二个位置。
        Name        = 'tabdrag'
        Fixture     = 'debug_demo.py'
        AllowModified = $true
        MinNonWhite = 0.2
        Steps       = @(
            @{ Keys = 'ESC,CTRL+N'; PostMs = 500 },
            @{ Drag = '91,16,261,16'; PostMs = 500; Png = 'tabdrag.png' }
        )
        Check  = { param($ctx) Assert-TabDragCase $ctx }
        Expect = '标签拖拽：顺序变为 未命名, debug_demo.py'
    },
    @{
        # 关于模态。
        Name        = 'about'
        MinNonWhite = 0.2
        Steps       = @(
            @{ Keys = 'ESC,CTRL+SHIFT+P,about,ENTER'; PostMs = 400; Png = 'about.png' }
        )
        Check  = { param($ctx) Assert-AboutCase $ctx }
        Expect = '「关于」模态打开'
    },
    @{
        # 运行记录面板（fixtures/project 里有 .mynova/runs/run-demo.json）。
        Name        = 'runs'
        Folder      = 'project'
        MinNonWhite = 0.2
        Steps       = @(
            @{ Keys = 'ESC,CTRL+SHIFT+P,runs,ENTER'; PostMs = 600; Png = 'runs.png' }
        )
        Check  = { param($ctx) Assert-RunsCase $ctx }
        Expect = '底部「运行记录」面板打开'
    },
    @{
        # 运行记录删除：fixture 复制到临时目录，面板里 Delete 删除唯一一条。
        Name        = 'runsdelete'
        FolderCopy  = 'project'
        Prepare     = { return (Join-Path $FixtureDir 'project\a.py') }
        MinNonWhite = 0.2
        Steps       = @(
            @{ Keys = 'ESC,CTRL+SHIFT+P,runs,ENTER'; PostMs = 700 },
            @{ Keys = 'DELETE'; PostMs = 800; Png = 'runsdelete.png' }
        )
        Check  = { param($ctx) Assert-RunsDeleteCase $ctx }
        Expect = '运行记录 (0)：删除成功'
    },
    @{
        # 编码切换：GBK 文件按 UTF-8 重新打开。
        Name        = 'encoding'
        Fixture     = 'gbk.txt'
        MinNonWhite = 0.2
        Steps       = @(
            @{ Keys = 'ESC,CTRL+SHIFT+P,encoding,SPACE,utf8,ENTER'; PostMs = 700; Png = 'encoding.png' }
        )
        Check  = { param($ctx) Assert-EncodingCase $ctx }
        Expect = '编码切换：UTF-8 重开'
    },
    @{
        # 键盘快捷键模态。
        Name        = 'shortcuts'
        MinNonWhite = 0.2
        Steps       = @(
            @{ Keys = 'ESC,CTRL+SHIFT+P,shortcuts,ENTER'; PostMs = 400; Png = 'shortcuts.png' }
        )
        Check  = { param($ctx) Assert-ShortcutsCase $ctx }
        Expect = '快捷键模态打开'
    },
    @{
        # 运行详情：runs 面板 → Enter。
        Name        = 'runsdetail'
        Folder      = 'project'
        MinNonWhite = 0.2
        Steps       = @(
            @{ Keys = 'ESC,CTRL+SHIFT+P,runs,ENTER'; PostMs = 500 },
            @{ Keys = 'ENTER'; PostMs = 600; Png = 'runsdetail.png' }
        )
        Check  = { param($ctx) Assert-RunDetailCase $ctx }
        Expect = '运行详情：id/duration/output'
    },
    @{
        # 导出运行记录：临时副本里写 .mynova/exports/run-demo.json。
        Name        = 'runsexport'
        FolderCopy  = 'project'
        Prepare     = { return (Join-Path $FixtureDir 'project\a.py') }
        MinNonWhite = 0.2
        Steps       = @(
            @{ Keys = 'ESC,CTRL+SHIFT+P,runs,ENTER'; PostMs = 500 },
            @{ Keys = 'CTRL+SHIFT+P,export,SPACE,run,ENTER'; PostMs = 700; Png = 'runsexport.png' }
        )
        Check  = { param($ctx) Assert-RunsExportCase $ctx }
        Expect = '状态栏「已导出运行记录」'
    },
    @{
        # 条件断点：命令面板 breakpoint condition → 输入 x → Enter。
        Name        = 'debugcond'
        Fixture     = 'debug_demo.py'
        MinNonWhite = 0.2
        Steps       = @(
            @{ Keys = 'ESC,CTRL+SHIFT+P,breakpoint,SPACE,condition,ENTER,x,ENTER'; PostMs = 600; Png = 'debugcond.png' }
        )
        Check  = { param($ctx) Assert-ConditionCase $ctx }
        Expect = '条件断点：第 2 行条件 x'
    },
    @{
        # 调试附加（mock 适配器接受 attach，停在第 1 行）。
        Name        = 'debugattach'
        Fixture     = 'debug_demo.py'
        Env         = @{
            MYNOVA_DAP_ATTACH = '1'
            MYNOVA_DAP        = ("python " + (Join-Path $Root 'tools\mock_dap.py'))
        }
        MinNonWhite = 0.2
        Steps       = @(
            @{ Keys = 'ESC,CTRL+SHIFT+P,debug,SPACE,attach,ENTER'; PostMs = 2500; Png = 'debugattach.png' }
        )
        Check  = { param($ctx) Assert-AttachCase $ctx }
        Expect = '调试附加：暂停 mock.py:1'
    },
    @{
        # 真实 debugpy attach（opt-in）：attach_wait.py 等监听就绪后启动目标。
        Name        = 'debugattachreal'
        OptIn       = $true
        Prepare     = { New-RealAttachTarget }
        Cleanup     = { Remove-RealAttachTarget }
        Env         = @{ MYNOVA_DAP_LISTEN = '127.0.0.1:5679' }
        MinNonWhite = 0.2
        Steps       = @(
            @{ Keys = 'ESC,F9'; PostMs = 300 },
            @{ Keys = 'CTRL+SHIFT+P,debug,SPACE,attach,ENTER'; PostMs = 10000; Png = 'debugattach-real.png' }
        )
        Check  = { param($ctx) Assert-RealAttachCase $ctx }
        Expect = '真实 debugpy attach：暂停 attach_demo.py:1'
    },
    @{
        # TCP transport：MYNOVA_DAP_TCP 连 mock DAP server，验证 connect_tcp 全链路。
        Name        = 'debugattachtcp'
        Fixture     = 'debug_demo.py'
        Prepare     = { New-DapTcpServer }
        Cleanup     = { Remove-DapTcpServer }
        Env         = @{
            MYNOVA_DAP_TCP    = '127.0.0.1:5682'
            MYNOVA_DAP_ATTACH = '1'
        }
        MinNonWhite = 0.2
        Steps       = @(
            @{ Keys = 'ESC,F9'; PostMs = 400 },
            @{ Keys = 'CTRL+SHIFT+P,debug,SPACE,attach,ENTER'; PostMs = 2500; Png = 'debugattach-tcp.png' }
        )
        Check  = { param($ctx) Assert-AttachTcpCase $ctx }
        Expect = 'TCP attach：暂停 tcp.py:1'
    },
    @{
        # 调试线程切换：debug start 后 ↓ 选 Worker、Enter 切换。
        Name        = 'debugthreads'
        Fixture     = 'debug_demo.py'
        Env         = @{ MYNOVA_DAP = ("python " + (Join-Path $Root 'tools\mock_dap.py')) }
        MinNonWhite = 0.2
        Steps       = @(
            @{ Keys = 'ESC,CTRL+SHIFT+P,debug,SPACE,start,ENTER'; PostMs = 2000 },
            @{ Keys = 'DOWN,ENTER'; PostMs = 800; Png = 'debugthreads.png' }
        )
        Check  = { param($ctx) Assert-DebugThreadCase $ctx }
        Expect = '调试线程切换：Worker 帧'
    },
    @{
        # 清除条件断点：设置 x 后，再执行 breakpoint clear condition。
        Name        = 'debugcondclear'
        Fixture     = 'debug_demo.py'
        Env         = @{ MYNOVA_DAP = ("python " + (Join-Path $Root 'tools\mock_dap.py')) }
        MinNonWhite = 0.2
        Steps       = @(
            @{ Keys = 'ESC,CTRL+SHIFT+P,breakpoint,SPACE,condition,ENTER,x,ENTER'; PostMs = 600 },
            @{ Keys = 'CTRL+SHIFT+P,breakpoint,SPACE,clear,SPACE,condition,ENTER'; PostMs = 800; Png = 'debugcondclear.png' }
        )
        Check  = { param($ctx) Assert-ConditionClearCase $ctx }
        Expect = '清除条件断点：条件空、断点行保留'
    },
    @{
        # 调试求值：F9 断点 → debug start → debug evaluate 输入 x。
        Name        = 'debugwatch'
        Fixture     = 'debug_demo.py'
        Env         = @{ MYNOVA_DAP = ("python " + (Join-Path $Root 'tools\mock_dap.py')) }
        MinNonWhite = 0.2
        Steps       = @(
            @{ Keys = 'ESC,F9'; PostMs = 300 },
            @{ Keys = 'CTRL+SHIFT+P,debug,SPACE,start,ENTER'; PostMs = 1800 },
            @{ Keys = 'CTRL+SHIFT+P,debug,SPACE,evaluate,ENTER,x,ENTER'; PostMs = 800; Png = 'debugwatch.png' }
        )
        Check  = { param($ctx) Assert-DebugWatchCase $ctx }
        Expect = '调试求值 x = 42 + 断点列表'
    },
    @{
        # 侧栏右键菜单：右键 a.py 行 → 点「新建文件」。
        Name        = 'sidebarmenu'
        Folder      = 'project'
        Prepare     = {
            Get-ChildItem (Join-Path $FixtureDir 'project') -Filter 'untitled*' -File -ErrorAction SilentlyContinue |
                Remove-Item -Force -ErrorAction SilentlyContinue
            return (Join-Path $FixtureDir 'project\a.py')
        }
        Cleanup     = {
            Get-ChildItem (Join-Path $FixtureDir 'project') -Filter 'untitled*' -File -ErrorAction SilentlyContinue |
                Remove-Item -Force -ErrorAction SilentlyContinue
        }
        MinNonWhite = 0.2
        Steps       = @(
            @{ RightClick = '60,97'; PostMs = 400 },
            @{ Click = '130,112'; PostMs = 700; Png = 'sidebarmenu.png' }
        )
        Check  = { param($ctx) Assert-SidebarMenuCase $ctx }
        Expect = '侧栏右键菜单 → 新建文件成功'
    },
    @{
        # 右侧 Content 面板：文件 → 命令面板 content outline。
        Name        = 'contentpanel'
        Fast        = $true
        Fixture     = 'debug_demo.py'
        MinNonWhite = 0.2
        Steps       = @(
            @{ Keys = 'ESC,CTRL+SHIFT+P,content,SPACE,outline,ENTER'; PostMs = 800; Png = 'contentpanel.png' }
        )
        Check  = { param($ctx) Assert-ContentPanelCase $ctx }
        Expect = '内容面板：大纲显示 compute'
    },
    @{
        # 内容面板点击：大纲第一行 → 跳到 compute（x 在面板内，y=90 对应第一行）。
        Name        = 'contentclick'
        Fixture     = 'debug_demo.py'
        MinNonWhite = 0.2
        Steps       = @(
            @{ Keys = 'ESC,CTRL+SHIFT+P,content,SPACE,outline,ENTER'; PostMs = 800; Png = 'contentclick-before.png' },
            @{ Click = '1700,90'; PostMs = 500; Png = 'contentclick.png' }
        )
        Check  = { param($ctx) Assert-ContentClickCase $ctx }
        Expect = '内容面板点击：大纲行 → 跳到 compute'
    },
    @{
        # 标签关闭按钮：点标签右侧 ×（TAB_START_X+TAB_WIDTH-10, y=16）。
        Name          = 'tabclose'
        Fast        = $true
        Fixture       = 'debug_demo.py'
        AllowModified = $true
        MinNonWhite   = 0.2
        Steps         = @(
            @{ Click = '166,16'; PostMs = 500; Png = 'tabclose.png' }
        )
        Check  = { param($ctx) Assert-TabCloseCase $ctx }
        Expect = '标签关闭按钮：点击 × 后回到未命名'
    },
    @{
        Name = 'tabmenu'
        Fast = $true
        Fixture = 'debug_demo.py'
        MinNonWhite = 0.2
        Steps = @(
            @{ Keys = 'ESC,CTRL+N'; PostMs = 500 },
            @{ RightClick = '200,16'; PostMs = 500; Png = 'tabmenu.png' }
        )
        Expect = '标签右键菜单：关闭其他/关闭右侧/固定/关闭'
    },
    @{
        Name = 'problems'
        Fast = $true
        Fixture = 'debug_demo.py'
        MinNonWhite = 0.2
        Steps = @(
            @{ Keys = 'ESC,CTRL+SHIFT+M'; PostMs = 800; Png = 'problems.png' }
        )
        Check = {
            param($ctx)
            $title = @($ctx.States)[-1].panel.title
            if ($title -notlike '问题*') { throw "Problems 面板未打开（panel.title=$title）" }
        }
        Expect = 'Problems 面板：Ctrl+Shift+M 打开，标题显示问题数量'
    },
    @{
        Name = 'breadcrumb'
        Fast = $true
        Fixture = 'fold.py'
        MinNonWhite = 0.2
        Steps = @(
            @{ Keys = 'ESC'; PostMs = 600; Png = 'breadcrumb.png' }
        )
        Check = {
            param($ctx)
            $crumbs = @(@($ctx.States)[-1].breadcrumbs)
            if ($crumbs.Count -lt 2) { throw "面包屑为空（$($crumbs -join '')）" }
            if (-not ($crumbs -match 'def first')) { throw "面包屑没有 def first（$($crumbs -join ' > ')）" }
        }
        Expect = '面包屑：fold.py > def first'
    },
    @{
        Name = 'statusmenu'
        Fast = $true
        Fixture = 'debug_demo.py'
        MinNonWhite = 0.2
        Steps = @(
            @{ Click = '300,985'; PostMs = 500; Png = 'statusmenu.png' }
        )
        Expect = '状态栏点击：编码/换行/主题菜单'
    },
    @{
        Name = 'hover'
        Fast = $true
        Fixture = 'debug_demo.py'
        Env = @{ MYNOVA_LSP = ("python " + (Join-Path $Root 'tools\mock_lsp.py')) }
        MinNonWhite = 0.2
        Steps = @(
            @{ Keys = 'ESC,CTRL+F,ALT+C,compute,ENTER,ESC,CTRL+SHIFT+H'; PostMs = 3500; Png = 'hover.png' }
        )
        Check = {
            param($ctx)
            $status = @($ctx.States)[-1].status
            if ($status -notmatch '悬停') { throw "没有触发 LSP hover（status=$status）" }
        }
        Expect = 'LSP Hover：Ctrl+Shift+H 显示 compute 的悬停信息'
    },
    @{
        Name = 'signature'
        Fast = $true
        Fixture = 'debug_demo.py'
        Env = @{ MYNOVA_LSP = ("python " + (Join-Path $Root 'tools\mock_lsp.py')) }
        MinNonWhite = 0.2
        Steps = @(
            @{ Keys = 'ESC,CTRL+G,6,ENTER,RIGHT,RIGHT,RIGHT,RIGHT,RIGHT,RIGHT,RIGHT,RIGHT,RIGHT,RIGHT,CTRL+SHIFT+I'; PostMs = 3000; Png = 'signature.png' }
        )
        Check = {
            param($ctx)
            $status = @($ctx.States)[-1].status
            if ($status -notmatch '签名') { throw "没有触发 Signature Help（status=$status）" }
        }
        Expect = 'LSP Signature Help：compute( 的参数签名与当前参数'
    },
    @{
        Name = 'quickfix'
        Fast = $true
        Fixture = 'debug_demo.py'
        Env = @{ MYNOVA_LSP = ("python " + (Join-Path $Root 'tools\mock_lsp.py')) }
        MinNonWhite = 0.2
        Steps = @(
            @{ Keys = 'ESC,CTRL+SHIFT+K'; PostMs = 2500; Png = 'quickfix.png' }
        )
        Check = {
            param($ctx)
            $status = @($ctx.States)[-1].status
            if ($status -notmatch '快速修复') { throw "没有触发 Quick Fix（status=$status）" }
        }
        Expect = 'Quick Fix：Ctrl+Shift+K 列出 code action'
    },
    @{
        Name = 'quickfixapply'
        Fast = $true
        Fixture = 'debug_demo.py'
        Env = @{ MYNOVA_LSP = 'python tools/mock_lsp.py' }
        AllowModified = $true
        MinNonWhite = 0.2
        Steps = @(
            @{ Keys = 'ESC,CTRL+SHIFT+K,ENTER'; PostMs = 1500; Png = 'quickfixapply.png' }
        )
        Check = {
            param($ctx)
            $state = @($ctx.States)[-1]
            if ($state.status -notmatch '已应用') { throw "没有应用 code action（$($state.status)）" }
            $text = (@($state.lines) -join "`n")
            if ($text -notmatch 'GOOD') { throw "缓冲区没有出现 GOOD（$text）" }
        }
        Expect = 'Quick Fix 应用：mock LSP 返回 WorkspaceEdit，当前缓冲区被替换为 GOOD'
    },
    @{
        # 真实 debugpy 联调（opt-in，需 pip install debugpy）：默认套件不跑。
        #   powershell -File tools\e2e\cases.ps1 -Only debug-real
        Name        = 'debug-real'
        OptIn       = $true
        Fixture     = 'debug_demo.py'
        Env         = @{ MYNOVA_DAP = 'python -m debugpy.adapter' }
        MinNonWhite = 0.2
        Steps       = @(
            @{ Keys = 'ESC,DOWN,DOWN,F9'; PostMs = 500; Png = 'debug-real-breakpoint.png' },
            @{ Keys = 'CTRL+SHIFT+P,debug,SPACE,start,ENTER'; PostMs = 6000; Png = 'debug-real.png' },
            @{ Keys = 'CTRL+SHIFT+P,debug,SPACE,continue,ENTER'; PostMs = 3000; Png = 'debug-real-continued.png' }
        )
        Check  = { param($ctx) Assert-RealDebugCase $ctx }
        Expect = '真实 debugpy：F9 第 3 行；暂停 debug_demo.py:3 且 value=42；continue 后 terminated'
    }
)

$lockHeld = $false
$results = @()
$script:failCategories = @{}
$script:retryCount = 0
$runCases = $cases
# 全量 GUI E2E 对桌面输入很敏感：默认只跑 Fast；全量需显式 -Full（或 CI），
# 且运行前不能有别的 mynova-app/e2e 抢焦点。
$isCi = $env:CI -match '^(?i)true$'
if (-not $Fast -and -not $Full -and -not $Only -and -not $isCi) {
    Write-Host '默认只跑 Fast（10 条）。全量需要 -Full，且请在干净桌面、无人操作时运行。'
    $Fast = $true
}
if ($Full -and -not $Only) {
    $strays = @(Get-Process mynova-app, e2e -ErrorAction SilentlyContinue)
    if ($strays.Count -gt 0) {
        Write-Host ('全量 E2E 前发现残留进程: ' + (($strays | ForEach-Object { "$($_.ProcessName)#$($_.Id)" }) -join ', '))
        Write-Host '请先关闭这些进程（避免输入串窗），或改用 -Fast / -Only 指定用例。'
        exit 2
    }
}
if ($Only) {
    $patterns = @($Only.Split(',') | ForEach-Object { $_.Trim() } | Where-Object { $_ })
    $runCases = @($cases | Where-Object {
        $case = $_
        @($patterns | Where-Object { $case.Name -like $_ }).Count -gt 0
    })
    if ($runCases.Count -eq 0) {
        throw "-Only '$Only' 没有匹配任何用例（可用：$($cases.Name -join ', ')）"
    }
    Write-Host "只跑用例: $($runCases.Name -join ', ')"
} else {
    # OptIn 用例（依赖额外环境，如 debugpy）默认不跑；用 -Only 显式指定。
    $runCases = @($cases | Where-Object { -not $_['OptIn'] })
    $optIn = @($cases | Where-Object { $_['OptIn'] })
    if ($optIn.Count -gt 0) {
        Write-Host ("默认跳过 opt-in 用例: " + (($optIn | ForEach-Object { $_['Name'] }) -join ', ') + "（用 -Only 指定）")
    }
    if ($Fast) {
        $runCases = @($runCases | Where-Object { $_['Fast'] })
        Write-Host ("-Fast：只跑 " + $runCases.Count + " 条快档用例（全量用里程碑模式 / CI）")
    }
    if ($env:MYNOVA_E2E_SKIP) {
        $skip = @($env:MYNOVA_E2E_SKIP.Split(',') | ForEach-Object { $_.Trim() } | Where-Object { $_ })
        $runCases = @($runCases | Where-Object { $skip -notcontains $_['Name'] })
        Write-Host ('CI 跳过（桌面焦点敏感）: ' + ($skip -join ', '))
    }
}
try {
    if ($NoLock) {
        Write-Host '桌面锁: 已按 -NoLock 跳过'
    }
    else {
        if (-not (Acquire-DesktopLock)) {
            Write-Host '结果: 未拿到桌面锁，已放弃（不启动 GUI，避免按键串窗）' -ForegroundColor Yellow
            exit 2
        }
        $lockHeld = $true
    }

    foreach ($case in $runCases) {
        $results += Invoke-MyNovaCase -Case $case
    }
}
finally {
    if ($lockHeld) { Remove-DesktopLock }
    if ($e2eBackupDir -and (Test-Path -LiteralPath $e2eBackupDir)) {
        Remove-Item -LiteralPath $e2eBackupDir -Recurse -Force -ErrorAction SilentlyContinue
    }
}

Write-Host ''
Write-Host '用例汇总:'
$results | Format-Table Name, Ok, Bytes, Ratio, Error -AutoSize | Out-String | Write-Host
Write-Host '截图:'
foreach ($r in $results) {
    $state = if ($r.Ok) { 'PASS' } else { 'FAIL' }
    Write-Host ("  [{0}] {1}  {2}  {3} bytes" -f $state, $r.Name, $r.Path, $r.Bytes)
    if ($r.Detail) { Write-Host ("          {0}" -f $r.Detail) }
}
if ($script:retryCount -gt 0) {
    Write-Host ("重试次数: {0}" -f $script:retryCount)
}
if ($script:failCategories.Count -gt 0) {
    Write-Host '失败分类（含重试内的失败）:'
    foreach ($key in ($script:failCategories.Keys | Sort-Object)) {
        Write-Host ("  {0}: {1}" -f $key, $script:failCategories[$key])
    }
}
Write-Host "截图目录: $OutDir"

$failed = @($results | Where-Object { -not $_.Ok })
if ($failed.Count -gt 0) {
    if ($env:GITHUB_ACTIONS -eq 'true') {
        # 让失败用例出现在 GitHub Actions annotations 里（artifact 下载不稳定时也能排障）。
        foreach ($r in $failed) {
            $reason = if ($r.Detail) { $r.Detail } elseif ($r.Error) { $r.Error } else { 'failed' }
            $reason = (($reason -replace "`r?`n", ' ') -replace '::', ':')
            Write-Output ("::error title=E2E {0}::{1}" -f $r.Name, $reason)
        }
    }
    Write-Host ("结果: {0}/{1} 条用例失败" -f $failed.Count, $results.Count) -ForegroundColor Red
    exit 1
}
Write-Host ("结果: {0}/{0} 用例通过（白帧 + 标题守卫 + STATE 语义断言）" -f $results.Count) -ForegroundColor Green
exit 0
