param(
    [Parameter(Mandatory = $true)][string]$Baseline,
    [Parameter(Mandatory = $true)][string]$Current,
    [double]$Threshold = 0.002
)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing

$bmpA = [System.Drawing.Bitmap]::FromFile((Resolve-Path $Baseline))
$bmpB = [System.Drawing.Bitmap]::FromFile((Resolve-Path $Current))
try {
    if ($bmpA.Width -ne $bmpB.Width -or $bmpA.Height -ne $bmpB.Height) {
        throw "size mismatch: $($bmpA.Width)x$($bmpA.Height) vs $($bmpB.Width)x$($bmpB.Height)"
    }
    $total = $bmpA.Width * $bmpA.Height
    $diff = 0
    for ($y = 0; $y -lt $bmpA.Height; $y++) {
        for ($x = 0; $x -lt $bmpA.Width; $x++) {
            $a = $bmpA.GetPixel($x, $y)
            $b = $bmpB.GetPixel($x, $y)
            $delta = [math]::Abs($a.R - $b.R) + [math]::Abs($a.G - $b.G) + [math]::Abs($a.B - $b.B)
            if ($delta -gt 12) { $diff++ }
        }
    }
    $ratio = [double]$diff / $total
    Write-Output ("pixels={0} diff={1} ratio={2:P3} threshold={3:P3}" -f $total, $diff, $ratio, $Threshold)
    if ($ratio -gt $Threshold) {
        throw "snapshot differs: $ratio > $Threshold"
    }
    Write-Output 'PASS snapshot compare'
}
finally {
    $bmpA.Dispose()
    $bmpB.Dispose()
}
