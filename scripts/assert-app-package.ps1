#requires -Version 7.2
# Refuse an app update archive the updater or NSH installer could not accept:
# one root directory, no absolute or traversal paths, no links, and the files
# a runnable Windows TSX package needs (launcher, QuickJS bytecode bundle,
# app metadata manifests, icon and in-game agent). Also checks the packaged
# version so a stale `nsh package` output fails the release before it is
# uploaded.

param(
    [Parameter(Mandatory = $true)]
    [string]$ZipPath,

    [Parameter(Mandatory = $true)]
    [string]$Version
)

$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)

. (Join-Path $PSScriptRoot 'semver.ps1')
. (Join-Path $PSScriptRoot 'package-layout.ps1')
Assert-SemVer -Version $Version

$repository = Split-Path -Parent $PSScriptRoot
$zip = [IO.Path]::GetFullPath($ZipPath)
if (-not (Test-Path -LiteralPath $zip -PathType Leaf)) {
    throw "未找到应用更新包：$zip"
}

$expectedName = "Genshin-Go-$Version-windows-x86_64.zip"
if ([IO.Path]::GetFileName($zip) -ne $expectedName) {
    throw "更新包文件名应为 $expectedName，实际为 $([IO.Path]::GetFileName($zip))"
}

$nshJson = Get-Content -LiteralPath (Join-Path $repository 'nsh.json') -Raw -Encoding UTF8 | ConvertFrom-Json
$expectedId = [string]$nshJson.id
if ([string]::IsNullOrWhiteSpace($expectedId)) { throw 'nsh.json 缺少应用 id' }

$rootName = $PackageLayoutAppRoot
$required = @($PackageLayoutRequiredFiles.Values | ForEach-Object { Get-PackageEntryPath $_ })

function Read-ZipText([IO.Compression.ZipArchive]$Archive, [string]$Name) {
    $entry = $Archive.GetEntry($Name)
    if ($null -eq $entry) { throw "更新包缺少 $Name" }
    if ($entry.Length -gt 1MB) { throw "更新包条目 $Name 异常大（$($entry.Length) 字节）" }
    $stream = $entry.Open()
    try {
        $memory = [IO.MemoryStream]::new()
        try {
            $stream.CopyTo($memory)
            return [Text.Encoding]::UTF8.GetString($memory.ToArray())
        } finally {
            $memory.Dispose()
        }
    } finally {
        $stream.Dispose()
    }
}

Add-Type -AssemblyName System.IO.Compression.FileSystem
$archive = [IO.Compression.ZipFile]::OpenRead($zip)
try {
    if ($archive.Entries.Count -eq 0) { throw '更新包为空' }
    if ($archive.Entries.Count -gt 5000) { throw "更新包条目过多：$($archive.Entries.Count)" }

    $roots = [Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
    $names = [Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
    $entryLengths = @{}
    [long]$totalLength = 0

    foreach ($entry in $archive.Entries) {
        $name = $entry.FullName.Replace('\', '/')
        if ([string]::IsNullOrWhiteSpace($name)) { throw '更新包包含空条目名' }
        if ($name.StartsWith('/') -or $name -match '^[A-Za-z]:') {
            throw "更新包包含绝对路径：$name"
        }
        if (($name -split '/') -contains '..' -or ($name -split '/') -contains '.') {
            throw "更新包包含相对穿越路径：$name"
        }

        $external = [int]$entry.ExternalAttributes
        $unixMode = ($external -shr 16) -band 0xFFFF
        if (($unixMode -band 0xF000) -eq 0xA000) { throw "更新包包含符号链接：$name" }
        if (($external -band 0x400) -ne 0) { throw "更新包包含重解析点：$name" }

        $firstSegment = ($name -split '/')[0]
        if ($firstSegment -ne $rootName) {
            throw "更新包必须只有单一根目录 $rootName/，发现 $firstSegment/"
        }
        [void]$roots.Add($firstSegment)
        if (-not $names.Add($name)) { throw "更新包包含重复条目：$name" }
        $entryLengths[$name] = [long]$entry.Length
        $totalLength += $entry.Length
    }

    if ($roots.Count -ne 1 -or -not $roots.Contains($rootName)) {
        throw "更新包根目录不是唯一的 $rootName/"
    }
    if ($totalLength -gt 2GB) { throw "更新包解压后超过 2 GiB：$totalLength" }

    foreach ($requiredEntry in $required) {
        if (-not $names.Contains($requiredEntry)) { throw "更新包缺少 $requiredEntry" }
    }
    foreach ($key in @('Launcher', 'Bytecode', 'Icon', 'Agent')) {
        $path = Get-PackageEntryPath $PackageLayoutRequiredFiles[$key]
        if ($entryLengths[$path] -le 0) { throw "更新包条目为空：$path" }
    }

    $appInfo = (Read-ZipText $archive "$rootName/nsh/app.json") | ConvertFrom-Json
    if ([string]$appInfo.version -ne $Version) {
        throw "包内 app.json 版本 $($appInfo.version) 与发布版本 $Version 不一致"
    }
    if ([string]$appInfo.id -ne $expectedId) {
        throw "包内 app.json id $($appInfo.id) 与 nsh.json id $expectedId 不一致"
    }

    $updaterInfo = (Read-ZipText $archive "$rootName/nsh/assets/nsh-updater.json") | ConvertFrom-Json
    if ([string]$updaterInfo.version -ne $Version) {
        throw "包内 nsh-updater.json 版本 $($updaterInfo.version) 与发布版本 $Version 不一致"
    }
    if ([string]$updaterInfo.id -ne $expectedId) {
        throw "包内 nsh-updater.json id $($updaterInfo.id) 与 nsh.json id $expectedId 不一致"
    }
} finally {
    $archive.Dispose()
}

Write-Host "更新包结构校验通过：$expectedName（$([math]::Round((Get-Item -LiteralPath $zip).Length / 1MB, 2)) MiB，单一根目录 $rootName/，关键文件齐全，版本 $Version）"
