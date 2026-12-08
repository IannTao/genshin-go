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
# working set and private bytes are comparable between builds.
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

if ([string]::IsNullOrWhiteSpace($DataDir)) {
    $DataDir = Join-Path ([IO.Path]::GetTempPath()) ('genshin-go-memory-' + [guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Path $DataDir -Force | Out-Null
}

$env:GENSHIN_GO_DATA_DIR = $DataDir
$env:GENSHIN_GO_ENCYCLOPEDIA_URL = 'http://127.0.0.1:9/encyclopedia.json'
$env:GENSHIN_GO_ENCYCLOPEDIA_AUTO_REFRESH = 'off'
$env:GENSHIN_GO_IMAGE_CACHE_ORIGIN = ''
$env:GENSHIN_GO_GAME_DATA = Join-Path $repository 'assets' 'game-data.json'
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
}
