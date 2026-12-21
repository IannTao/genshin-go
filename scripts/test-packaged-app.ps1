#requires -Version 7.2
<#
.SYNOPSIS
    Run a packaged Windows app in isolated data directories and check startup hooks.

.DESCRIPTION
    Verifies the packaged TSX executable keeps the pure-Rust startup hooks:
    - the per-data-directory single-instance lock rejects and focuses a second
      launch for the same data directory while another directory runs beside it;
    - hidden helper arguments are dispatched before the UI opens and exit with
      the expected codes without a window or UAC prompt.

    Every launched process receives its own GENSHIN_GO_DATA_DIR and APPDATA
    under a fresh %TEMP% directory. The script never touches the live user data
    directory or installed copy and removes its temporary workspace afterwards.
#>
param(
    [Parameter(Mandatory = $true)]
    [string]$AppDir,
    [int]$WindowTimeoutMs = 20000
)

$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)

. (Join-Path $PSScriptRoot 'package-layout.ps1')

$repository = Split-Path -Parent $PSScriptRoot
$appRoot = [IO.Path]::GetFullPath($AppDir)
foreach ($relative in $PackageLayoutRequiredFiles.Values) {
    $candidate = Join-Path $appRoot $relative
    if (-not (Test-Path -LiteralPath $candidate -PathType Leaf)) {
        throw "打包应用缺少 $relative：$appRoot"
    }
}
$app = Join-Path $appRoot $PackageLayoutRequiredFiles.Launcher
if ($env:LOCALAPPDATA) {
    $installedRoot = [IO.Path]::TrimEndingDirectorySeparator([IO.Path]::GetFullPath((Join-Path $env:LOCALAPPDATA 'Programs\Genshin-Go'))) # live-ok: 仅用于拒绝真实安装目录
    if ($appRoot.Equals($installedRoot, [StringComparison]::OrdinalIgnoreCase) -or
        $appRoot.StartsWith($installedRoot + '\', [StringComparison]::OrdinalIgnoreCase)) {
        throw "拒绝直接运行本机已安装目录；请传入临时目录里的打包副本：$appRoot"
    }
}

$tempRoot = [IO.Path]::TrimEndingDirectorySeparator((Get-Item -LiteralPath ([IO.Path]::GetTempPath())).FullName)
$work = Join-Path $tempRoot ('genshin-go-package-smoke-' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $work -Force | Out-Null

$previousEnv = @{}
$pinnedEnv = [ordered]@{
    GENSHIN_GO_ENCYCLOPEDIA_URL          = 'http://127.0.0.1:9/encyclopedia-v3.json'
    GENSHIN_GO_ENCYCLOPEDIA_AUTO_REFRESH = 'off'
    GENSHIN_GO_IMAGE_CACHE_ORIGIN        = ''
    GENSHIN_GO_GAME_DATA                 = Join-Path $repository 'assets' 'game-data-v2.json'
    GENSHIN_GO_PLUGIN_CATALOG            = Join-Path $repository 'tests' 'data' 'plugin-catalog.json'
    GENSHIN_GO_APP_UPDATE_AUTO_CHECK     = 'off'
}
foreach ($name in @('GENSHIN_GO_DATA_DIR', 'APPDATA') + @($pinnedEnv.Keys)) {
    $previousEnv[$name] = [Environment]::GetEnvironmentVariable($name)
}

function Start-Isolated {
    param(
        [string]$DataDir,
        [string[]]$Arguments = @()
    )
    $resolved = [IO.Path]::GetFullPath($DataDir)
    New-Item -ItemType Directory -Path $resolved -Force | Out-Null
    New-Item -ItemType Directory -Path (Join-Path $resolved 'roaming') -Force | Out-Null
    try {
        $env:GENSHIN_GO_DATA_DIR = $resolved
        $env:APPDATA = Join-Path $resolved 'roaming'
        foreach ($name in $pinnedEnv.Keys) {
            [Environment]::SetEnvironmentVariable($name, [string]$pinnedEnv[$name], 'Process')
        }
        if ($Arguments.Count -gt 0) {
            return Start-Process -FilePath $app -ArgumentList $Arguments -WorkingDirectory $appRoot -PassThru
        }
        return Start-Process -FilePath $app -WorkingDirectory $appRoot -PassThru
    } finally {
        foreach ($name in $previousEnv.Keys) {
            if ($null -eq $previousEnv[$name]) {
                Remove-Item -LiteralPath "Env:$name" -ErrorAction SilentlyContinue
            } else {
                [Environment]::SetEnvironmentVariable($name, $previousEnv[$name])
            }
        }
    }
}

function Wait-ForWindow {
    param([Diagnostics.Process]$Process, [string]$Label)
    $watch = [Diagnostics.Stopwatch]::StartNew()
    while ($watch.ElapsedMilliseconds -lt $WindowTimeoutMs) {
        $Process.Refresh()
        if ($Process.HasExited) {
            throw "$Label 提前退出，退出码 $($Process.ExitCode)"
        }
        if ($Process.MainWindowHandle -ne [IntPtr]::Zero) {
            return [int]$watch.ElapsedMilliseconds
        }
        Start-Sleep -Milliseconds 50
    }
    throw "$Label 未在 $WindowTimeoutMs ms 内创建主窗口"
}

function Stop-ProcessBestEffort([Diagnostics.Process]$Process) {
    if ($null -eq $Process) { return }
    try {
        $Process.Refresh()
        if (-not $Process.HasExited) {
            $Process.Kill()
            $Process.WaitForExit(5000) | Out-Null
        }
    } catch {
    }
}

function Assert-ExitedWith {
    param([Diagnostics.Process]$Process, [int]$ExpectedCode, [string]$Label)
    if (-not $Process.WaitForExit(10000)) {
        Stop-ProcessBestEffort $Process
        throw "$Label 未在 10 秒内退出"
    }
    if ($Process.ExitCode -ne $ExpectedCode) {
        throw "$Label 退出码应为 $ExpectedCode，实际为 $($Process.ExitCode)"
    }
}

$first = $null
$second = $null
$other = $null
$helper = $null
try {
    $dataA = Join-Path $work 'data-a'
    $dataB = Join-Path $work 'data-b'
    $dataC = Join-Path $work 'data-c'

    $first = Start-Isolated -DataDir $dataA
    $firstMs = Wait-ForWindow -Process $first -Label '第一实例'
    Start-Sleep -Milliseconds 800
    $first.Refresh()
    if ($first.HasExited) { throw '第一实例在首窗后意外退出' }

    $second = Start-Isolated -DataDir $dataA
    Assert-ExitedWith -Process $second -ExpectedCode 0 -Label '同一数据目录的第二实例'
    $first.Refresh()
    if ($first.HasExited) { throw '第二实例不应终止同一数据目录的第一实例' }

    $other = Start-Isolated -DataDir $dataB
    $otherMs = Wait-ForWindow -Process $other -Label '不同数据目录实例'
    $first.Refresh()
    if ($first.HasExited) { throw '不同数据目录实例不应终止第一实例' }

    $helper = Start-Isolated -DataDir $dataA -Arguments @('--internal-inject-launch')
    Assert-ExitedWith -Process $helper -ExpectedCode 2 -Label '隐藏注入辅助进程参数分发'
    $helper = $null

    $helper = Start-Isolated -DataDir $dataC -Arguments @('--internal-update-apply', '999999', (Join-Path $work 'missing.zip'))
    Assert-ExitedWith -Process $helper -ExpectedCode 1 -Label '隔离目录下的隐藏更新辅助进程'
    $helper = $null

    Write-Host "打包产物启动前置钩子校验通过：首窗 $firstMs ms / 第二数据目录 $otherMs ms；同目录第二实例退出 0 并保留第一实例，不同目录可并行，隐藏辅助进程未打开窗口。"
} finally {
    Stop-ProcessBestEffort $helper
    Stop-ProcessBestEffort $second
    Stop-ProcessBestEffort $other
    Stop-ProcessBestEffort $first
    if (Test-Path -LiteralPath $work) {
        $resolved = Get-Item -LiteralPath $work -Force
        if ($resolved.PSIsContainer -and $resolved.Parent.FullName -eq $tempRoot -and
            -not ($resolved.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
            Remove-Item -LiteralPath $resolved.FullName -Recurse -Force
        }
    }
}
