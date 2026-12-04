# MyNova 窗口 E2E 用例。
#
# 依赖（已构建好，脚本不会重新编译主应用）：
#   target\debug\mynova-app.exe
#   tools\e2e\target\debug\e2e.exe
#
# 每条用例都会：Start-Process 启动 mynova-app（打开 README.md）
#   → 按 PID + 标题锁定窗口 → 把窗口摆到屏幕内 → 发按键 → 截图
#   → 校验 e2e 退出码 / PNG 是否生成 / 白帧比例
#   → 只杀掉本用例启动的进程。
#
# 用法：
#   pwsh -File tools\e2e\cases.ps1
#   pwsh -File tools\e2e\cases.ps1 -OutDir docs\e2e -SettleMs 800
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
    [string]$WindowRect = '0,0,1900,1000'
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

function Invoke-MyNovaCaseOnce {
    param(
        [Parameter(Mandatory = $true)][string]$Name,
        [string]$Keys = ''
    )

    $png = Join-Path $OutDir "$Name.png"
    $log = Join-Path $OutDir "$Name.log"
    $stdout = Join-Path $OutDir "$Name.stdout.log"
    foreach ($path in @($png, $log, $stdout)) {
        if (Test-Path -LiteralPath $path) { Remove-Item -LiteralPath $path -Force }
    }

    Write-Host "== 用例 $Name =="
    $proc = Start-Process -FilePath $AppExe -ArgumentList 'README.md' `
        -WorkingDirectory $Root -PassThru
    Write-Host "   启动 mynova-app pid=$($proc.Id)"

    $result = [pscustomobject]@{
        Name   = $Name
        Ok     = $false
        Path   = $png
        Bytes  = 0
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
            '--out', $png
        )
        if ($Keys) { $e2eArgs += @('--keys', $Keys) }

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

        # e2e 会打印 center_nonwhite，白帧时不会以 0 退出；这里再记一份便于审计。
        $ratioLine = @($errLines | Where-Object { $_ -match 'center_nonwhite=([0-9.]+)' }) |
            Select-Object -Last 1
        $ratio = ''
        if ($ratioLine -and ($ratioLine -match 'center_nonwhite=([0-9.]+)')) {
            $ratio = $Matches[1]
        }
        $result.Ok = $true
        $result.Bytes = $info.Length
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
        [string]$Keys = ''
    )
    $last = $null
    for ($attempt = 1; $attempt -le 2; $attempt++) {
        if ($attempt -gt 1) {
            Write-Host "   重试 $Name（第 $attempt 次）"
            Start-Sleep -Milliseconds 800
        }
        $last = Invoke-MyNovaCaseOnce -Name $Name -Keys $Keys
        if ($last.Ok) { return $last }
    }
    return $last
}

$results = @(
    # startup：打开 README.md。ESC 用于先关掉可能的“恢复最近备份”提示框。
    (Invoke-MyNovaCase -Name 'startup' -Keys 'ESC'),
    # menu：ESC 关恢复提示 → 先用命令面板关闭右侧面板 → Alt+E 打开“编辑”菜单。
    # 关闭右侧面板是必须的：当前构建把右侧 Content 面板画在下拉菜单之后，
    # 菜单栏右对齐在窗口最右侧，下拉会被面板整块盖住（见 docs/e2e/README.md）。
    (Invoke-MyNovaCase -Name 'menu' -Keys 'ESC,CTRL+SHIFT+P,toggle,ENTER,ALT+E'),
    # settings：ESC → Ctrl+Shift+P 命令面板 → 输入 settings → Enter 打开设置模态。
    (Invoke-MyNovaCase -Name 'settings' -Keys 'ESC,CTRL+SHIFT+P,settings,ENTER')
)

Write-Host ''
Write-Host '用例汇总:'
$results | Format-Table Name, Ok, Bytes, Detail, Error -AutoSize | Out-String | Write-Host
Write-Host "截图目录: $OutDir"

$failed = @($results | Where-Object { -not $_.Ok })
if ($failed.Count -gt 0) {
    Write-Host ("结果: {0} 条用例失败" -f $failed.Count) -ForegroundColor Red
    exit 1
}
Write-Host '结果: 3/3 用例产出通过白帧检查的截图（菜单下拉是否出现仍需看图确认）' -ForegroundColor Green
exit 0
