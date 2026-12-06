#!/usr/bin/env pwsh
# CI 首跑助手：本地预检 → 推送 → 触发 GitHub Actions。
# 没有 remote/gh 时会明确给出下一步命令，而不是假装跑过。
param(
    [switch]$Push,
    [switch]$Watch
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

Write-Host '== 本地预检 =='
& powershell -NoProfile -ExecutionPolicy Bypass -File (Join-Path $root 'tools\docs_check.ps1') -SkipTests -FailOnChange
if ($LASTEXITCODE -ne 0) { Write-Host '文档计数不一致，先修文档'; exit 1 }
& powershell -NoProfile -ExecutionPolicy Bypass -File (Join-Path $root 'tools\ci_check.ps1')
if ($LASTEXITCODE -ne 0) { Write-Host 'CI 静态预检失败'; exit 1 }

$remote = (& git remote -v 2>$null | Out-String).Trim()
if (-not $remote) {
    Write-Host ''
    Write-Host '== 没有 git remote，CI 首跑无法触发 ==' -ForegroundColor Yellow
    Write-Host '先在 GitHub 建仓库，然后：'
    Write-Host '  git remote add origin git@github.com:<you>/MyNova.git'
    Write-Host '  git push -u origin HEAD'
    Write-Host '  （或安装并登录 gh：gh auth login，然后重跑 -Push）'
    exit 2
}

Write-Host ''
Write-Host '== remote =='
Write-Host $remote

if ($Push) {
    Write-Host '== 推送 =='
    & git push -u origin HEAD
    if ($LASTEXITCODE -ne 0) { Write-Host '推送失败'; exit 1 }
}

$gh = Get-Command gh -ErrorAction SilentlyContinue
if (-not $gh) {
    Write-Host ''
    Write-Host '没有 gh：请打开仓库 Actions 页面手动 Run workflow（已配 workflow_dispatch）。'
    exit 0
}

Write-Host '== 触发 CI =='
& gh workflow run ci.yml
if ($LASTEXITCODE -ne 0) { Write-Host '触发失败（确认 gh 已登录、workflow 文件已推送）'; exit 1 }
Write-Host '已触发。查看：gh run list --workflow ci.yml'
if ($Watch) {
    & gh run watch
}
