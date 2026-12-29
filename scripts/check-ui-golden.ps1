#requires -Version 7.2
param(
    [string[]]$Page = @(),
    [string]$OutDir = '.scratch/ui-golden',
    [string]$BaselineRoot = 'tests/screenshots/golden',
    [switch]$UpdateBaseline,
    [switch]$Foreground,
    [double]$MaxDiffRatio = 0.001,
    [int]$PixelTolerance = 8,
    [string[]]$MaskRegion = @(),
    [switch]$Exact
)
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)

$repoRoot = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..'))
$resolvedBaselineRoot = if ([IO.Path]::IsPathRooted($BaselineRoot)) {
    [IO.Path]::GetFullPath($BaselineRoot)
} else {
    [IO.Path]::GetFullPath((Join-Path $repoRoot $BaselineRoot))
}

function Get-BaselinePages {
    if (-not (Test-Path -LiteralPath $resolvedBaselineRoot -PathType Container)) {
        return @()
    }
    $pages = [Collections.Generic.List[string]]::new()
    foreach ($dir in (Get-ChildItem -LiteralPath $resolvedBaselineRoot -Directory | Sort-Object Name)) {
        $name = $dir.Name.ToLowerInvariant()
        $hasLight = Test-Path -LiteralPath (Join-Path $dir.FullName "$name-light.png") -PathType Leaf
        $hasDark = Test-Path -LiteralPath (Join-Path $dir.FullName "$name-dark.png") -PathType Leaf
        if ($hasLight -or $hasDark) {
            if (-not ($hasLight -and $hasDark)) {
                throw "黄金截图基线目录 $($dir.FullName) 缺少成对的 $name-light.png / $name-dark.png"
            }
            $pages.Add($name)
        }
    }
    return @($pages)
}

$availablePages = @(Get-BaselinePages)
$selectedPages = [Collections.Generic.List[string]]::new()
if ($Page.Count -eq 0) {
    if ($availablePages.Count -eq 0) {
        throw "未在 $resolvedBaselineRoot 下找到黄金截图基线（需 <page>/<page>-light.png 与 <page>-dark.png）"
    }
    foreach ($name in $availablePages) {
        $selectedPages.Add($name)
    }
} else {
    foreach ($item in $Page) {
        foreach ($token in ($item -split ',')) {
            $key = $token.Trim().ToLowerInvariant()
            if ([string]::IsNullOrWhiteSpace($key)) { continue }
            if ($key -eq 'all') {
                if ($availablePages.Count -eq 0) {
                    throw "未在 $resolvedBaselineRoot 下找到可用的黄金截图基线目录"
                }
                foreach ($name in $availablePages) {
                    if (-not $selectedPages.Contains($name)) { $selectedPages.Add($name) }
                }
                continue
            }
            if (-not $UpdateBaseline -and -not ($availablePages -contains $key)) {
                $expected = Join-Path $resolvedBaselineRoot "$key/$key-light.png"
                throw "页面 '$key' 缺少黄金截图基线：$expected（或对应的 $key-dark.png）；新增页面请先用 -UpdateBaseline -Page $key 生成基线"
            }
            if (-not $selectedPages.Contains($key)) { $selectedPages.Add($key) }
        }
    }
    if ($selectedPages.Count -eq 0) {
        throw '至少需要指定一个页面（或留空自动枚举基线目录）'
    }
}

Write-Host "黄金截图页面：$($selectedPages -join ', ')"

$capture = Join-Path $PSScriptRoot 'capture-ui.ps1'
$captureArgs = @{
    Seeded        = $true
    Page          = $selectedPages.ToArray()
    OutDir        = $OutDir
    BaselineRoot  = $BaselineRoot
    MaxDiffRatio  = $MaxDiffRatio
    PixelTolerance = $PixelTolerance
    MaskRegion    = $MaskRegion
    State         = @('default')
    Exact         = $Exact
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
