# 从 cases.ps1 的日志生成 E2E 结果摘要（docs/e2e/RESULTS.md）。
#
# 用法：
#   pwsh -File tools\e2e\summarize.ps1 -Log <cases 输出日志> [-Out docs\e2e\RESULTS.md]
#
# 设计目标：结果表由脚本生成，**不再手写**（以前每跑一轮就重写字节数/时间，纯 churn）。

param(
    [Parameter(Mandatory = $true)][string]$Log,
    [string]$Out = ''
)

$ErrorActionPreference = 'Stop'

if (-not (Test-Path -LiteralPath $Log)) {
    throw "找不到日志: $Log"
}
$logPath = (Resolve-Path -LiteralPath $Log).Path
$lines = Get-Content -LiteralPath $logPath -Encoding UTF8

$results = [System.Collections.Generic.List[object]]::new()
$current = ''
$currentBytes = 0
$currentDetail = ''
$currentOk = ''

function Flush-Result {
    param($results, [ref]$name, [ref]$ok, [ref]$bytes, [ref]$detail)
    if ([string]::IsNullOrWhiteSpace($name.Value)) { return }
    $results.Add([pscustomobject]@{
        Name   = $name.Value
        Ok     = $ok.Value
        Bytes  = $bytes.Value
        Detail = $detail.Value
    })
    $name.Value = ''
    $ok.Value = ''
    $bytes.Value = 0
    $detail.Value = ''
}

foreach ($line in $lines) {
    if ($line -match '^== 用例 (\S+) ==') {
        Flush-Result -results $results -name ([ref]$current) -ok ([ref]$currentOk) -bytes ([ref]$currentBytes) -detail ([ref]$currentDetail)
        $current = $matches[1]
        continue
    }
    if ($current -and $line -match '\[(PASS|FAIL)\]\s+([\d,]+) bytes,\s*(.*)$') {
        $currentOk = $matches[1]
        $currentBytes = [int]($matches[2] -replace ',', '')
        $currentDetail = $matches[3].Trim()
        continue
    }
    if ($current -and -not $currentOk -and $line -match '\[FAIL\]\s+(.+)$') {
        $currentOk = 'FAIL'
        $currentDetail = $matches[1].Trim()
    }
}
Flush-Result -results $results -name ([ref]$current) -ok ([ref]$currentOk) -bytes ([ref]$currentBytes) -detail ([ref]$currentDetail)

if ($results.Count -eq 0) {
    throw "日志里没有解析到用例结果: $logPath"
}

# 重试会产生同名多条：保留最后一次结果，避免 27/28 这种重复计数。
$unique = [ordered]@{}
foreach ($item in $results) {
    $unique[$item.Name] = $item
}
$results = @($unique.Values)
$passed = @($results | Where-Object { $_.Ok -eq 'PASS' }).Count
$total = $results.Count
$stamp = (Get-Item -LiteralPath $logPath).LastWriteTime.ToString('yyyy-MM-dd HH:mm')

$builder = [System.Text.StringBuilder]::new()
[void]$builder.AppendLine('# E2E 结果（自动生成）')
[void]$builder.AppendLine()
[void]$builder.AppendLine("- 日志：``$(Split-Path -Leaf $logPath)``")
[void]$builder.AppendLine("- 时间：$stamp")
[void]$builder.AppendLine("- 结果：**$passed/$total 通过**")
[void]$builder.AppendLine()
[void]$builder.AppendLine('| 用例 | 结果 | 字节 | 断言 / 错误 |')
[void]$builder.AppendLine('|---|---|---|---|')
foreach ($result in $results) {
    $detail = ($result.Detail -replace '\|', '\|')
    [void]$builder.AppendLine("| ``$($result.Name)`` | $($result.Ok) | $($result.Bytes) | $detail |")
}

$text = $builder.ToString().TrimEnd() + "`n"
if ($Out) {
    $parent = Split-Path -Parent $Out
    if ($parent -and -not (Test-Path -LiteralPath $parent)) {
        New-Item -ItemType Directory -Force -Path $parent | Out-Null
    }
    Set-Content -LiteralPath $Out -Value $text -Encoding UTF8 -NoNewline
    Write-Host "已写入 $Out（$passed/$total 通过）"
} else {
    Write-Output $text
}
