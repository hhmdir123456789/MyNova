# MyNova 崩溃恢复 E2E：自动验证三条恢复路径，并留下截图/日志/磁盘断言。
#
# 路径 1（自动备份）：用临时 crash.py 启动应用（MYNOVA_BACKUP_DIR 指向临时目录）
#   → 前台校验后用 SendKeys 输入一个字符 x → 等 >=3s（应用只在 render 里 poll
#   备份，所以再发一次 RIGHT 触发重绘，让 >=2s 的备份计时器落盘）→ 强杀进程
#   （模拟崩溃）→ 断言备份目录出现 .bak，且内容 = x/X + 原文件。
# 路径 2（恢复最近）：重启打开同一 crash.py → 启动时应出现「发现 N 个未保存备份」
#   模态（先截 recovery-prompt.png）→ e2e 发送 ENTER 恢复最近备份 → 截图
#   recovery-restore.png → 断言窗口标题含「恢复副本」（原路径已打开时的既定行为）
#   → 再截 recovery-copy.png。
# 路径 3（清空备份）：另起一个未修改的实例（避免恢复副本的 is_modified 在清空后
#   又被 2s 自动备份写回）→ ESC 关恢复模态 → Ctrl+Shift+P 打开命令面板 → 逐字符
#   输入 "clear backups" → ENTER 选命令 → ENTER 确认 → 截图 recovery-cleared.png
#   → 断言备份目录为空。
#
# 前台安全：SendKeys 前用 GetForegroundWindow 校验目标窗口；e2e 自身在每一步按键/
#   截图前也会 ensure_foreground。不匹配就中止该用例，避免按键落进别的应用。
#
# 共享桌面：同一台机器上可能有别的 E2E/人也在动键鼠。脚本先用锁文件
#   $env:TEMP\mynova-desktop-e2e.lock 串行化，并对每条路径做有限次重试；失败信息
#   里会如实写明「疑似按键干扰」。
#
# 依赖（已构建，脚本不重新编译主应用）：
#   target\debug\mynova-app.exe
#   tools\e2e\target\debug\e2e.exe
#
# 用法：
#   pwsh -File tools\e2e\recovery.ps1
#   powershell -NoProfile -ExecutionPolicy Bypass -File tools\e2e\recovery.ps1
#   powershell -NoProfile -ExecutionPolicy Bypass -File tools\e2e\recovery.ps1 -KeepTemp
[CmdletBinding()]
param(
    # 仓库根目录（默认从脚本位置推两层）
    [string]$Root = '',
    # 截图/日志输出目录
    [string]$OutDir = '',
    # 应用 exe（默认现有 debug 构建）
    [string]$AppExe = '',
    # e2e CLI
    [string]$E2eExe = '',
    # 等待窗口出现的最长时间
    [int]$WaitMs = 15000,
    # e2e 每次按键/截图前的稳定等待（首帧渲染约 2.7s）
    [int]$SettleMs = 3000,
    # 物理像素窗口矩形（与 cases.ps1 一致，避免右侧被裁）
    [string]$WindowRect = '0,0,1900,1000',
    # 每条路径最多尝试几次（共享桌面上的按键干扰用重试兜底）
    [int]$MaxAttempts = 3,
    # 等桌面 E2E 锁的最长秒数
    [int]$LockTimeoutSeconds = 120,
    # 跳过桌面 E2E 锁
    [switch]$NoLock,
    # 保留临时目录（默认跑完删除，截图/日志保留）
    [switch]$KeepTemp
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

foreach ($item in @(
        @('应用 exe', $AppExe),
        @('e2e CLI', $E2eExe)
    )) {
    if (-not (Test-Path -LiteralPath $item[1])) {
        throw "找不到$($item[0]): $($item[1])（不重新编译主应用，请先确认现有构建存在）"
    }
}
$OutDir = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($OutDir)
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null

# 关 IME：开着输入法时 SendKeys 的字母会被送进 IME，应用只收到 Process 事件。
$env:MYNOVA_IME = '0'
# SendKeys 属于 Windows Forms；显式加载，缺库时尽早报错而不是等到路径1。
Add-Type -AssemblyName System.Windows.Forms

# 清掉上一次运行留下的本脚本产物（避免旧截图被误当成这次的结果）。
foreach ($stale in @(
        'recovery-prompt.png', 'recovery-restore.png', 'recovery-copy.png', 'recovery-cleared.png',
        'recovery-prompt.log', 'recovery-restore.log', 'recovery-copy.log', 'recovery-cleared.log',
        'recovery-backup-key.log', 'recovery-summary.log'
    )) {
    $path = Join-Path $OutDir $stale
    if (Test-Path -LiteralPath $path) { Remove-Item -LiteralPath $path -Force -ErrorAction SilentlyContinue }
}
Get-ChildItem -LiteralPath $OutDir -Filter 'recovery-app-*.log' -File -ErrorAction SilentlyContinue |
    Remove-Item -Force -ErrorAction SilentlyContinue

# ── Win32 helper：找窗口 / 取标题 / 前台校验 ────────────────────────────────
if (-not ('MynovaRecoveryWin32' -as [type])) {
    Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
using System.Text;

public static class MynovaRecoveryWin32 {
    public delegate bool EnumWindowsProc(IntPtr hWnd, IntPtr lParam);

    [DllImport("user32.dll")] public static extern bool EnumWindows(EnumWindowsProc callback, IntPtr lParam);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr hWnd);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetWindowText(IntPtr hWnd, StringBuilder text, int maxCount);
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr hWnd, out uint processId);
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern bool BringWindowToTop(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr hWnd, int cmd);
    [DllImport("kernel32.dll")] public static extern uint GetCurrentThreadId();
    [DllImport("user32.dll")] public static extern bool AttachThreadInput(uint idAttach, uint idAttachTo, bool attach);

    public static string TitleOf(IntPtr hWnd) {
        StringBuilder sb = new StringBuilder(512);
        GetWindowText(hWnd, sb, sb.Capacity);
        return sb.ToString();
    }

    // 前台校验：只有 GetForegroundWindow() 确实是目标窗口才算通过。
    public static bool ForegroundIs(IntPtr hWnd) {
        return GetForegroundWindow() == hWnd;
    }

    // 找属于 processId 的第一个可见顶层窗口；titleContains 非空时要求标题包含它。
    public static IntPtr FindByPid(uint processId, string titleContains) {
        IntPtr found = IntPtr.Zero;
        EnumWindows(delegate(IntPtr hWnd, IntPtr lParam) {
            if (!IsWindowVisible(hWnd)) { return true; }
            uint windowPid;
            GetWindowThreadProcessId(hWnd, out windowPid);
            if (windowPid != processId) { return true; }
            StringBuilder sb = new StringBuilder(512);
            int len = GetWindowText(hWnd, sb, sb.Capacity);
            if (len <= 0) { return true; }
            if (titleContains != null && titleContains.Length > 0
                && sb.ToString().IndexOf(titleContains, StringComparison.Ordinal) < 0) { return true; }
            found = hWnd;
            return false;
        }, IntPtr.Zero);
        return found;
    }

    // 把窗口提到前台；AttachThreadInput 用于绕过 Windows 前台锁。
    public static bool Focus(IntPtr hWnd) {
        if (IsIconic(hWnd)) { ShowWindow(hWnd, 9); } // SW_RESTORE
        BringWindowToTop(hWnd);
        SetForegroundWindow(hWnd);
        if (GetForegroundWindow() == hWnd) { return true; }
        IntPtr foreground = GetForegroundWindow();
        uint foregroundPid;
        uint foregroundThread = foreground == IntPtr.Zero ? 0 : GetWindowThreadProcessId(foreground, out foregroundPid);
        uint currentThread = GetCurrentThreadId();
        bool attached = foregroundThread != 0 && foregroundThread != currentThread
            && AttachThreadInput(currentThread, foregroundThread, true);
        BringWindowToTop(hWnd);
        SetForegroundWindow(hWnd);
        if (attached) { AttachThreadInput(currentThread, foregroundThread, false); }
        return GetForegroundWindow() == hWnd;
    }
}
'@
}

$script:results = @()
$script:appPids = @()
$script:appRunIndex = 0

function Add-Result {
    param(
        [Parameter(Mandatory = $true)][string]$Name,
        [Parameter(Mandatory = $true)][bool]$Ok,
        [string]$Detail = ''
    )
    $script:results += [pscustomobject]@{ Name = $Name; Ok = $Ok; Detail = $Detail }
    $tag = if ($Ok) { 'PASS' } else { 'FAIL' }
    $color = if ($Ok) { 'Green' } else { 'Red' }
    Write-Host ("   [$tag] {0}" -f $Detail) -ForegroundColor $color
}

function Wait-MyNovaWindow {
    param(
        [Parameter(Mandatory = $true)][int]$ProcessId,
        [string]$TitleContains = 'MyNova',
        [int]$TimeoutMs = 15000
    )
    $deadline = (Get-Date).AddMilliseconds($TimeoutMs)
    while ((Get-Date) -lt $deadline) {
        $hwnd = [MynovaRecoveryWin32]::FindByPid([uint32]$ProcessId, $TitleContains)
        if ($hwnd -ne [IntPtr]::Zero) { return $hwnd }
        Start-Sleep -Milliseconds 120
    }
    return [IntPtr]::Zero
}

function Start-MyNovaApp {
    param([Parameter(Mandatory = $true)][string]$FileToOpen)
    $script:appRunIndex += 1
    $stdout = Join-Path $OutDir ("recovery-app-{0}.stdout.log" -f $script:appRunIndex)
    $stderr = Join-Path $OutDir ("recovery-app-{0}.stderr.log" -f $script:appRunIndex)
    foreach ($path in @($stdout, $stderr)) {
        if (Test-Path -LiteralPath $path) { Remove-Item -LiteralPath $path -Force }
    }
    # 两次运行必须用同一个路径字符串：备份键按原路径哈希，恢复时也按路径判断
    # 「原文件是否已打开」，字符串不一致会导致恢复副本判定失败。
    # 重定向 stdout/stderr：留下应用日志作为证据，也避免控制台窗口抢前台。
    $quoted = '"' + $FileToOpen + '"'
    $proc = Start-Process -FilePath $AppExe -ArgumentList $quoted `
        -WorkingDirectory $Root -PassThru `
        -RedirectStandardOutput $stdout -RedirectStandardError $stderr
    $script:appPids += $proc.Id
    return $proc
}

function Stop-MyNovaApp {
    param([int]$ProcessId)
    if ($ProcessId -le 0) { return }
    Stop-Process -Id $ProcessId -Force -ErrorAction SilentlyContinue
    Wait-Process -Id $ProcessId -Timeout 5 -ErrorAction SilentlyContinue
}

# 把窗口切到前台并校验；返回 GetForegroundWindow 是否确实是它。
function Focus-MyNovaWindow {
    param([Parameter(Mandatory = $true)][IntPtr]$Handle)
    for ($attempt = 0; $attempt -lt 40; $attempt++) {
        if ([MynovaRecoveryWin32]::ForegroundIs($Handle)) { return $true }
        [void][MynovaRecoveryWin32]::Focus($Handle)
        Start-Sleep -Milliseconds 50
    }
    return [MynovaRecoveryWin32]::ForegroundIs($Handle)
}

# 调 e2e CLI：合并 stdout/stderr 写到 <LogName>.log，返回退出码。
function Invoke-E2e {
    param(
        [Parameter(Mandatory = $true)][int]$ProcessId,
        [string]$Keys = '',
        [string]$Out = '',
        [Parameter(Mandatory = $true)][string]$LogName,
        [int]$Settle = 0
    )
    if ($Settle -le 0) { $Settle = $SettleMs }
    $logPath = Join-Path $OutDir "$LogName.log"
    $stdout = Join-Path $OutDir "$LogName.stdout.tmp"
    $stderr = Join-Path $OutDir "$LogName.stderr.tmp"
    foreach ($path in @($logPath, $stdout, $stderr)) {
        if (Test-Path -LiteralPath $path) { Remove-Item -LiteralPath $path -Force }
    }
    if ($Out -and (Test-Path -LiteralPath $Out)) { Remove-Item -LiteralPath $Out -Force }

    $e2eArgs = @(
        '--pid', [string]$ProcessId,
        '--wait-ms', [string]$WaitMs,
        '--settle-ms', [string]$Settle,
        '--window-rect', $WindowRect
    )
    if ($Keys) { $e2eArgs += @('--keys', $Keys) }
    if ($Out) { $e2eArgs += @('--out', $Out) }
    $quoted = foreach ($arg in $e2eArgs) {
        if ($arg -match '\s') { '"' + $arg + '"' } else { $arg }
    }
    $proc = Start-Process -FilePath $E2eExe -ArgumentList ($quoted -join ' ') `
        -Wait -PassThru -RedirectStandardOutput $stdout -RedirectStandardError $stderr

    $lines = @()
    if (Test-Path -LiteralPath $stdout) { $lines += @(Get-Content -LiteralPath $stdout -ErrorAction SilentlyContinue) }
    if (Test-Path -LiteralPath $stderr) { $lines += @(Get-Content -LiteralPath $stderr -ErrorAction SilentlyContinue) }
    if ($lines.Count -eq 0) { $lines = @('(e2e 无输出)') }
    $lines | Set-Content -LiteralPath $logPath -Encoding UTF8
    Remove-Item -LiteralPath $stdout, $stderr -Force -ErrorAction SilentlyContinue
    foreach ($line in $lines) { Write-Host "   e2e> $line" }
    return $proc.ExitCode
}

function Get-PngSize {
    param([string]$Path)
    if (Test-Path -LiteralPath $Path) { return (Get-Item -LiteralPath $Path).Length }
    return 0
}

function Clear-BackupDir {
    Get-ChildItem -LiteralPath $backupDir -Force -File -ErrorAction SilentlyContinue |
        Remove-Item -Force -ErrorAction SilentlyContinue
}

# ── 桌面 E2E 锁（串行化，避免别的自动化同时抢前台/按键串窗）─────────────────
$lockPath = Join-Path $env:TEMP 'mynova-desktop-e2e.lock'
$lockAcquired = $false
if (-not $NoLock) {
    $deadline = (Get-Date).AddSeconds($LockTimeoutSeconds)
    while ((Get-Date) -lt $deadline) {
        if (Test-Path -LiteralPath $lockPath) {
            # 超过 10 分钟的锁视为上次异常退出遗留。
            $age = (Get-Date) - (Get-Item -LiteralPath $lockPath).LastWriteTime
            if ($age.TotalMinutes -gt 10) {
                Remove-Item -LiteralPath $lockPath -Force -ErrorAction SilentlyContinue
            }
        }
        try {
            $handle = [System.IO.File]::Open($lockPath, [System.IO.FileMode]::CreateNew,
                [System.IO.FileAccess]::Write, [System.IO.FileShare]::None)
            $bytes = [System.Text.Encoding]::UTF8.GetBytes("recovery.ps1 pid=$PID at $(Get-Date -Format o)")
            $handle.Write($bytes, 0, $bytes.Length)
            $handle.Close()
            $lockAcquired = $true
            break
        }
        catch [System.IO.IOException] {
            Start-Sleep -Milliseconds 1000
        }
    }
    if ($lockAcquired) {
        Write-Host "桌面 E2E 锁: $lockPath（已获取）"
    }
    else {
        Write-Host "   [警告] 桌面 E2E 锁被占用超过 $LockTimeoutSeconds 秒，继续执行（失败会自动重试）" -ForegroundColor Yellow
    }
}

# ── 准备临时目录 / crash.py / 备份目录 ─────────────────────────────────────
$rand = -join (1..6 | ForEach-Object { '0123456789abcdef'[(Get-Random -Maximum 16)] })
$tempRoot = Join-Path $env:TEMP "mynova-recovery-$rand"
$backupDir = Join-Path $tempRoot 'backup'
New-Item -ItemType Directory -Force -Path $backupDir | Out-Null
$crashPy = Join-Path $tempRoot 'crash.py'
$crashSource = "# MyNova crash-recovery E2E fixture`ndef crash_demo():`n    return 0`n"
[System.IO.File]::WriteAllText($crashPy, $crashSource, (New-Object System.Text.UTF8Encoding($false)))
$env:MYNOVA_BACKUP_DIR = $backupDir

Write-Host "仓库根目录: $Root"
Write-Host "临时目录:   $tempRoot"
Write-Host "备份目录:   $backupDir（MYNOVA_BACKUP_DIR）"
Write-Host "截图目录:   $OutDir"

# ── 路径 1：崩溃前自动备份 ─────────────────────────────────────────────────
function Invoke-Path1Attempt {
    param([int]$Index)
    $proc = $null
    try {
        Clear-BackupDir
        $proc = Start-MyNovaApp -FileToOpen $crashPy
        Write-Host "   [尝试 $Index] 启动 mynova-app pid=$($proc.Id)，打开 crash.py"
        $hwnd = Wait-MyNovaWindow -ProcessId $proc.Id -TitleContains 'MyNova' -TimeoutMs $WaitMs
        if ($hwnd -eq [IntPtr]::Zero) {
            if ($proc.HasExited) { throw "应用在 $WaitMs ms 内退出（exit=$($proc.ExitCode)）" }
            throw "$WaitMs ms 内找不到 MyNova 窗口（pid=$($proc.Id)）"
        }
        # 等首帧渲染 + 文件打开完成。
        Start-Sleep -Milliseconds 2500
        $title = [MynovaRecoveryWin32]::TitleOf($hwnd)
        Write-Host "   窗口标题: $title"
        if ($title -notlike '*crash.py*') { throw "崩溃前窗口标题不含 crash.py：$title" }

        # 前台校验（SendKeys 发给前台窗口）：不匹配就中止本条用例。
        if (-not (Focus-MyNovaWindow -Handle $hwnd)) {
            throw '前台校验失败：无法把 MyNova 窗口切到前台，拒绝发送 SendKeys'
        }
        if (-not [MynovaRecoveryWin32]::ForegroundIs($hwnd)) {
            throw '前台校验失败：GetForegroundWindow 不是 MyNova 窗口，拒绝发送 SendKeys'
        }
        [System.Windows.Forms.SendKeys]::SendWait('x')
        Write-Host '   已 SendKeys 输入 x（前台已校验）'
        # 满足「等待 >=3 秒让自动备份落盘」。
        Start-Sleep -Milliseconds 3500

        # 应用只在 render() 里 poll_backup（gui.rs: render -> poll_lsp -> poll_backup），
        # 闲置时不重绘；发一个不修改文本的 RIGHT 触发一次重绘，确保 >=2s 的备份
        # 计时器有机会执行。
        $code = Invoke-E2e -ProcessId $proc.Id -Keys 'RIGHT' -LogName 'recovery-backup-key'
        if ($code -ne 0) { throw "e2e 触发重绘失败（退出码 $code）" }

        $deadline = (Get-Date).AddMilliseconds(8000)
        $baks = @()
        do {
            $baks = @(Get-ChildItem -LiteralPath $backupDir -Filter '*.bak' -File -ErrorAction SilentlyContinue)
            if ($baks.Count -gt 0) { break }
            Start-Sleep -Milliseconds 200
        } while ((Get-Date) -lt $deadline)
        if ($baks.Count -lt 1) { throw "备份目录没有出现 .bak（自动备份未落盘）: $backupDir" }

        $original = [System.IO.File]::ReadAllText($crashPy)
        $first = $baks | Sort-Object LastWriteTime -Descending | Select-Object -First 1
        $actual = [System.IO.File]::ReadAllText($first.FullName)
        # SendKeys/SendInput 在当前 winit 构建下到应用侧会变成大写 Character（X），
        # 所以首字符接受 x 或 X，其余必须与原文件逐字符一致（cursor 在 0）。
        $head = if ($actual.Length -gt 0) { $actual.Substring(0, 1) } else { '' }
        if ($actual.Length -ne $original.Length + 1 -or $head -notin @('x', 'X') -or $actual.Substring(1) -cne $original) {
            throw "备份内容不符：期望 x/X + 原文（$($original.Length + 1) 字符），实际 $($actual.Length) 字符，首字符 '$head'（疑似其他自动化/用户按键进入了测试窗口）"
        }
        $metas = @(Get-ChildItem -LiteralPath $backupDir -Filter '*.meta.json' -File -ErrorAction SilentlyContinue)
        $keepNames = @($first.Name) + @($metas | ForEach-Object { $_.Name })
        Write-Host "   .bak: $($first.Name)（$($first.Length) B），meta: $($metas.Count) 个"

        # 模拟崩溃：强杀，不走正常退出（正常退出会 save_session）。
        Stop-MyNovaApp -ProcessId $proc.Id
        $proc = $null
        return [pscustomobject]@{
            Ok       = $true
            Detail   = "backup\$($first.Name) $($first.Length) B，内容=x/X+原文（$($actual.Length) 字符），meta=$($metas.Count)；强杀 pid 模拟崩溃"
            KeepNames = $keepNames
        }
    }
    catch {
        if ($proc) { Stop-MyNovaApp -ProcessId $proc.Id }
        return [pscustomobject]@{ Ok = $false; Detail = $_.Exception.Message; KeepNames = @() }
    }
}

# ── 路径 2：启动恢复最近备份 ───────────────────────────────────────────────
function Invoke-Path2Attempt {
    param([int]$Index, [string[]]$KeepNames)
    $proc = $null
    try {
        # 清掉上一次尝试里恢复副本产生的多余备份，只保留路径1的 .bak/.meta。
        Get-ChildItem -LiteralPath $backupDir -Force -File -ErrorAction SilentlyContinue |
            Where-Object { $KeepNames -notcontains $_.Name } |
            Remove-Item -Force -ErrorAction SilentlyContinue
        $proc = Start-MyNovaApp -FileToOpen $crashPy
        Write-Host "   [尝试 $Index] 重启 mynova-app pid=$($proc.Id)，打开同一 crash.py"
        $hwnd = Wait-MyNovaWindow -ProcessId $proc.Id -TitleContains 'MyNova' -TimeoutMs $WaitMs
        if ($hwnd -eq [IntPtr]::Zero) {
            if ($proc.HasExited) { throw "应用在 $WaitMs ms 内退出（exit=$($proc.ExitCode)）" }
            throw "$WaitMs ms 内找不到 MyNova 窗口（pid=$($proc.Id)）"
        }
        Start-Sleep -Milliseconds 2500
        Write-Host "   恢复前标题: $([MynovaRecoveryWin32]::TitleOf($hwnd))"

        # 恢复模态截图（视觉证据）；模态是否真的处理了 ENTER 由下面的标题断言证明。
        $code = Invoke-E2e -ProcessId $proc.Id `
            -Out (Join-Path $OutDir 'recovery-prompt.png') -LogName 'recovery-prompt'
        if ($code -ne 0) { throw "恢复模态截图失败（e2e 退出码 $code）" }

        $code = Invoke-E2e -ProcessId $proc.Id -Keys 'ENTER' `
            -Out (Join-Path $OutDir 'recovery-restore.png') -LogName 'recovery-restore'
        if ($code -ne 0) { throw "ENTER 恢复失败（e2e 退出码 $code）" }
        Start-Sleep -Milliseconds 500

        $titleAfter = [MynovaRecoveryWin32]::TitleOf($hwnd)
        Write-Host "   恢复后标题: $titleAfter"
        if ($titleAfter -notlike '*恢复副本*') {
            throw "恢复后标题不含「恢复副本」：$titleAfter（说明 ENTER 没进恢复路径，或按键被干扰）"
        }

        $code = Invoke-E2e -ProcessId $proc.Id `
            -Out (Join-Path $OutDir 'recovery-copy.png') -LogName 'recovery-copy'
        if ($code -ne 0) { throw "恢复副本截图失败（e2e 退出码 $code）" }

        $restorePng = Get-PngSize (Join-Path $OutDir 'recovery-restore.png')
        $copyPng = Get-PngSize (Join-Path $OutDir 'recovery-copy.png')
        Stop-MyNovaApp -ProcessId $proc.Id
        $proc = $null
        return [pscustomobject]@{
            Ok     = $true
            Detail = "标题 '$titleAfter'（含「恢复副本」）；recovery-restore.png=$restorePng B，recovery-copy.png=$copyPng B"
        }
    }
    catch {
        if ($proc) { Stop-MyNovaApp -ProcessId $proc.Id }
        return [pscustomobject]@{ Ok = $false; Detail = $_.Exception.Message }
    }
}

# ── 路径 3：命令面板清空备份 ───────────────────────────────────────────────
function Invoke-Path3Attempt {
    param([int]$Index)
    $proc = $null
    try {
        $before = @(Get-ChildItem -LiteralPath $backupDir -Force -File -ErrorAction SilentlyContinue)
        if ($before.Count -lt 1) { throw "清空前备份目录已空，无法验证清除: $backupDir" }
        Write-Host "   [尝试 $Index] 清空前备份文件: $($before.Count) 个"

        $proc = Start-MyNovaApp -FileToOpen $crashPy
        Write-Host "   再次启动 mynova-app pid=$($proc.Id)（未修改，清空后不会被自动备份写回）"
        $hwnd = Wait-MyNovaWindow -ProcessId $proc.Id -TitleContains 'MyNova' -TimeoutMs $WaitMs
        if ($hwnd -eq [IntPtr]::Zero) {
            if ($proc.HasExited) { throw "应用在 $WaitMs ms 内退出（exit=$($proc.ExitCode)）" }
            throw "$WaitMs ms 内找不到 MyNova 窗口（pid=$($proc.Id)）"
        }
        Start-Sleep -Milliseconds 2500
        Write-Host "   窗口标题: $([MynovaRecoveryWin32]::TitleOf($hwnd))"

        # ESC 关恢复模态 → Ctrl+Shift+P → 逐字符输入 clear backups → ENTER 选命令
        # → ENTER 确认删除（clear_backup_confirm 模态）。
        $keys = 'ESC,CTRL+SHIFT+P,c,l,e,a,r,SPACE,b,a,c,k,u,p,s,ENTER,ENTER'
        $code = Invoke-E2e -ProcessId $proc.Id -Keys $keys `
            -Out (Join-Path $OutDir 'recovery-cleared.png') -LogName 'recovery-cleared'
        if ($code -ne 0) { throw "清空备份用例失败（e2e 退出码 $code）" }
        Start-Sleep -Milliseconds 500

        $left = @(Get-ChildItem -LiteralPath $backupDir -Force -File -ErrorAction SilentlyContinue)
        if ($left.Count -ne 0) {
            $names = ($left | ForEach-Object { $_.Name }) -join ', '
            throw "清空后备份目录仍有 $($left.Count) 个文件: $names（命令面板按键可能被干扰）"
        }
        $png = Get-PngSize (Join-Path $OutDir 'recovery-cleared.png')
        Stop-MyNovaApp -ProcessId $proc.Id
        $proc = $null
        return [pscustomobject]@{
            Ok     = $true
            Detail = "清空前 $($before.Count) 个文件 → 清空后 0；recovery-cleared.png=$png B"
        }
    }
    catch {
        if ($proc) { Stop-MyNovaApp -ProcessId $proc.Id }
        return [pscustomobject]@{ Ok = $false; Detail = $_.Exception.Message }
    }
}

# ── 跑三条路径（各带重试）──────────────────────────────────────────────────
Write-Host ''
Write-Host '== 路径 1/3：崩溃前自动备份（.bak 落盘）=='
$path1Ok = $false
$path1Detail = ''
$keepNames = @()
for ($attempt = 1; $attempt -le $MaxAttempts; $attempt++) {
    $result = Invoke-Path1Attempt -Index $attempt
    if ($result.Ok) {
        $path1Ok = $true
        $keepNames = $result.KeepNames
        $path1Detail = $result.Detail
        if ($attempt -gt 1) { $path1Detail += "（第 $attempt 次尝试）" }
        break
    }
    $path1Detail = $result.Detail
    if ($attempt -lt $MaxAttempts) {
        Write-Host "   [重试] 第 $attempt 次失败: $($result.Detail)" -ForegroundColor Yellow
        Start-Sleep -Milliseconds 1200
    }
}
Add-Result '路径1 崩溃前自动备份' $path1Ok $path1Detail

Write-Host ''
Write-Host '== 路径 2/3：启动恢复最近备份（恢复模态 → ENTER → 恢复副本）=='
$path2Ok = $false
$path2Detail = ''
if (-not $path1Ok) {
    $path2Detail = '前置失败：没有路径1产生的 .bak，无法验证恢复'
}
else {
    for ($attempt = 1; $attempt -le $MaxAttempts; $attempt++) {
        $result = Invoke-Path2Attempt -Index $attempt -KeepNames $keepNames
        if ($result.Ok) {
            $path2Ok = $true
            $path2Detail = $result.Detail
            if ($attempt -gt 1) { $path2Detail += "（第 $attempt 次尝试）" }
            break
        }
        $path2Detail = $result.Detail
        if ($attempt -lt $MaxAttempts) {
            Write-Host "   [重试] 第 $attempt 次失败: $($result.Detail)" -ForegroundColor Yellow
            Start-Sleep -Milliseconds 1200
        }
    }
}
Add-Result '路径2 恢复最近备份' $path2Ok $path2Detail

Write-Host ''
Write-Host '== 路径 3/3：命令面板清空备份（clear backups）=='
$path3Ok = $false
$path3Detail = ''
for ($attempt = 1; $attempt -le $MaxAttempts; $attempt++) {
    $result = Invoke-Path3Attempt -Index $attempt
    if ($result.Ok) {
        $path3Ok = $true
        $path3Detail = $result.Detail
        if ($attempt -gt 1) { $path3Detail += "（第 $attempt 次尝试）" }
        break
    }
    $path3Detail = $result.Detail
    if ($attempt -lt $MaxAttempts) {
        Write-Host "   [重试] 第 $attempt 次失败: $($result.Detail)" -ForegroundColor Yellow
        Start-Sleep -Milliseconds 1200
    }
}
Add-Result '路径3 清空备份' $path3Ok $path3Detail

# ── 清理：只杀本脚本启动的进程；默认删临时目录（保留截图/日志） ─────────────
foreach ($processId in @($script:appPids)) {
    Stop-MyNovaApp -ProcessId $processId
}

$tempKept = $false
if ($KeepTemp) {
    $tempKept = $true
}
elseif (Test-Path -LiteralPath $tempRoot) {
    Remove-Item -LiteralPath $tempRoot -Recurse -Force -ErrorAction SilentlyContinue
    $tempKept = Test-Path -LiteralPath $tempRoot
}

if ($lockAcquired -and (Test-Path -LiteralPath $lockPath)) {
    Remove-Item -LiteralPath $lockPath -Force -ErrorAction SilentlyContinue
}

# ── 汇总 ───────────────────────────────────────────────────────────────────
Write-Host ''
Write-Host '崩溃恢复 E2E 汇总:'
$script:results | Format-Table Name, Ok, Detail -AutoSize | Out-String | Write-Host

$artifacts = @()
foreach ($name in @('recovery-prompt.png', 'recovery-restore.png', 'recovery-copy.png', 'recovery-cleared.png')) {
    $path = Join-Path $OutDir $name
    if (Test-Path -LiteralPath $path) {
        $artifacts += ('{0} = {1} B' -f $name, (Get-Item -LiteralPath $path).Length)
    }
    else {
        $artifacts += ('{0} = (缺失)' -f $name)
    }
}
Write-Host '产物:'
$artifacts | ForEach-Object { Write-Host "  $_" }
Write-Host "临时目录: $tempRoot（$(if ($tempKept) { '保留' } else { '已删除' })）"

$failed = @($script:results | Where-Object { -not $_.Ok })
$summary = @()
$summary += ('时间: {0}' -f (Get-Date -Format 'yyyy-MM-dd HH:mm:ss'))
$summary += "仓库: $Root"
$summary += "临时目录: $tempRoot（$(if ($tempKept) { '保留' } else { '已删除' })）"
$summary += "备份目录: $backupDir"
$summary += ''
foreach ($result in $script:results) {
    $tag = if ($result.Ok) { 'PASS' } else { 'FAIL' }
    $summary += ('[{0}] {1}: {2}' -f $tag, $result.Name, $result.Detail)
}
$summary += ''
$summary += '截图:'
$summary += $artifacts
$summary += ''
$summary += ('结果: {0}/{1} 条路径通过' -f ($script:results.Count - $failed.Count), $script:results.Count)
$summary | Set-Content -LiteralPath (Join-Path $OutDir 'recovery-summary.log') -Encoding UTF8

if ($failed.Count -gt 0) {
    Write-Host ("结果: {0}/{1} 条路径通过（失败 {2} 条）" -f ($script:results.Count - $failed.Count), $script:results.Count, $failed.Count) -ForegroundColor Red
    exit 1
}
Write-Host ("结果: {0}/{1} 条路径通过" -f $script:results.Count, $script:results.Count) -ForegroundColor Green
exit 0
