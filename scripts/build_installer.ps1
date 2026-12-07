# 生成 MyNova 安装文件（Windows）
# 产物：dist\MyNova-Setup-<version>.exe（Inno Setup）+ dist\MyNova-<version>-portable.zip
param(
    [switch]$SkipBuild
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$version = '0.6.8'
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
$fontDir = Join-Path $stage 'fonts'
New-Item -ItemType Directory -Force -Path $fontDir | Out-Null
Copy-Item (Join-Path $root 'fonts\OFL.txt') $fontDir
Copy-Item (Join-Path $root 'fonts\NOTICE.md') $fontDir
Copy-Item (Join-Path $root 'fonts\DejaVu-LICENSE.txt') $fontDir
Copy-Item (Join-Path $root 'README.md') $stage
Copy-Item (Join-Path $root 'README_EN.md') $stage
Copy-Item (Join-Path $root 'LICENSE') $stage
Copy-Item (Join-Path $root 'THIRD_PARTY_NOTICES.md') $stage
Copy-Item (Join-Path $root 'HACKING.md') $stage

# 3) 便携 zip
$zip = Join-Path $root "dist\MyNova-$version-portable.zip"
if (Test-Path $zip) { Remove-Item $zip -Force -ErrorAction SilentlyContinue }
$zipOk = $false
for ($i = 0; $i -lt 5; $i++) {
    try {
        Compress-Archive -Path (Join-Path $stage '*') -DestinationPath $zip -CompressionLevel Optimal -ErrorAction Stop
        $zipOk = $true
        break
    } catch {
        Write-Warning ("zip 第 {0} 次失败（可能有杀软占用）：{1}" -f ($i + 1), $_.Exception.Message)
        Start-Sleep -Seconds 2
    }
}
if ($zipOk) {
    Write-Host ("portable: {0} ({1:N1} MB)" -f $zip, ((Get-Item $zip).Length / 1MB))
} else {
    Write-Warning "便携 zip 未生成；继续编译安装包"
}

# 4) Inno Setup 编译
$candidates = @(
    (Join-Path $env:LOCALAPPDATA 'Programs\Inno Setup 6\ISCC.exe'),
    'C:\Program Files (x86)\Inno Setup 6\ISCC.exe',
    'C:\Program Files\Inno Setup 6\ISCC.exe'
)
$iscc = $candidates | Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $iscc) { throw '找不到 ISCC.exe（安装 Inno Setup 6 后重试）' }
$iss = Join-Path $root 'packaging\mynova.iss'
Write-Host '== ISCC =='
& $iscc $iss
if ($LASTEXITCODE -ne 0) { throw 'Inno Setup 编译失败' }

$setup = Join-Path $root "dist\MyNova-Setup-$version.exe"
if (-not (Test-Path $setup)) { throw "没有生成 $setup" }
Write-Host ("installer: {0} ({1:N1} MB)" -f $setup, ((Get-Item $setup).Length / 1MB))
