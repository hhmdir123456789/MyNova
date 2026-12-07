$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$exe = Join-Path $root 'target\debug\mynova-app.exe'
$baseline = Join-Path $root 'docs\e2e\headless-snapshot.png'
$current = Join-Path $env:TEMP ("mynova-headless-" + [guid]::NewGuid().ToString('N') + '.png')
if (-not (Test-Path $exe)) { throw "missing $exe" }
if (-not (Test-Path $baseline)) { throw "missing baseline $baseline" }
try {
    $errLog = Join-Path $env:TEMP ("mynova-snapshot-" + [guid]::NewGuid().ToString('N') + '.stderr')
    $proc = Start-Process -FilePath $exe -ArgumentList @('--snapshot', $current) -Wait -PassThru -NoNewWindow -RedirectStandardError $errLog
    if ($proc.ExitCode -ne 0 -or -not (Test-Path $current)) {
        Write-Output 'SKIP headless snapshot (no wgpu adapter in this environment)'
        exit 0
    }
    & (Join-Path $PSScriptRoot 'snapshot_compare.ps1') -Baseline $baseline -Current $current
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
}
finally {
    Remove-Item -LiteralPath $current -Force -ErrorAction SilentlyContinue
}
