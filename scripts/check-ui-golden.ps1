#requires -Version 7.2
param(
    [string]$OutDir = '.scratch/ui-golden',
    [string]$BaselineRoot = 'tests/screenshots/golden',
    [switch]$UpdateBaseline,
    [switch]$Foreground,
    [double]$MaxDiffRatio = 0.001,
    [int]$PixelTolerance = 8,
    [string[]]$MaskRegion = @()
)
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)

$capture = Join-Path $PSScriptRoot 'capture-ui.ps1'
$captureArgs = @{
    Seeded        = $true
    Page          = @('achievements')
    OutDir        = $OutDir
    BaselineRoot  = $BaselineRoot
    MaxDiffRatio  = $MaxDiffRatio
    PixelTolerance = $PixelTolerance
    MaskRegion    = $MaskRegion
}
if ($UpdateBaseline) {
    $captureArgs.UpdateBaseline = $true
} else {
    $captureArgs.CompareBaseline = $true
}
if ($Foreground) {
    $captureArgs.Foreground = $true
}

& $capture @captureArgs
if ($LASTEXITCODE -ne 0) {
    exit $LASTEXITCODE
}
