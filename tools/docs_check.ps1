# 文档计数单一来源：跑测试 + 数 E2E 用例，更新 README / STATE / docs/e2e 里的计数。
#
# 用法：
#   pwsh -File tools\docs_check.ps1            # 只打印（dry-run）
#   pwsh -File tools\docs_check.ps1 -Write     # 写回文档
#   pwsh -File tools\docs_check.ps1 -SkipTests # 不跑 cargo test（用于快速看差异）
#
# 说明：E2E 的“通过数/重试数”是运行时结果，不由本脚本生成（见 docs/e2e/RESULTS.md）。

param(
    [switch]$Write,
    [switch]$SkipTests,
    [switch]$FailOnChange
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$today = Get-Date -Format 'yyyy-MM-dd'

# ── 1. 测试数 ─────────────────────────────────────────────
$tests = $null
if (-not $SkipTests) {
    Write-Host '== cargo test --workspace =='
    # PowerShell 5.1 在 Stop 下会把原生 stderr 当终止错误；这里临时放宽。
    $previous = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    $output = & cargo test --workspace --manifest-path (Join-Path $root 'Cargo.toml') 2>&1
    $testExit = $LASTEXITCODE
    $ErrorActionPreference = $previous
    if ($testExit -ne 0) { throw "cargo test 退出码 $testExit" }
    $tests = 0
    foreach ($line in $output) {
        if ("$line" -match 'test result: ok\. (\d+) passed') { $tests += [int]$matches[1] }
    }
    if (-not $tests) { throw '没有从 cargo test 输出里解析到测试数' }
    Write-Host "  测试：$tests passed"
} else {
    $readme = Get-Content -LiteralPath (Join-Path $root 'README.md') -Raw -Encoding UTF8
    if ($readme -match 'cargo test --workspace\s+#\s+(\d+) passed') {
        $tests = [int]$matches[1]
        Write-Host "  测试（沿用 README）：$tests passed"
    }
}

# ── 2. E2E 用例数 ─────────────────────────────────────────
$casesPath = Join-Path $root 'tools\e2e\cases.ps1'
$casesText = Get-Content -LiteralPath $casesPath -Raw -Encoding UTF8
$allCases = [regex]::Matches($casesText, "Name\s*=\s*'([^']+)'").Count
$optIn = [regex]::Matches($casesText, 'OptIn\s*=\s*\$true').Count
$defaultCases = $allCases - $optIn
Write-Host "  E2E：总 $allCases（默认 $defaultCases + opt-in $optIn）"

# ── 3. 文件与替换规则 ─────────────────────────────────────
$changes = @()
function Plan([string]$file, [string]$pattern, [string]$replacement, [string]$label) {
    $path = Join-Path $root $file
    $text = Get-Content -LiteralPath $path -Raw -Encoding UTF8
    $regex = [regex]$pattern
    if (-not $regex.IsMatch($text)) {
        Write-Host "  [SKIP] $file : $label（没匹配到）"
        return
    }
    $updated = $regex.Replace($text, $replacement, 1)
    if ($updated -eq $text) { return }
    $script:changes += [pscustomobject]@{ File = $file; Pattern = $pattern; Replacement = $replacement; Label = $label }
    Write-Host "  [PLAN] $file : $label"
    if ($script:Write) {
        [System.IO.File]::WriteAllText($path, $updated, [System.Text.UTF8Encoding]::new($false))
    }
}
$script:Write = $Write
$script:changes = @()

if ($tests) {
    Plan 'README.md' 'cargo test --workspace\s+#\s+\d+ passed（[^）]*）' "cargo test --workspace        # $tests passed（$today）" 'README 快速命令'
    Plan 'README.md' '`cargo test --workspace` → \*\*\d+ passed, 0 failed\*\*（[^）]*）' "``cargo test --workspace`` → **$tests passed, 0 failed**（$today）" 'README 验收'
    Plan 'README.md' '测试基线：\d+ passed' "测试基线：$tests passed" 'README 基线'
    Plan 'docs\STATE.md' '测试：\*\*\d+ passed\*\*' "测试：**$tests passed**" 'STATE 测试数'
    Plan 'docs\e2e\README.md' '`cargo test --workspace` → \*\*\d+ passed / 22 套件\*\*' "``cargo test --workspace`` → **$tests passed / 22 套件**" 'docs/e2e 测试数'
}
Plan 'docs\e2e\README.md' '（\d+ 条默认 \+ 2 条 opt-in）' "（$defaultCases 条默认 + $optIn 条 opt-in）" 'docs/e2e 标题计数'
Plan 'docs\e2e\README.md' '# 默认全量 \d+ 条' "# 默认全量 $defaultCases 条" 'docs/e2e 运行命令'

# ── 4. 脚本 BOM / 语法自检 ────────────────────────────────
foreach ($name in @('cases.ps1', 'summarize.ps1', 'ci_check.ps1')) {
    $path = Join-Path $root "tools\e2e\$name"
    if (-not (Test-Path -LiteralPath $path)) { $path = Join-Path $root "tools\$name" }
    $bytes = [System.IO.File]::ReadAllBytes($path)
    if (-not ($bytes[0] -eq 239 -and $bytes[1] -eq 187 -and $bytes[2] -eq 191)) {
        throw "$name 缺 UTF-8 BOM"
    }
    $errors = $null
    [System.Management.Automation.Language.Parser]::ParseFile($path, [ref]$null, [ref]$errors) | Out-Null
    if ($errors) { throw "$name 解析错误：$($errors[0].Message)" }
    Write-Host "  [OK] $name BOM + 语法"
}

if ($changes.Count -eq 0) {
    Write-Host '== 文档已一致（0 处需要改） =='
} elseif ($Write) {
    Write-Host "== 已写入 $($changes.Count) 处 == 请 git diff 检查"
} else {
    Write-Host "== dry-run：$($changes.Count) 处待改（加 -Write 写入） =="
    if ($FailOnChange) {
        Write-Host '== -FailOnChange：计数不一致，退出 1 =='
        exit 1
    }
}
