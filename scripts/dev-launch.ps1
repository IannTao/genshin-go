#requires -Version 7.2
<#
.SYNOPSIS
    以隔离数据目录启动当前 worktree 的 Genshin-Go 开发构建（TSX 应用入口）。

.DESCRIPTION
    自动为子进程设置隔离的 GENSHIN_GO_DATA_DIR 与 APPDATA，使 worktree 构建
    不会读写用户真实数据目录（%LOCALAPPDATA%\Genshin-Go）、NSH 支持目录或
    真实登录项；同一数据目录仍保持单实例，不同数据目录可同时运行。
    默认通过 `nsh run App.tsx` 启动 TSX 应用入口及其 Rust 扩展；需要启动
    worktree 打包副本或其它开发可执行文件时用 -Executable 覆盖。

    worker 必须通过本脚本启动 worktree 构建，禁止直接双击或使用默认数据目录。
    默认新建临时数据目录并在启动后打印其路径，脚本本身不删除该目录。

.PARAMETER DataDir
    隔离数据目录；必须是可写目录路径，禁止指向真实数据目录或其子目录。
    省略时在系统临时目录下新建 genshin-go-dev-<guid>。

.PARAMETER Executable
    覆盖要启动的可执行文件（默认通过 nsh run App.tsx 启动 TSX 入口）。仍拒绝
    启动已安装正式版目录 %LOCALAPPDATA%\Programs\Genshin-Go 下的程序。

.PARAMETER Build
    启动前强制执行 `nsh build App.tsx`（默认 TSX 入口）；与 -Executable 同用时
    无效并拒绝。

.PARAMETER NoBuild
    不自动构建；仅适用于 -Executable 指定的已有可执行文件。不能与 -Build 同用。

.PARAMETER Wait
    等待启动的进程退出，并以非零退出码报告失败。

.PARAMETER DryRun
    只解析并打印将使用的数据目录、环境变量与启动入口，不创建目录、不构建、不启动。
#>
param(
    [string]$DataDir,
    [string]$Executable,
    [switch]$Build,
    [switch]$NoBuild,
    [switch]$Wait,
    [switch]$DryRun
)

$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)

if ($Build -and $NoBuild) {
    throw '参数 -Build 与 -NoBuild 互斥：请只保留其中一个'
}

$repository = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..'))
$usingDefaultEntry = [string]::IsNullOrWhiteSpace($Executable)
$entry = ''
if ($usingDefaultEntry) {
    $entry = 'App.tsx'
    $nshCommand = Get-Command nsh -ErrorAction SilentlyContinue
    if ($null -eq $nshCommand) {
        throw '未找到 nsh（TSX 应用入口需要 PATH 中的 nsh CLI）'
    }
    $Executable = $nshCommand.Source
} elseif ($Build) {
    throw '参数 -Build 只能用于默认 TSX 入口；指定 -Executable 时请先自行构建'
} else {
    $Executable = [IO.Path]::GetFullPath($Executable)
}
if (-not $usingDefaultEntry -and $Executable -notmatch '\.exe$') {
    throw "可执行文件必须是 .exe：$Executable"
}

if ([string]::IsNullOrWhiteSpace($DataDir)) {
    $DataDir = Join-Path ([IO.Path]::GetTempPath()) ('genshin-go-dev-' + [guid]::NewGuid().ToString('N'))
} else {
    $DataDir = [IO.Path]::GetFullPath($DataDir)
}
$DataDir = [IO.Path]::TrimEndingDirectorySeparator($DataDir)
if ($DataDir -eq [IO.Path]::GetPathRoot($DataDir).TrimEnd('\')) {
    throw "拒绝使用磁盘根目录作为隔离数据目录：$DataDir"
}
if ($env:LOCALAPPDATA) {
    $liveDataDir = [IO.Path]::TrimEndingDirectorySeparator([IO.Path]::GetFullPath((Join-Path $env:LOCALAPPDATA 'Genshin-Go'))) # live-ok: 仅用于拒绝真实数据目录
    if ($DataDir.Equals($liveDataDir, [StringComparison]::OrdinalIgnoreCase) -or
        $DataDir.StartsWith($liveDataDir + '\', [StringComparison]::OrdinalIgnoreCase)) {
        throw "拒绝使用用户真实数据目录（或其子目录）作为隔离数据目录：$DataDir。请省略 -DataDir 使用临时目录或指定独立目录。"
    }
    $installedRoot = [IO.Path]::TrimEndingDirectorySeparator([IO.Path]::GetFullPath((Join-Path $env:LOCALAPPDATA 'Programs\Genshin-Go'))) # live-ok: 仅用于拒绝启动已安装正式版
    if ($Executable.Equals((Join-Path $installedRoot 'Genshin-Go.exe'), [StringComparison]::OrdinalIgnoreCase) -or
        $Executable.StartsWith($installedRoot + '\', [StringComparison]::OrdinalIgnoreCase)) {
        throw "拒绝启动已安装的正式版程序：$Executable。请改用当前 worktree 构建。"
    }
}
$isolatedAppData = Join-Path $DataDir 'roaming'

if ($DryRun) {
    Write-Output "DataDir=$DataDir"
    Write-Output "Executable=$Executable"
    Write-Output "Entry=$entry"
    Write-Output "WorkingDirectory=$repository"
    Write-Output "GENSHIN_GO_DATA_DIR=$DataDir"
    Write-Output "APPDATA=$isolatedAppData"
    Write-Output "Build=$($usingDefaultEntry -and [bool]$Build)"
    return
}

if (Test-Path -LiteralPath $DataDir -PathType Leaf) {
    throw "隔离数据目录路径是文件而不是目录：$DataDir"
}
if ($usingDefaultEntry) {
    Push-Location $repository
    try {
        if ($Build) {
            Write-Host '构建当前 worktree 的 TSX 入口：nsh build App.tsx'
            nsh build App.tsx
            if ($LASTEXITCODE -ne 0) {
                throw "nsh build App.tsx 失败（退出码 $LASTEXITCODE）"
            }
        }
    } finally {
        Pop-Location
    }
} elseif (-not $NoBuild -and -not (Test-Path -LiteralPath $Executable -PathType Leaf)) {
    throw "未找到 worktree 构建产物：$Executable。请先运行 cargo build --locked -p nsh-app-genshin-go 或去掉 -NoBuild。"
}
if ($usingDefaultEntry -and $NoBuild) {
    Write-Host 'TSX 入口由 nsh run 按需构建；-NoBuild 仅用于 -Executable 覆盖'
}
if (-not $usingDefaultEntry -and -not (Test-Path -LiteralPath $Executable -PathType Leaf)) {
    throw "未找到 worktree 构建产物：$Executable。请先运行 cargo build --locked -p nsh-app-genshin-go 或去掉 -NoBuild。"
}

New-Item -ItemType Directory -Path $DataDir -Force | Out-Null
New-Item -ItemType Directory -Path $isolatedAppData -Force | Out-Null

$previousDataDir = [Environment]::GetEnvironmentVariable('GENSHIN_GO_DATA_DIR')
$previousAppData = [Environment]::GetEnvironmentVariable('APPDATA')
try {
    $env:GENSHIN_GO_DATA_DIR = $DataDir
    $env:APPDATA = $isolatedAppData
    if ($usingDefaultEntry) {
        $process = Start-Process -FilePath $Executable -ArgumentList @('run', $entry) -WorkingDirectory $repository -PassThru
    } else {
        $process = Start-Process -FilePath $Executable -WorkingDirectory $repository -PassThru
    }
} finally {
    if ($null -eq $previousDataDir) {
        Remove-Item -LiteralPath 'Env:GENSHIN_GO_DATA_DIR' -ErrorAction SilentlyContinue
    } else {
        $env:GENSHIN_GO_DATA_DIR = $previousDataDir
    }
    if ($null -eq $previousAppData) {
        Remove-Item -LiteralPath 'Env:APPDATA' -ErrorAction SilentlyContinue
    } else {
        $env:APPDATA = $previousAppData
    }
}

Write-Host '已通过隔离数据目录启动 Genshin-Go 开发构建：'
Write-Host "  数据目录：$DataDir"
if ($usingDefaultEntry) {
    Write-Host "  启动方式：nsh run $entry"
} else {
    Write-Host "  可执行文件：$Executable"
}
Write-Host "  进程 ID：$($process.Id)"
if ($Wait) {
    $process.WaitForExit()
    if ($process.ExitCode -ne 0) {
        throw "Genshin-Go 退出码 $($process.ExitCode)"
    }
}
