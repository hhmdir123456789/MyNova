# 生成 MyNova 安装文件（Windows）
# 产物：dist\MyNova-Setup-<version>.exe（Inno Setup）+ dist\MyNova-<version>-portable.zip
param(
    [switch]$SkipBuild
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$version = '0.6.0'
$stage = Join-Path $root "dist\MyNova-$version"

# 1) release 构建
if (-not $SkipBuild) {
    Write-Host '== cargo build --release =='
    & cargo build --release -p mynova-app -p mynova-mcp --manifest-path (Join-Path $root 'Cargo.toml')
    if ($LASTEXITCODE -ne 0) { throw 'release 构建失败' }
}

$app = Join-Path $root 'target\release\mynova-app.exe'
$mcp = Join-Path $root 'target\release\mynova-mcp.exe'
if (-not (Test-Path $app)) { throw "缺少 $app" }

# 2) 组装 stage
if (Test-Path $stage) { Remove-Item $stage -Recurse -Force }
New-Item -ItemType Directory -Force -Path $stage | Out-Null
Copy-Item $app (Join-Path $stage 'mynova-app.exe')
if (Test-Path $mcp) { Copy-Item $mcp (Join-Path $stage 'mynova-mcp.exe') }
$kernelDir = Join-Path $stage 'tools'
New-Item -ItemType Directory -Force -Path $kernelDir | Out-Null
Copy-Item (Join-Path $root 'tools\notebook_kernel.py') (Join-Path $kernelDir 'notebook_kernel.py')
Copy-Item (Join-Path $root 'README.md') $stage
Copy-Item (Join-Path $root 'HACKING.md') $stage

# 3) 便携 zip
$zip = Join-Path $root "dist\MyNova-$version-portable.zip"
if (Test-Path $zip) { Remove-Item $zip -Force }
Compress-Archive -Path (Join-Path $stage '*') -DestinationPath $zip -CompressionLevel Optimal
Write-Host ("portable: {0} ({1:N1} MB)" -f $zip, ((Get-Item $zip).Length / 1MB))

# 4) Inno Setup 编译
$iscc = Join-Path $env:LOCALAPPDATA 'Programs\Inno Setup 6\ISCC.exe'
if (-not (Test-Path $iscc)) { throw "找不到 ISCC.exe：$iscc（安装 Inno Setup 6 后重试）" }
$iss = Join-Path $root 'packaging\mynova.iss'
Write-Host '== ISCC =='
& $iscc $iss
if ($LASTEXITCODE -ne 0) { throw 'Inno Setup 编译失败' }

$setup = Join-Path $root "dist\MyNova-Setup-$version.exe"
if (-not (Test-Path $setup)) { throw "没有生成 $setup" }
Write-Host ("installer: {0} ({1:N1} MB)" -f $setup, ((Get-Item $setup).Length / 1MB))
