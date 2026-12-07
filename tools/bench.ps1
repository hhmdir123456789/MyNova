$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$exe = Join-Path $root 'target\release\mynova-app.exe'
if (-not (Test-Path $exe)) { throw "missing $exe (cargo build --release -p mynova-app)" }
$runs = @()
for ($i = 1; $i -le 3; $i++) {
    $out = Join-Path $env:TEMP ("mynova-bench-" + [guid]::NewGuid().ToString('N') + '.png')
    $err = Join-Path $env:TEMP ("mynova-bench-" + [guid]::NewGuid().ToString('N') + '.err')
    $ms = (Measure-Command {
        Start-Process -FilePath $exe -ArgumentList @('--snapshot', $out) -Wait -NoNewWindow -RedirectStandardError $err | Out-Null
    }).TotalMilliseconds
    $runs += [pscustomobject]@{ run = $i; ms = [math]::Round($ms, 1); png = (Test-Path $out) }
    Remove-Item $out, $err -Force -ErrorAction SilentlyContinue
}
$result = [pscustomobject]@{
    at = (Get-Date).ToString('o')
    exe = $exe
    runs = $runs
    average_ms = [math]::Round(($runs | Measure-Object ms -Average).Average, 1)
}
$outFile = Join-Path $root '.mynova\bench.json'
New-Item -ItemType Directory -Force -Path (Split-Path $outFile) | Out-Null
$result | ConvertTo-Json -Depth 4 | Set-Content -LiteralPath $outFile -Encoding UTF8
$runs | Format-Table -AutoSize
Write-Output ("average_ms={0} -> {1}" -f $result.average_ms, $outFile)
