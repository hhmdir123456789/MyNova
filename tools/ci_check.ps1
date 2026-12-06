# 本地 CI 预检：校验 .github/workflows/ci.yml 与 E2E 脚本，可顺带跑 build/test。
#
# 用法：
#   pwsh -File tools\ci_check.ps1                 # 只做静态检查（秒级）
#   pwsh -File tools\ci_check.ps1 -RunBuild       # 加 cargo build --workspace
#   pwsh -File tools\ci_check.ps1 -RunBuild -RunTests
#
# 这不是 GitHub Actions 的替代品：远端 runner 的 GUI 桌面行为只能在 CI 上验证。

param(
    [switch]$RunBuild,
    [switch]$RunTests
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$script:failed = 0

function Check([string]$name, [scriptblock]$body) {
    try {
        & $body
        Write-Host "  [PASS] $name"
    } catch {
        Write-Host "  [FAIL] $name : $($_.Exception.Message)"
        $script:failed = 1
    }
}

Write-Host '== CI 预检 =='
$remote = git -C $root remote -v 2>$null
if (-not $remote) {
    Write-Host '  [INFO] 没有 git remote：GitHub Actions 首跑无法在本地触发，本预检只覆盖本地部分'
} else {
    Write-Host ('  [INFO] remote: ' + (($remote | Select-Object -First 1)))
}
if (-not (Get-Command gh -ErrorAction SilentlyContinue)) {
    Write-Host '  [INFO] 没有 gh CLI：即使有 remote 也无法查询 Actions 运行结果'
}

Check 'ci.yml 可解析且 job 结构正确' {
    python -c @"
import yaml
with open(r'$root\.github\workflows\ci.yml', encoding='utf-8') as handle:
    workflow = yaml.safe_load(handle)
jobs = workflow['jobs']
assert 'test' in jobs and 'e2e-windows' in jobs, jobs
e2e = jobs['e2e-windows']
assert 'if' not in e2e, 'job-level if is invalid for runner context'
assert e2e.get('continue-on-error') is False, 'e2e-windows must be blocking'
assert e2e.get('timeout-minutes', 0) >= 20, 'missing timeout-minutes'
names = [step.get('name') or '' for step in e2e['steps']]
assert any('E2E' in name for name in names), names
assert any('artifact' in name.lower() or '上传' in name for name in names), names
"@
}

Check 'cases.ps1 带 BOM 且可解析' {
    $path = Join-Path $root 'tools\e2e\cases.ps1'
    $bytes = [System.IO.File]::ReadAllBytes($path)
    if (-not ($bytes[0] -eq 239 -and $bytes[1] -eq 187 -and $bytes[2] -eq 191)) {
        throw 'cases.ps1 缺 UTF-8 BOM（PowerShell 5.1 会按 ANSI 读坏中文）'
    }
    $errors = $null
    [System.Management.Automation.Language.Parser]::ParseFile($path, [ref]$null, [ref]$errors) | Out-Null
    if ($errors) { throw ("解析错误: " + $errors[0].Message) }
}

Check 'summarize.ps1 带 BOM 且可解析' {
    $path = Join-Path $root 'tools\e2e\summarize.ps1'
    $bytes = [System.IO.File]::ReadAllBytes($path)
    if (-not ($bytes[0] -eq 239 -and $bytes[1] -eq 187 -and $bytes[2] -eq 191)) {
        throw 'summarize.ps1 缺 UTF-8 BOM'
    }
    $errors = $null
    [System.Management.Automation.Language.Parser]::ParseFile($path, [ref]$null, [ref]$errors) | Out-Null
    if ($errors) { throw ("解析错误: " + $errors[0].Message) }
}

Check 'ci_first_run.ps1 带 BOM 且可解析' {
    $path = Join-Path $root 'tools\ci_first_run.ps1'
    $bytes = [System.IO.File]::ReadAllBytes($path)
    if (-not ($bytes[0] -eq 239 -and $bytes[1] -eq 187 -and $bytes[2] -eq 191)) {
        throw 'ci_first_run.ps1 缺 UTF-8 BOM'
    }
    $errors = $null
    [System.Management.Automation.Language.Parser]::ParseFile($path, [ref]$null, [ref]$errors) | Out-Null
    if ($errors) { throw ("解析错误: " + $errors[0].Message) }
}

Check 'ci.yml 含文档计数门禁' {
    $text = Get-Content -LiteralPath (Join-Path $root '.github\workflows\ci.yml') -Raw -Encoding UTF8
    if ($text -notmatch 'docs_check\.ps1') { throw 'CI 没有 docs_check 文档门禁步骤' }
}

Check 'ci.yml 的 E2E 日志路径与摘要步骤一致' {
    $text = Get-Content -LiteralPath (Join-Path $root '.github\workflows\ci.yml') -Raw -Encoding UTF8
    if ($text -notmatch 'docs/e2e/run\.log') { throw 'E2E 步骤没有把日志写到 docs/e2e/run.log' }
    if ($text -notmatch 'summarize\.ps1 -Log docs/e2e/run\.log') { throw '摘要步骤没有读取 docs/e2e/run.log' }
}

if ($RunBuild) {
    # 本机的 mynova-mcp.exe 被 DSH 的 MCP 服务占用，cargo build --workspace 无法替换它；
    # 用 cargo check（全 workspace 类型检查）+ 构建 mynova-app 覆盖本地必验部分。
    Check 'cargo check --workspace' {
        Push-Location $root
        try {
            cargo check --workspace
            if ($LASTEXITCODE -ne 0) { throw "cargo check 退出码 $LASTEXITCODE" }
        } finally {
            Pop-Location
        }
    }
    Check 'cargo build -p mynova-app' {
        Push-Location $root
        try {
            cargo build -p mynova-app
            if ($LASTEXITCODE -ne 0) { throw "cargo build 退出码 $LASTEXITCODE" }
        } finally {
            Pop-Location
        }
    }
}

if ($RunTests) {
    Check 'cargo test --workspace' {
        Push-Location $root
        try {
            cargo test --workspace
            if ($LASTEXITCODE -ne 0) { throw "cargo test 退出码 $LASTEXITCODE" }
        } finally {
            Pop-Location
        }
    }
}

if ($script:failed -ne 0) {
    Write-Host '== 预检失败 =='
    exit 1
}
Write-Host '== 预检通过 =='
