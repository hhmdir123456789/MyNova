param(
    [string]$Distro = "Alpine",
    [string]$InstallPath = "C:\wsl\Alpine",
    [string]$Version = "3.20.9"
)

$ErrorActionPreference = "Stop"

if (-not (Get-Command wsl.exe -ErrorAction SilentlyContinue)) {
    throw "wsl.exe not found. Enable WSL2 first (wsl --install)."
}

# Already imported? Just smoke-test top.
wsl -d $Distro -- true 2>$null
if ($LASTEXITCODE -eq 0) {
    Write-Host "WSL distro '$Distro' already exists; running top smoke test..."
    wsl -d $Distro -- top -b -n 1 | Select-Object -First 5
    exit 0
}

$url = "https://mirrors.tuna.tsinghua.edu.cn/alpine/v3.20/releases/x86_64/alpine-minirootfs-$Version-x86_64.tar.gz"
$archive = Join-Path $env:TEMP "alpine-minirootfs-$Version-x86_64.tar.gz"
if (-not (Test-Path $archive)) {
    Write-Host "Downloading $url"
    Invoke-WebRequest -Uri $url -OutFile $archive -UseBasicParsing
}

New-Item -ItemType Directory -Force -Path $InstallPath | Out-Null
Write-Host "Importing WSL distro '$Distro' into $InstallPath ..."
wsl --import $Distro $InstallPath $archive --version 2
if ($LASTEXITCODE -ne 0) {
    throw "wsl --import failed with exit code $LASTEXITCODE"
}

Write-Host "Smoke test:"
wsl -d $Distro -- top -b -n 1 | Select-Object -First 5
Write-Host "Done. Use in MyNova terminal: wsl -d $Distro -- top"
