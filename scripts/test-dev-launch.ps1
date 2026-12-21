#requires -Version 7.2
<#
.SYNOPSIS
    scripts/dev-launch.ps1 的离线自测。

.DESCRIPTION
    验证默认隔离数据目录、自定义 -DataDir、真实数据目录拒绝、子进程环境变量
    传递与调用方环境恢复；不启动 Genshin-Go UI，不访问真实数据目录。
#>
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)

$devLaunch = Join-Path $PSScriptRoot 'dev-launch.ps1'
$tempRoot = [IO.Path]::TrimEndingDirectorySeparator((Get-Item -LiteralPath ([IO.Path]::GetTempPath())).FullName)
$work = Join-Path $tempRoot ('genshin-go-dev-launch-test-' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $work -Force | Out-Null

function Assert-True([bool]$condition, [string]$message) {
    if (-not $condition) { throw $message }
}

function Read-DryRun([hashtable]$arguments) {
    $lines = & $devLaunch @arguments -DryRun
    $values = @{}
    foreach ($line in $lines) {
        $parts = ([string]$line) -split '=', 2
        if ($parts.Count -eq 2) { $values[$parts[0]] = $parts[1] }
    }
    return $values
}

function Assert-Rejected([hashtable]$arguments, [string]$label) {
    $rejected = $false
    try {
        & $devLaunch @arguments -DryRun | Out-Null
    } catch {
        $rejected = $true
    }
    if (-not $rejected) { throw "应拒绝：$label" }
}

try {
    $default = Read-DryRun @{}
    Assert-True ($default.DataDir.StartsWith($tempRoot + '\', [StringComparison]::OrdinalIgnoreCase)) "默认数据目录应位于临时目录：$($default.DataDir)"
    Assert-True ($default.DataDir -ne (Join-Path $tempRoot 'Genshin-Go')) "默认数据目录不应命中真实数据目录"
    Assert-True ($default.Entry -eq 'App.tsx') "默认应启动 TSX 应用入口 App.tsx：$($default.Entry)"
    Assert-True ((Split-Path -Leaf $default.Executable) -match '^nsh(\.exe)?$') "默认应通过 PATH 中的 nsh 启动 TSX 入口：$($default.Executable)"
    Assert-True ($default.'GENSHIN_GO_DATA_DIR' -eq $default.DataDir) 'DryRun 应输出隔离 GENSHIN_GO_DATA_DIR'
    Assert-True ($default.APPDATA -eq (Join-Path $default.DataDir 'roaming')) 'DryRun 应输出隔离 APPDATA'
    Assert-True (-not (Test-Path -LiteralPath $default.DataDir)) 'DryRun 不应创建数据目录'

    $customDir = Join-Path $work 'custom-data'
    $custom = Read-DryRun @{ DataDir = $customDir }
    Assert-True ($custom.DataDir -eq [IO.Path]::GetFullPath($customDir)) "自定义 -DataDir 应解析为绝对路径：$($custom.DataDir)"
    Assert-True ($custom.Entry -eq 'App.tsx') "自定义 -DataDir 仍应启动 TSX 入口：$($custom.Entry)"

    $liveDataDir = Join-Path $env:LOCALAPPDATA 'Genshin-Go' # live-ok: 仅用于验证脚本拒绝真实数据目录
    Assert-Rejected @{ DataDir = $liveDataDir } '真实数据目录'
    Assert-Rejected @{ DataDir = (Join-Path $liveDataDir 'nested') } '真实数据目录的子目录'
    Assert-Rejected @{ Build = $true; NoBuild = $true } '-Build 与 -NoBuild 同用'

    $missingExe = Join-Path $work 'missing.exe'
    $missingRejected = $false
    try {
        & $devLaunch -Executable $missingExe -NoBuild | Out-Null
    } catch {
        $missingRejected = $true
    }
    Assert-True $missingRejected '不存在的可执行文件应被拒绝'

    $probeExe = Join-Path $work 'probe.exe'
    $probeSourceFile = Join-Path $work 'probe.rs'
    $probeSource = @'
#![windows_subsystem = "windows"]
use std::{env, fs};
fn main() {
    let out = env::var("GENSHIN_GO_PROBE_OUT").unwrap_or_default();
    if out.is_empty() {
        std::process::exit(7);
    }
    let data = env::var("GENSHIN_GO_DATA_DIR").unwrap_or_default();
    let app = env::var("APPDATA").unwrap_or_default();
    if fs::write(&out, format!("GENSHIN_GO_DATA_DIR={data}\nAPPDATA={app}\n")).is_err() {
        std::process::exit(8);
    }
}
'@
    Set-Content -LiteralPath $probeSourceFile -Value $probeSource -Encoding UTF8
    & rustc --edition=2024 $probeSourceFile -o $probeExe
    if ($LASTEXITCODE -ne 0) { throw "编译环境变量探针失败（退出码 $LASTEXITCODE）" }

    $probeOut = Join-Path $work 'probe.txt'
    $probeData = Join-Path $work 'probe-data'
    $originalDataDir = [Environment]::GetEnvironmentVariable('GENSHIN_GO_DATA_DIR')
    $originalAppData = [Environment]::GetEnvironmentVariable('APPDATA')
    $originalProbeOut = [Environment]::GetEnvironmentVariable('GENSHIN_GO_PROBE_OUT')
    $sentinel = Join-Path $work 'caller-data-dir'
    try {
        $env:GENSHIN_GO_DATA_DIR = $sentinel
        $env:GENSHIN_GO_PROBE_OUT = $probeOut
        & $devLaunch -DataDir $probeData -Executable $probeExe -NoBuild -Wait | Out-Null
        Assert-True (Test-Path -LiteralPath $probeOut -PathType Leaf) '探针应写出环境变量文件'
        $probe = @{}
        foreach ($line in (Get-Content -LiteralPath $probeOut -Encoding UTF8)) {
            $parts = ([string]$line) -split '=', 2
            if ($parts.Count -eq 2) { $probe[$parts[0]] = $parts[1] }
        }
        Assert-True ($probe.'GENSHIN_GO_DATA_DIR' -eq [IO.Path]::GetFullPath($probeData)) "子进程应收到隔离数据目录：$($probe.'GENSHIN_GO_DATA_DIR')"
        Assert-True ($probe.APPDATA -eq (Join-Path ([IO.Path]::GetFullPath($probeData)) 'roaming')) "子进程应收到隔离 APPDATA：$($probe.APPDATA)"
        Assert-True ([Environment]::GetEnvironmentVariable('GENSHIN_GO_DATA_DIR') -eq $sentinel) '启动后应恢复调用方的 GENSHIN_GO_DATA_DIR'
        Assert-True ([Environment]::GetEnvironmentVariable('APPDATA') -eq $originalAppData) '启动后应恢复调用方的 APPDATA'
    } finally {
        if ($null -eq $originalDataDir) {
            Remove-Item -LiteralPath 'Env:GENSHIN_GO_DATA_DIR' -ErrorAction SilentlyContinue
        } else {
            $env:GENSHIN_GO_DATA_DIR = $originalDataDir
        }
        if ($null -eq $originalProbeOut) {
            Remove-Item -LiteralPath 'Env:GENSHIN_GO_PROBE_OUT' -ErrorAction SilentlyContinue
        } else {
            $env:GENSHIN_GO_PROBE_OUT = $originalProbeOut
        }
        if ($null -eq $originalAppData) {
            Remove-Item -LiteralPath 'Env:APPDATA' -ErrorAction SilentlyContinue
        } else {
            $env:APPDATA = $originalAppData
        }
    }
    Write-Host 'dev-launch.ps1 自测通过'
} finally {
    if (Test-Path -LiteralPath $work) {
        $resolved = Get-Item -LiteralPath $work -Force
        if ($resolved.PSIsContainer -and $resolved.Parent.FullName -eq $tempRoot -and
            -not ($resolved.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
            Remove-Item -LiteralPath $resolved.FullName -Recurse -Force
        }
    }
}
