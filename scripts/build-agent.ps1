#requires -Version 7.2
param(
    [switch]$Release,
    [string]$Destination,
    [string[]]$Features
)

$ErrorActionPreference = 'Stop'

$repository = Split-Path -Parent $PSScriptRoot
Push-Location $repository
try {
    $featureArgs = @()
    if ($Features) { $featureArgs = @('--features', ($Features -join ',')) }
    if ($Release) {
        cargo build --locked -p genshin-go-agent @featureArgs --release
        if ($LASTEXITCODE -ne 0) { throw "构建游戏内代理失败（退出码 $LASTEXITCODE）" }
        $profileDir = Join-Path $repository 'target' 'release'
    } else {
        cargo build --locked -p genshin-go-agent @featureArgs
        if ($LASTEXITCODE -ne 0) { throw "构建游戏内代理失败（退出码 $LASTEXITCODE）" }
        $profileDir = Join-Path $repository 'target' 'debug'
    }

    $source = Join-Path $profileDir 'genshin_go_agent.dll'
    if (-not (Test-Path -LiteralPath $source -PathType Leaf)) {
        throw "未找到代理构建产物：$source"
    }

    $destinationRoot = if ([string]::IsNullOrWhiteSpace($Destination)) {
        $profileDir
    } else {
        [IO.Path]::GetFullPath($Destination)
    }
    $agentDir = Join-Path $destinationRoot 'GenshinGoAgent'
    New-Item -ItemType Directory -Path $agentDir -Force | Out-Null
    $target = Join-Path $agentDir 'GenshinGoAgent.dll'
    Copy-Item -LiteralPath $source -Destination $target -Force
    Write-Host "已构建游戏内代理：$target"
} finally {
    Pop-Location
}
