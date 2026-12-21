#requires -Version 7.2
param(
    [string]$AppPath = '',
    [int]$Seconds = 15,
    [int]$IntervalMs = 250,
    [string]$Label = 'app',
    [string]$DataDir,
    [string]$ArchivePath,
    [string]$ReportPath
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
#   APPDATA                                 <DataDir>/roaming (isolated NSH logs/data)
#   GENSHIN_GO_ENCYCLOPEDIA_URL             loopback dead port: never downloads
#   GENSHIN_GO_ENCYCLOPEDIA_AUTO_REFRESH    off: no background refresh
#   GENSHIN_GO_IMAGE_CACHE_ORIGIN           empty: built-in placeholder icons only
#   GENSHIN_GO_GAME_DATA                    repository snapshot (no GitHub fetch)
#   GENSHIN_GO_PLUGIN_CATALOG               repository fixture (no GitHub fetch)
#   GENSHIN_GO_APP_UPDATE_AUTO_CHECK        off: no background update check
$repository = Split-Path -Parent $PSScriptRoot
if ([string]::IsNullOrWhiteSpace($AppPath)) {
    throw '请用 -AppPath 指定 nsh package 生成的 Genshin-Go.exe（例如 <输出目录>\Genshin-Go\Genshin-Go.exe）'
}
$app = [IO.Path]::GetFullPath($AppPath)
if (-not (Test-Path -LiteralPath $app -PathType Leaf)) { throw "未找到应用：$app" }
$archive = $null
if (-not [string]::IsNullOrWhiteSpace($ArchivePath)) {
    $archiveFile = [IO.Path]::GetFullPath($ArchivePath)
    if (-not (Test-Path -LiteralPath $archiveFile -PathType Leaf)) {
        throw "未找到打包压缩包：$archiveFile"
    }
    $archive = Get-Item -LiteralPath $archiveFile
}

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
    if ($DataDir.Equals($liveDataDir, [StringComparison]::OrdinalIgnoreCase) -or
        $DataDir.StartsWith($liveDataDir + '\', [StringComparison]::OrdinalIgnoreCase)) {
        throw "拒绝把用户真实数据目录或其子目录用作采样数据目录：$DataDir。请改用 -DataDir 指定隔离目录，或省略参数由脚本新建临时目录"
    }
}
$isolatedAppData = Join-Path $DataDir 'roaming'
New-Item -ItemType Directory -Path $isolatedAppData -Force | Out-Null

$previousEnv = @{}
foreach ($name in @('GENSHIN_GO_DATA_DIR', 'APPDATA', 'GENSHIN_GO_ENCYCLOPEDIA_URL', 'GENSHIN_GO_ENCYCLOPEDIA_AUTO_REFRESH', 'GENSHIN_GO_IMAGE_CACHE_ORIGIN', 'GENSHIN_GO_GAME_DATA', 'GENSHIN_GO_PLUGIN_CATALOG', 'GENSHIN_GO_APP_UPDATE_AUTO_CHECK')) {
    $previousEnv[$name] = [Environment]::GetEnvironmentVariable($name)
}
$env:GENSHIN_GO_DATA_DIR = $DataDir
$env:APPDATA = $isolatedAppData
$env:GENSHIN_GO_ENCYCLOPEDIA_URL = 'http://127.0.0.1:9/encyclopedia-v3.json'
$env:GENSHIN_GO_ENCYCLOPEDIA_AUTO_REFRESH = 'off'
$env:GENSHIN_GO_IMAGE_CACHE_ORIGIN = ''
$env:GENSHIN_GO_GAME_DATA = Join-Path $repository 'assets' 'game-data-v2.json'
$env:GENSHIN_GO_PLUGIN_CATALOG = Join-Path $repository 'tests' 'data' 'plugin-catalog.json'
$env:GENSHIN_GO_APP_UPDATE_AUTO_CHECK = 'off'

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
    if ($firstWindowMs -lt 0) { throw "应用未在 10 秒内打开首个窗口" }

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
    $steadyPrivate = @($steady | ForEach-Object { [double]$_.PrivateMB })
    $summary = [pscustomobject]@{
        Label            = $Label
        Samples          = $samples.Count
        FirstWindowMs    = $firstWindowMs
        PeakWorkingSetMB = ($samples | Measure-Object WorkingSetMB -Maximum).Maximum
        PeakPrivateMB    = ($samples | Measure-Object PrivateMB -Maximum).Maximum
        SteadyWorkingSetMB = [Math]::Round(($steady | Measure-Object WorkingSetMB -Average).Average, 1)
        SteadyPrivateMB  = [Math]::Round(($steady | Measure-Object PrivateMB -Average).Average, 1)
        SteadyPrivateMinMB = ($steadyPrivate | Measure-Object -Minimum).Minimum
        SteadyPrivateMaxMB = ($steadyPrivate | Measure-Object -Maximum).Maximum
        MaxPrivateCommitMB = ($samples | Measure-Object PrivateCommitMB -Maximum).Maximum
        ArchiveSizeMiB   = if ($null -ne $archive) { [Math]::Round($archive.Length / 1MB, 2) } else { $null }
        ArchiveSizeBytes = if ($null -ne $archive) { [long]$archive.Length } else { $null }
        ArchivePath      = if ($null -ne $archive) { $archive.FullName } else { $null }
        DataDir          = $DataDir
    }
    $summary | Format-List
    $samples | Format-Table -AutoSize | Out-String -Width 120 | Write-Host
    if (-not [string]::IsNullOrWhiteSpace($ReportPath)) {
        $reportFile = [IO.Path]::GetFullPath($ReportPath)
        $reportDirectory = Split-Path -Parent $reportFile
        if (-not (Test-Path -LiteralPath $reportDirectory -PathType Container)) {
            New-Item -ItemType Directory -Path $reportDirectory -Force | Out-Null
        }
        [IO.File]::WriteAllText($reportFile, ($summary | ConvertTo-Json -Depth 4) + "`n", [Text.UTF8Encoding]::new($false))
        Write-Host "采样报告：$reportFile"
    }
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
