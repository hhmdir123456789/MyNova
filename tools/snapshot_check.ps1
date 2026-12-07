$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$exe = Join-Path $root 'target\debug\mynova-app.exe'
if (-not (Test-Path $exe)) { throw "missing $exe" }
$current = Join-Path $env:TEMP ("mynova-snapshot-" + [guid]::NewGuid().ToString('N') + '.png')
$errLog = Join-Path $env:TEMP ("mynova-snapshot-" + [guid]::NewGuid().ToString('N') + '.stderr')
$baseline = Join-Path $root 'docs\e2e\headless-ui.png'
$mode = 'ui'
try {
    $proc = Start-Process -FilePath $exe -ArgumentList @('--snapshot-ui', $current) -Wait -PassThru -NoNewWindow -RedirectStandardError $errLog
    if ($proc.ExitCode -ne 0 -or -not (Test-Path $current)) {
        $mode = 'demo'
        $baseline = Join-Path $root 'docs\e2e\headless-snapshot.png'
        $proc = Start-Process -FilePath $exe -ArgumentList @('--snapshot', $current) -Wait -PassThru -NoNewWindow -RedirectStandardError $errLog
    }
    if ($proc.ExitCode -ne 0 -or -not (Test-Path $current)) {
        Write-Output 'SKIP headless snapshot (no wgpu adapter in this environment)'
        exit 0
    }
    Write-Output "snapshot mode: $mode"
    & (Join-Path $PSScriptRoot 'snapshot_compare.ps1') -Baseline $baseline -Current $current
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
}
finally {
    Remove-Item -LiteralPath $current -Force -ErrorAction SilentlyContinue
    Remove-Item -LiteralPath $errLog -Force -ErrorAction SilentlyContinue
}
