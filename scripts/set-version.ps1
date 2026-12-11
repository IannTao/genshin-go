#requires -Version 7.2
# Write one application version into every place that derives from it.
#
# `nsh.json` version/build is the single source of truth. This script mirrors
# its version into the desktop and workbench package manifests plus Cargo.lock
# so `cargo build --locked`, `nsh package`, the release pipeline and the about
# page cannot drift apart. Release jobs run it on a throwaway checkout and
# restore the files afterwards.

param(
    [Parameter(Mandatory = $true)]
    [string]$Version,

    [Parameter(Mandatory = $true)]
    [ValidateRange(1, [long]::MaxValue)]
    [long]$Build
)

$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)

. (Join-Path $PSScriptRoot 'semver.ps1')
Assert-SemVer -Version $Version

$repository = Split-Path -Parent $PSScriptRoot
$utf8 = [Text.UTF8Encoding]::new($false)

function Get-RepositoryPath([string]$RelativePath) {
    return Join-Path $repository $RelativePath
}

function Set-RepositoryText([string]$RelativePath, [string]$Content) {
    [IO.File]::WriteAllText((Get-RepositoryPath $RelativePath), $Content, $utf8)
}

function Get-RepositoryText([string]$RelativePath) {
    return [IO.File]::ReadAllText((Get-RepositoryPath $RelativePath))
}

# `[package]` comes before any dependency table, so the first `version = "..."`
# line after it is the package version (workspace and dependency lines follow).
function Set-CargoPackageVersion([string]$RelativePath, [string]$NewVersion) {
    $lines = (Get-RepositoryText $RelativePath) -split "`n"
    $inPackage = $false
    for ($index = 0; $index -lt $lines.Count; $index++) {
        $line = $lines[$index]
        if ($line -match '^\s*\[package\]\s*$') {
            $inPackage = $true
            continue
        }
        if ($inPackage -and $line -match '^\s*\[') { break }
        if ($inPackage -and $line -match '^(\s*version\s*=\s*")[^"]*(".*)$') {
            $lines[$index] = $Matches[1] + $NewVersion + $Matches[2]
            Set-RepositoryText $RelativePath ($lines -join "`n")
            return
        }
    }
    throw "$RelativePath 中未找到 [package] 的 version 字段"
}

function Set-CargoLockVersion([string]$PackageName, [string]$NewVersion) {
    $relativePath = 'Cargo.lock'
    $pattern = '(?ms)(\[\[package\]\]\r?\nname = "' + [regex]::Escape($PackageName) + '"\r?\nversion = ")[^"]*(")'
    $content = Get-RepositoryText $relativePath
    if (-not [regex]::IsMatch($content, $pattern)) {
        throw "Cargo.lock 中未找到包 $PackageName 的 version 字段"
    }
    $updated = [regex]::Replace($content, $pattern, '${1}' + $NewVersion + '${2}', 1)
    Set-RepositoryText $relativePath $updated
}

Push-Location $repository
try {
    $nshRaw = Get-RepositoryText 'nsh.json'
    $nshUpdated = [regex]::Replace(
        $nshRaw,
        '(?m)^(\s*"version"\s*:\s*")[^"]*(")',
        '${1}' + $Version + '${2}',
        1)
    $nshUpdated = [regex]::Replace(
        $nshUpdated,
        '(?m)^(\s*"build"\s*:\s*)\d+',
        '${1}' + $Build,
        1)
    Set-RepositoryText 'nsh.json' $nshUpdated

    Set-CargoPackageVersion 'apps/desktop/Cargo.toml' $Version
    Set-CargoPackageVersion 'crates/workbench/Cargo.toml' $Version
    Set-CargoLockVersion 'nsh-app-genshin-go' $Version
    Set-CargoLockVersion 'genshin-go-workbench' $Version

    # Read everything back once so a partially rewritten workspace fails here,
    # not in a 20 minute CI build.
    $manifest = (Get-RepositoryText 'nsh.json') | ConvertFrom-Json
    if ([string]$manifest.version -ne $Version) {
        throw "nsh.json version 回读不一致：$($manifest.version) != $Version"
    }
    if ([long]$manifest.build -ne $Build) {
        throw "nsh.json build 回读不一致：$($manifest.build) != $Build"
    }
    $lock = Get-RepositoryText 'Cargo.lock'
    foreach ($package in @('nsh-app-genshin-go', 'genshin-go-workbench')) {
        $match = [regex]::Match(
            $lock,
            '(?ms)\[\[package\]\]\r?\nname = "' + [regex]::Escape($package) + '"\r?\nversion = "([^"]+)"')
        if (-not $match.Success -or $match.Groups[1].Value -ne $Version) {
            throw "Cargo.lock 中 $package 的 version 未同步为 $Version"
        }
    }
} finally {
    Pop-Location
}

Write-Host "已同步应用版本：version=$Version build=$Build（nsh.json、apps/desktop、crates/workbench、Cargo.lock）"
