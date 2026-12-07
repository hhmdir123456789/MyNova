$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$exe = Join-Path $root 'target\release\mynova-mcp.exe'
if (-not (Test-Path $exe)) { throw "missing $exe (cargo build --release -p mynova-mcp)" }

$listener = [System.Net.Sockets.TcpListener]::new([System.Net.IPAddress]::Loopback, 0)
$listener.Start()
$port = ([System.Net.IPEndPoint]$listener.LocalEndpoint).Port
$listener.Stop()

$token = 'e2e-' + [guid]::NewGuid().ToString('N')
$env:MYNOVA_MCP_HTTP = "127.0.0.1:$port"
$env:MYNOVA_MCP_TOKEN = $token
$proc = Start-Process -FilePath $exe -PassThru -WindowStyle Hidden
try {
    $ready = $false
    for ($i = 0; $i -lt 40; $i++) {
        Start-Sleep -Milliseconds 250
        try {
            $health = Invoke-WebRequest -UseBasicParsing -TimeoutSec 2 "http://127.0.0.1:$port/health"
            if ($health.StatusCode -eq 200) { $ready = $true; break }
        } catch { }
    }
    if (-not $ready) { throw 'HTTP MCP did not start' }

    try {
        Invoke-WebRequest -UseBasicParsing -TimeoutSec 3 -Method Post `
            -Uri "http://127.0.0.1:$port/mcp" `
            -ContentType 'application/json' `
            -Body '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}' | Out-Null
        throw 'unauthenticated request should fail'
    } catch {
        if ($_.Exception.Response.StatusCode.value__ -ne 401) { throw }
    }

    $body = '{"jsonrpc":"2.0","id":2,"method":"initialize","params":{}}'
    $response = Invoke-WebRequest -UseBasicParsing -TimeoutSec 3 -Method Post `
        -Uri "http://127.0.0.1:$port/mcp" `
        -Headers @{ Authorization = "Bearer $token" } `
        -ContentType 'application/json' -Body $body
    $json = $response.Content | ConvertFrom-Json
    if ($json.result.serverInfo.name -ne 'mynova-mcp') { throw "unexpected response: $($response.Content)" }
    Write-Output "PASS HTTP MCP: health + 401 without token + initialize with Bearer token (port $port)"
} finally {
    if ($proc -and -not $proc.HasExited) { Stop-Process -Id $proc.Id -Force }
    Remove-Item Env:\MYNOVA_MCP_HTTP -ErrorAction SilentlyContinue
    Remove-Item Env:\MYNOVA_MCP_TOKEN -ErrorAction SilentlyContinue
}
