$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$exe = Join-Path $root 'target\release\mynova-mcp.exe'
if (-not (Test-Path $exe)) { throw "missing $exe (cargo build --release -p mynova-mcp)" }

$work = Join-Path $env:TEMP ("mynova-mcp-e2e-" + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Force -Path (Join-Path $work '.mynova\agent') | Out-Null
Set-Content -LiteralPath (Join-Path $work 'seed.py') -Value 'print(1)' -NoNewline

function Invoke-Mcp([object[]]$requests) {
    $json = ($requests | ForEach-Object { $_ | ConvertTo-Json -Compress -Depth 8 }) -join "`n"
    $psi = New-Object System.Diagnostics.ProcessStartInfo
    $psi.FileName = $exe
    $psi.UseShellExecute = $false
    $psi.RedirectStandardInput = $true
    $psi.RedirectStandardOutput = $true
    $psi.RedirectStandardError = $true
    $proc = [System.Diagnostics.Process]::Start($psi)
    $proc.StandardInput.Write($json + "`n")
    $proc.StandardInput.Close()
    $stdout = $proc.StandardOutput.ReadToEnd()
    $stderr = $proc.StandardError.ReadToEnd()
    $proc.WaitForExit()
    if ($proc.ExitCode -ne 0) { throw "mcp exit $($proc.ExitCode): $stderr" }
    $responses = @()
    foreach ($line in ($stdout -split "`n")) {
        $line = $line.Trim()
        if (-not $line) { continue }
        $responses += ($line | ConvertFrom-Json)
    }
    return $responses
}

function Result-Text($response) {
    if ($response.result.isError) { throw "tool error: $($response.result.content[0].text)" }
    return ($response.result.content[0].text | ConvertFrom-Json)
}

$init = @{ jsonrpc = '2.0'; id = 1; method = 'initialize'; params = @{} }
$register = @{ jsonrpc = '2.0'; id = 2; method = 'tools/call'; params = @{ name = 'agent_register'; arguments = @{ root = $work; name = 'coder'; role = 'coder'; status = 'busy' } } }
$propose = @{ jsonrpc = '2.0'; id = 3; method = 'tools/call'; params = @{ name = 'agent_propose_patch'; arguments = @{ root = $work; path = 'main.py'; content = "print(42)`n"; reason = 'stdio e2e' } } }
$lock = @{ jsonrpc = '2.0'; id = 4; method = 'tools/call'; params = @{ name = 'agent_lock_file'; arguments = @{ root = $work; path = 'main.py'; owner = 'coder' } } }

$phaseA = Invoke-Mcp @($init, $register, $propose, $lock)
$proposal = Result-Text ($phaseA | Where-Object { $_.id -eq 3 })
$id = $proposal.id
if (-not $id) { throw 'no proposal id' }

$applyLocked = @{ jsonrpc = '2.0'; id = 5; method = 'tools/call'; params = @{ name = 'agent_apply_patch'; arguments = @{ root = $work; id = $id; authorized = $true } } }
$unlock = @{ jsonrpc = '2.0'; id = 6; method = 'tools/call'; params = @{ name = 'agent_unlock_file'; arguments = @{ root = $work; path = 'main.py'; owner = 'coder' } } }
$apply = @{ jsonrpc = '2.0'; id = 7; method = 'tools/call'; params = @{ name = 'agent_apply_patch'; arguments = @{ root = $work; id = $id; authorized = $true } } }
$board = @{ jsonrpc = '2.0'; id = 8; method = 'tools/call'; params = @{ name = 'agent_board'; arguments = @{ root = $work } } }

$lockedResp = Invoke-Mcp @($applyLocked) | Where-Object { $_.id -eq 5 }
if (-not $lockedResp.result.isError) { throw 'apply should fail while locked' }
$null = Invoke-Mcp @($unlock)
$applyResp = Invoke-Mcp @($apply) | Where-Object { $_.id -eq 7 }
if ($applyResp.result.isError) { throw "apply after unlock failed: $($applyResp.result.content[0].text)" }
$boardData = Result-Text (Invoke-Mcp @($board) | Where-Object { $_.id -eq 8 })
$agentNames = @($boardData.agents) | ForEach-Object { $_.name }
if ($agentNames -notcontains 'coder') { throw "board missing coder: $($agentNames -join ',')" }
if (@($boardData.proposals).Count -ne 0) { throw 'proposal not cleared after apply' }
$content = Get-Content -LiteralPath (Join-Path $work 'main.py') -Raw
if ($content -notmatch 'print\(42\)') { throw "unexpected content: $content" }

Remove-Item -LiteralPath $work -Recurse -Force
Write-Output 'PASS real-mcp stdio: register -> propose -> lock -> apply rejected -> unlock -> apply -> board'
