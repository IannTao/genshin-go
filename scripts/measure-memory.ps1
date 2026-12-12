#requires -Version 7.2
param(
    [string]$AppPath = (Join-Path $PSScriptRoot '..' 'target' 'release' 'nsh-app-genshin-go.exe'),
    [int]$Seconds = 15,
    [int]$IntervalMs = 250,
    [string]$Label = 'app',
    [string]$DataDir
)

$ErrorActionPreference = 'Stop'

# Samples one launcher process from a cold, offline data directory so the
# working set and private bytes are comparable between builds. The script
# never uses the live %LOCALAPPDATA%\Genshin-Go directory: without -DataDir it
# creates (and after sampling removes) a fresh temp directory, and an explicit
# -DataDir equal to the live directory is rejected.
#
# Environment pinned by this script (same knobs scripts/check-windows.ps1 uses):
#   GENSHIN_GO_DATA_DIR                     fresh temp directory per run
#   GENSHIN_GO_ENCYCLOPEDIA_URL             loopback dead port: never downloads
#   GENSHIN_GO_ENCYCLOPEDIA_AUTO_REFRESH    off: no background refresh
#   GENSHIN_GO_IMAGE_CACHE_ORIGIN           empty: built-in placeholder icons only
#   GENSHIN_GO_GAME_DATA                    repository snapshot (no GitHub fetch)
#   GENSHIN_GO_PLUGIN_CATALOG               repository fixture (no GitHub fetch)
$repository = Split-Path -Parent $PSScriptRoot
$app = [IO.Path]::GetFullPath($AppPath)
if (-not (Test-Path -LiteralPath $app -PathType Leaf)) { throw "未找到应用：$app" }

$createdDataDir = $null
if ([string]::IsNullOrWhiteSpace($DataDir)) {
    $DataDir = Join-Path ([IO.Path]::GetTempPath()) ('genshin-go-memory-' + [guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Path $DataDir -Force | Out-Null
    $createdDataDir = [IO.Path]::GetFullPath($DataDir)
} else {
    $DataDir = [IO.Path]::GetFullPath($DataDir)
}
if ($env:LOCALAPPDATA) {
    $liveDataDir = [IO.Path]::GetFullPath((Join-Path $env:LOCALAPPDATA 'Genshin-Go')) # live-ok: 仅用于拒绝真实目录
    if ($DataDir.Equals($liveDataDir, [StringComparison]::OrdinalIgnoreCase)) {
        throw "拒绝把用户真实数据目录用作采样数据目录：$DataDir。请改用 -DataDir 指定隔离目录，或省略参数由脚本新建临时目录"
    }
}

$previousEnv = @{}
foreach ($name in @('GENSHIN_GO_DATA_DIR', 'GENSHIN_GO_ENCYCLOPEDIA_URL', 'GENSHIN_GO_ENCYCLOPEDIA_AUTO_REFRESH', 'GENSHIN_GO_IMAGE_CACHE_ORIGIN', 'GENSHIN_GO_GAME_DATA', 'GENSHIN_GO_PLUGIN_CATALOG')) {
    $previousEnv[$name] = [Environment]::GetEnvironmentVariable($name)
}
$env:GENSHIN_GO_DATA_DIR = $DataDir
$env:GENSHIN_GO_ENCYCLOPEDIA_URL = 'http://127.0.0.1:9/encyclopedia-v3.json'
$env:GENSHIN_GO_ENCYCLOPEDIA_AUTO_REFRESH = 'off'
$env:GENSHIN_GO_IMAGE_CACHE_ORIGIN = ''
$env:GENSHIN_GO_GAME_DATA = Join-Path $repository 'assets' 'game-data-v2.json'
$env:GENSHIN_GO_PLUGIN_CATALOG = Join-Path $repository 'tests' 'data' 'plugin-catalog.json'

$started = [DateTime]::UtcNow
$process = Start-Process -FilePath $app -PassThru
try {
    # Time to the first top-level window: the launcher's cold-start proxy.
    $firstWindowMs = -1
    for ($i = 0; $i -lt 400; $i++) {
        $process.Refresh()
        if ($process.HasExited) { throw "应用提前退出（退出码 $($process.ExitCode)）" }
        if ($process.MainWindowHandle -ne [IntPtr]::Zero) {
            $firstWindowMs = [int]([DateTime]::UtcNow - $started).TotalMilliseconds
            break
        }
        Start-Sleep -Milliseconds 25
    }

    $samples = [Collections.Generic.List[object]]::new()
    $deadline = [DateTime]::UtcNow.AddSeconds($Seconds)
    while ([DateTime]::UtcNow -lt $deadline) {
        Start-Sleep -Milliseconds $IntervalMs
        $process.Refresh()
        if ($process.HasExited) { throw "应用提前退出（退出码 $($process.ExitCode)）" }
        $samples.Add([pscustomobject]@{
                TimeMs        = [int](([DateTime]::UtcNow - $deadline.AddSeconds(-$Seconds)).TotalMilliseconds)
                WorkingSetMB  = [Math]::Round($process.WorkingSet64 / 1MB, 1)
                PrivateMB     = [Math]::Round($process.PrivateMemorySize64 / 1MB, 1)
                PrivateCommitMB = [Math]::Round($process.PagedMemorySize64 / 1MB, 1)
            })
    }
    # Steady state: the last third of the run, after first frame and first loads.
    $steady = $samples | Select-Object -Last ([Math]::Max(4, [int]($samples.Count / 3)))
    $summary = [pscustomobject]@{
        Label            = $Label
        Samples          = $samples.Count
        FirstWindowMs    = $firstWindowMs
        PeakWorkingSetMB = ($samples | Measure-Object WorkingSetMB -Maximum).Maximum
        PeakPrivateMB    = ($samples | Measure-Object PrivateMB -Maximum).Maximum
        SteadyWorkingSetMB = [Math]::Round(($steady | Measure-Object WorkingSetMB -Average).Average, 1)
        SteadyPrivateMB  = [Math]::Round(($steady | Measure-Object PrivateMB -Average).Average, 1)
        MaxPrivateCommitMB = ($samples | Measure-Object PrivateCommitMB -Maximum).Maximum
        DataDir          = $DataDir
    }
    $summary | Format-List
    $samples | Format-Table -AutoSize | Out-String -Width 120 | Write-Host
} finally {
    if (-not $process.HasExited) { $process.Kill() ; $process.WaitForExit(5000) | Out-Null }
    foreach ($name in $previousEnv.Keys) {
        if ($null -eq $previousEnv[$name]) {
            Remove-Item -LiteralPath "Env:$name" -ErrorAction SilentlyContinue
        } else {
            [Environment]::SetEnvironmentVariable($name, $previousEnv[$name])
        }
    }
    if ($createdDataDir) {
        $tempRoot = [IO.Path]::TrimEndingDirectorySeparator((Get-Item -LiteralPath ([IO.Path]::GetTempPath())).FullName)
        $resolved = Get-Item -LiteralPath $createdDataDir -Force
        if (-not $resolved.PSIsContainer -or $resolved.FullName -ne $createdDataDir -or
            $resolved.Parent.FullName -ne $tempRoot -or
            ($resolved.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
            throw "无法确认采样数据位于临时目录下：$createdDataDir"
        }
        Remove-Item -LiteralPath $resolved.FullName -Recurse -Force
    }
}
