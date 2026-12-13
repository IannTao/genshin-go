#requires -Version 7.2
param(
    [Parameter(Mandatory = $true)]
    [string]$ZipPath
)

$ErrorActionPreference = 'Stop'

. (Join-Path $PSScriptRoot 'package-layout.ps1')

# Assemble one runnable Windows nightly: the NSH-packaged launcher (runner plus
# its bundle) with the in-game agent staged at GenshinGoAgent/GenshinGoAgent.dll.
# Both builds are release builds and any failure fails the caller.

$repository = Split-Path -Parent $PSScriptRoot
$zip = [IO.Path]::GetFullPath($ZipPath)
$outputRoot = Join-Path ([IO.Path]::GetDirectoryName($zip)) ('nightly-' + [guid]::NewGuid().ToString('N'))
$appName = $PackageLayoutAppRoot

# `nsh package` builds its generated runner in `.nsh/rust`, a workspace of its
# own, so this repository's `[profile.release]` does not reach it: the release
# settings go to that cargo run through Cargo's profile overrides instead.
# `panic = "abort"` stays off there because NSH draws its component error
# boundaries with `catch_unwind`.
$releaseOverrides = [ordered]@{
    CARGO_PROFILE_RELEASE_OPT_LEVEL   = 's'
    CARGO_PROFILE_RELEASE_LTO          = 'fat'
    CARGO_PROFILE_RELEASE_CODEGEN_UNITS = '1'
    CARGO_PROFILE_RELEASE_STRIP        = 'symbols'
}
$previousOverrides = @{}
Push-Location $repository
try {
    foreach ($name in $releaseOverrides.Keys) {
        $previousOverrides[$name] = [Environment]::GetEnvironmentVariable($name, 'Process')
        [Environment]::SetEnvironmentVariable($name, $releaseOverrides[$name], 'Process')
    }

    New-Item -ItemType Directory -Path $outputRoot -Force | Out-Null
    $appDir = Join-Path $outputRoot $appName

    Write-Host '构建 NSH 应用（release，含启动器）'
    nsh package --target windows -o $outputRoot
    if ($LASTEXITCODE -ne 0) { throw "nsh package 失败（退出码 $LASTEXITCODE）" }
    $launcher = Join-Path $appDir "$appName.exe"
    if (-not (Test-Path -LiteralPath $launcher -PathType Leaf)) {
        throw "未找到启动器构建产物：$launcher"
    }
    # The NSH package also writes a same-name zip; the nightly zip replaces it.
    Remove-Item -LiteralPath (Join-Path $outputRoot "$appName.zip") -Force -ErrorAction SilentlyContinue

    Write-Host '构建游戏内代理（release）'
    ./scripts/build-agent.ps1 -Release -Destination $appDir
    $agent = Join-Path $appDir 'GenshinGoAgent' 'GenshinGoAgent.dll'
    if (-not (Test-Path -LiteralPath $agent -PathType Leaf)) {
        throw "未找到代理构建产物：$agent"
    }

    if (Test-Path -LiteralPath $zip -PathType Leaf) { Remove-Item -LiteralPath $zip -Force }
    Compress-Archive -LiteralPath $appDir -DestinationPath $zip -Force

    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $archive = [IO.Compression.ZipFile]::OpenRead($zip)
    try {
        $entries = @($archive.Entries | ForEach-Object { $_.FullName.Replace('\', '/') })
        $requiredEntries = @(
            (Get-PackageEntryPath $PackageLayoutRequiredFiles.Launcher),
            (Get-PackageEntryPath $PackageLayoutRequiredFiles.Agent))
        foreach ($required in $requiredEntries) {
            if ($entries -notcontains $required) { throw "nightly zip 缺少 $required" }
        }
        Write-Host "已生成 $zip"
        $entries | Sort-Object
    } finally {
        $archive.Dispose()
    }
} finally {
    Pop-Location
    foreach ($name in $previousOverrides.Keys) {
        [Environment]::SetEnvironmentVariable($name, $previousOverrides[$name], 'Process')
    }
    if (Test-Path -LiteralPath $outputRoot) { Remove-Item -LiteralPath $outputRoot -Recurse -Force }
}
