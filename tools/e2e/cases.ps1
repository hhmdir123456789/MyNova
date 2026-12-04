# MyNova 窗口 E2E 冒烟用例（6 类：startup / menu / settings / find / terminal / panel）。
#
# 依赖（已构建好，脚本不会重新编译主应用）：
#   target\debug\mynova-app.exe
#   tools\e2e\target\debug\e2e.exe
#
# 每条用例都会：Start-Process 启动 mynova-app（打开 README.md）
#   → 按 PID + 标题锁定窗口 → 把窗口摆到屏幕内 → 发按键/点击 → 截图
#   → 校验 e2e 退出码 / PNG 是否生成 / 白帧比例 / 标题未被改成 "*"（按键漏进正文）
#   → 只杀掉本用例启动的进程。
#
# 桌面互斥：本脚本会在 %TEMP%\mynova-desktop-e2e.lock 上拿锁再跑 GUI 用例，
# 避免和其它子代理/用户的自动化同时抢前台导致按键串窗。锁内容为 pid/时间戳/用例名；
# 其它脚本可复用同一路径同一格式（见 docs/e2e/README.md「桌面互斥」）。
#
# 用法：
#   pwsh -File tools\e2e\cases.ps1
#   pwsh -File tools\e2e\cases.ps1 -OutDir docs\e2e -SettleMs 800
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
    [switch]$NoLock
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

$title = 'README.md - MyNova 编辑器'

# 自动化时关掉 IME：Windows 开着输入法时按键会被送进 IME，
# 应用只会收到 Named(Process)，Alt+E / 字母都不可靠。
$env:MYNOVA_IME = '0'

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

function Invoke-MyNovaCaseOnce {
    param(
        [Parameter(Mandatory = $true)][string]$Name,
        [string]$Keys = '',
        [string]$Click = '',
        [int]$PostMs = 0,
        [string]$Expect = ''
    )

    $png = Join-Path $OutDir "$Name.png"
    $log = Join-Path $OutDir "$Name.log"
    $stdout = Join-Path $OutDir "$Name.stdout.log"
    foreach ($path in @($png, $log, $stdout)) {
        if (Test-Path -LiteralPath $path) { Remove-Item -LiteralPath $path -Force }
    }

    Write-Host "== 用例 $Name =="
    if ($Expect) { Write-Host "   期望: $Expect" }
    $proc = Start-Process -FilePath $AppExe -ArgumentList 'README.md' `
        -WorkingDirectory $Root -PassThru
    Write-Host "   启动 mynova-app pid=$($proc.Id)"

    $result = [pscustomobject]@{
        Name   = $Name
        Ok     = $false
        Path   = $png
        Bytes  = 0
        Ratio  = ''
        Detail = ''
        Error  = ''
    }
    try {
        $e2eArgs = @(
            '--pid', [string]$proc.Id,
            '--title', $title,
            '--wait-ms', [string]$WaitMs,
            '--settle-ms', [string]$SettleMs,
            '--window-rect', $WindowRect,
            '--key-delay-ms', [string]$KeyDelayMs,
            '--out', $png
        )
        if ($Keys) { $e2eArgs += @('--keys', $Keys) }
        if ($Click) { $e2eArgs += @('--click', $Click) }
        if ($PostMs -gt 0) { $e2eArgs += @('--post-keys-ms', [string]$PostMs) }

        # 用 Start-Process 重定向，避免 PowerShell 5.1 把原生 stderr 当成
        # terminating error（$ErrorActionPreference=Stop 时 2>&1 会提前抛异常）。
        $quoted = foreach ($arg in $e2eArgs) {
            if ($arg -match '\s') { '"' + $arg.Replace('"', '\"') + '"' } else { $arg }
        }
        $e2eProc = Start-Process -FilePath $E2eExe -ArgumentList ($quoted -join ' ') `
            -Wait -PassThru -RedirectStandardOutput $stdout -RedirectStandardError $log
        $code = $e2eProc.ExitCode
        $outLines = @(Get-Content -LiteralPath $stdout -ErrorAction SilentlyContinue)
        $errLines = @(Get-Content -LiteralPath $log -ErrorAction SilentlyContinue)
        foreach ($line in (@($outLines) + @($errLines))) { Write-Host "   e2e> $line" }
        (@($outLines) + @($errLines)) | Set-Content -LiteralPath $log -Encoding UTF8
        Remove-Item -LiteralPath $stdout -Force -ErrorAction SilentlyContinue

        if ($code -ne 0) {
            throw "e2e 退出码 $code（窗口/按键/白帧检查失败）"
        }
        if (-not (Test-Path -LiteralPath $png)) {
            throw "截图未生成: $png"
        }
        $info = Get-Item -LiteralPath $png
        if ($info.Length -lt 10000) {
            throw "截图过小（疑似白帧/未绘制）: $($info.Length) bytes"
        }

        # 标题校验：按键若漏进正文，MyNova 会给标题加 "*"。
        # 本脚本所有用例的按键都应落在命令面板 / 查找栏 / 终端里，正文不应被改。
        Start-Sleep -Milliseconds 200
        $winProc = Get-Process -Id $proc.Id -ErrorAction SilentlyContinue
        if ($winProc) {
            $winProc.Refresh()
            if ($winProc.MainWindowTitle -match '^\*') {
                throw "编辑器标题出现 '*'（$($winProc.MainWindowTitle)）：按键进了正文，目标 UI（命令面板/查找栏/终端）没有打开或按键串窗"
            }
        }

        # e2e 会打印 center_nonwhite，白帧时不会以 0 退出；这里再记一份便于审计。
        $ratioLine = @($errLines | Where-Object { $_ -match 'center_nonwhite=([0-9.]+)' }) |
            Select-Object -Last 1
        $ratio = ''
        if ($ratioLine -and ($ratioLine -match 'center_nonwhite=([0-9.]+)')) {
            $ratio = $Matches[1]
        }
        $result.Ok = $true
        $result.Bytes = $info.Length
        $result.Ratio = $ratio
        $result.Detail = "center_nonwhite=$ratio"
        Write-Host ("   [PASS] {0} bytes, {1}" -f $info.Length, $result.Detail)
    }
    catch {
        $result.Error = $_.Exception.Message
        Write-Host "   [FAIL] $($result.Error)"
    }
    finally {
        Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue
        Start-Sleep -Milliseconds 400
    }
    return $result
}

# 有并发 GUI 活动（别的 Agent/用户在用桌面）时前台可能被抢走，重试一次。
function Invoke-MyNovaCase {
    param(
        [Parameter(Mandatory = $true)][string]$Name,
        [string]$Keys = '',
        [string]$Click = '',
        [int]$PostMs = 0,
        [string]$Expect = ''
    )
    $last = $null
    for ($attempt = 1; $attempt -le 2; $attempt++) {
        if ($attempt -gt 1) {
            Write-Host "   重试 $Name（第 $attempt 次）"
            Start-Sleep -Milliseconds 800
        }
        $last = Invoke-MyNovaCaseOnce -Name $Name -Keys $Keys -Click $Click -PostMs $PostMs -Expect $Expect
        if ($last.Ok) { return $last }
    }
    return $last
}

$cases = @(
    @{
        Name   = 'startup'
        Keys   = 'ESC'
        Click  = ''
        PostMs = 0
        Expect = 'README 正文 + 标签栏 + 菜单栏（右侧 Content 面板可见）'
    },
    @{
        Name   = 'menu'
        Keys   = 'ESC,CTRL+SHIFT+P,toggle,ENTER,ALT+E'
        Click  = ''
        PostMs = 600
        Expect = '右上角「编辑」下拉（撤销/重做/…）；状态栏「已隐藏右侧面板」'
    },
    @{
        Name   = 'settings'
        Keys   = 'ESC,CTRL+SHIFT+P,settings,ENTER'
        Click  = ''
        PostMs = 600
        Expect = '居中「设置」模态：主题、保存时格式化、切换主题/格式化保存/关闭'
    },
    @{
        # CAPS LOCK 会影响 e2e 打出的字母大小写（winit 收到 Character("M")），
        # 所以先用 ALT+C 关掉「区分大小写」，查询串大小写都不影响命中。
        # 文件 15121 字符 > 2000，输入后查找被防抖 120ms 挂起；
        # 应用在 ControlFlow::Wait 下不会自己再重绘，点一下正文触发重绘才会跑搜索
        # （这是现有 exe 的行为，见 docs/e2e/README.md）。
        Name   = 'find'
        Keys   = 'ESC,CTRL+F,ALT+C,mynova'
        Click  = '700,600'
        PostMs = 900
        Expect = '顶部查找栏「查找: MYNOVA  1/N」 + 正文黄色命中高亮'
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
        # 命令面板别名 「toggle right panel」 -> 「切换右侧面板」。
        # 注意 e2e 的词形 token 会被当成具名键（right = 方向键 Right），
        # 所以 right 必须拆成 r,i,g,h,t 逐字符输入。
        Name   = 'panel'
        Keys   = 'ESC,CTRL+SHIFT+P,toggle,SPACE,r,i,g,h,t,SPACE,p,a,n,e,l,ENTER'
        Click  = ''
        PostMs = 900
        Expect = '右侧面板收起为图标栏；状态栏「已隐藏右侧面板」'
    }
)

$lockHeld = $false
$results = @()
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

    foreach ($case in $cases) {
        $results += Invoke-MyNovaCase -Name $case.Name -Keys $case.Keys -Click $case.Click `
            -PostMs $case.PostMs -Expect $case.Expect
    }
}
finally {
    if ($lockHeld) { Remove-DesktopLock }
}

Write-Host ''
Write-Host '用例汇总:'
$results | Format-Table Name, Ok, Bytes, Ratio, Error -AutoSize | Out-String | Write-Host
Write-Host '截图:'
foreach ($r in $results) {
    $state = if ($r.Ok) { 'PASS' } else { 'FAIL' }
    Write-Host ("  [{0}] {1}  {2}  {3} bytes" -f $state, $r.Name, $r.Path, $r.Bytes)
}
Write-Host "截图目录: $OutDir"

$failed = @($results | Where-Object { -not $_.Ok })
if ($failed.Count -gt 0) {
    Write-Host ("结果: {0}/{1} 条用例失败" -f $failed.Count, $results.Count) -ForegroundColor Red
    exit 1
}
Write-Host ("结果: {0}/{0} 用例产出通过白帧检查的截图（具体画面见 docs/e2e/README.md 的「期望画面」）" -f $results.Count) -ForegroundColor Green
exit 0
