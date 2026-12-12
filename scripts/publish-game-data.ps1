#requires -Version 7.2
<#
.SYNOPSIS
    Publishes the committed game data tables to the `game-data` GitHub release.

.DESCRIPTION
    Validates the committed version 2 document, then uploads it as the stable
    `game-data-v2.json` release asset used by the current launcher runtime. The
    legacy version 1 document is uploaded beside it so older clients keep
    working; the runtime does not read it. Preview the target and checksums
    without changing GitHub unless `-Apply` is supplied.

.PARAMETER Path
    Version 2 document to publish. Defaults to `assets/game-data-v2.json`.

.PARAMETER LegacyPath
    Optional version 1 document kept for older clients. Defaults to
    `assets/game-data.json`; pass `-SkipLegacy` to omit it.

.PARAMETER SkipLegacy
    Do not upload or validate the legacy version 1 document.

.PARAMETER Apply
    Actually create/update the release assets on GitHub.
#>
[CmdletBinding()]
param(
    [string]$Path = (Join-Path $PSScriptRoot '..' 'assets' 'game-data-v2.json'),
    [string]$LegacyPath = (Join-Path $PSScriptRoot '..' 'assets' 'game-data.json'),
    [switch]$SkipLegacy,
    [switch]$Apply
)

$ErrorActionPreference = 'Stop'
$repo = 'IannTao/genshin-go'
$tag = 'game-data'

function Assert-SealedDocument {
    param([string]$Path)
    $raw = [IO.File]::ReadAllText($Path, [Text.UTF8Encoding]::new($false))
    while ($raw.EndsWith("`n") -or $raw.EndsWith("`r")) {
        $raw = $raw.Substring(0, $raw.Length - 1)
    }
    $marker = ',"checksum":"'
    $index = $raw.LastIndexOf($marker, [StringComparison]::Ordinal)
    if ($index -lt 0 -or -not $raw.EndsWith('"}')) {
        throw "游戏数据表缺少末尾 SHA-256 校验和：$Path"
    }
    $expected = $raw.Substring($index + $marker.Length, 64)
    $payload = $raw.Substring(0, $index) + '}'
    if ($expected -notmatch '^[0-9a-f]{64}$') {
        throw "游戏数据表校验和格式无效：$Path"
    }
    $hasher = [Security.Cryptography.SHA256]::Create()
    try {
        $actual = [Convert]::ToHexString(
            $hasher.ComputeHash([Text.Encoding]::UTF8.GetBytes($payload))
        ).ToLowerInvariant()
    }
    finally {
        $hasher.Dispose()
    }
    if ($actual -ne $expected) {
        throw "游戏数据表 SHA-256 校验失配（期望 $expected，实际 $actual）：$Path"
    }
    return $raw
}

function Assert-TableCount {
    param($Document, [string]$Name, [string]$Label, [int]$Minimum)
    $actual = ($Document.$Name.PSObject.Properties | Measure-Object).Count
    if ($actual -lt $Minimum) {
        throw ("{0}目录不完整：实际 {1}，最低 {2}" -f $Label, $actual, $Minimum)
    }
    return $actual
}

$resolved = (Resolve-Path -LiteralPath $Path).Path
$raw = Assert-SealedDocument -Path $resolved
$document = $raw | ConvertFrom-Json

if ($document.format -ne 'genshin-go-game-data' -or $document.version -ne 2) {
    throw "不是受支持的版本化游戏数据表：$resolved"
}
if ([string]::IsNullOrWhiteSpace([string]$document.sourceRevision)) {
    throw "游戏数据表缺少 sourceRevision：$resolved"
}
if ([string]::IsNullOrWhiteSpace([string]$document.gameVersion)) {
    throw "游戏数据表缺少 gameVersion：$resolved"
}

$tables = @(
    @{ Name = 'characters'; Label = '角色'; Minimum = 100 },
    @{ Name = 'skills'; Label = '技能'; Minimum = 300 },
    @{ Name = 'weapons'; Label = '武器'; Minimum = 200 },
    @{ Name = 'artifacts'; Label = '圣遗物'; Minimum = 1000 },
    @{ Name = 'mainProps'; Label = '主词条'; Minimum = 8 },
    @{ Name = 'subAffixes'; Label = '副词条'; Minimum = 10 },
    @{ Name = 'materials'; Label = '材料'; Minimum = 700 }
)
foreach ($table in $tables) {
    $table.Actual = Assert-TableCount -Document $document `
        -Name $table.Name -Label $table.Label -Minimum $table.Minimum
}

$hash = (Get-FileHash -LiteralPath $resolved -Algorithm SHA256).Hash
Write-Host ("待发布：{0}" -f $resolved)
Write-Host ("游戏版本：{0}" -f $document.gameVersion)
Write-Host ("来源版本：{0}" -f $document.sourceRevision)
Write-Host ("SHA256：{0}" -f $hash)
foreach ($table in $tables) {
    Write-Host ("{0}：{1}" -f $table.Label, $table.Actual)
}

$assets = @($resolved)
$legacy = $null
if (-not $SkipLegacy) {
    $legacy = (Resolve-Path -LiteralPath $LegacyPath).Path
    $legacyDocument = Get-Content -Raw -Encoding utf8 -LiteralPath $legacy | ConvertFrom-Json
    if ($legacyDocument.format -ne 'genshin-go-game-data' -or $legacyDocument.version -ne 1) {
        throw "旧版游戏数据表无效（需保留给旧客户端）：$legacy"
    }
    $legacyHash = (Get-FileHash -LiteralPath $legacy -Algorithm SHA256).Hash
    Write-Host ("旧客户端兼容资产：{0}" -f $legacy)
    Write-Host ("旧资产 SHA256：{0}" -f $legacyHash)
    $assets += $legacy
}

if (-not $Apply) {
    Write-Host "预览完成。确认后加 -Apply 上传到 $repo 的 $tag 发布。"
    return
}

Push-Location (Join-Path $PSScriptRoot '..')
try {
    & gh release view $tag --repo $repo *> $null
    if ($LASTEXITCODE -ne 0) {
        Write-Host "创建 $tag 发布"
        & gh release create $tag --repo $repo --latest=false --title '游戏数据表' --notes '内置抓包使用的自托管游戏数据表；当前运行时读取 game-data-v2.json，旧客户端继续使用 game-data.json。'
        if ($LASTEXITCODE -ne 0) { throw "创建 $tag 发布失败（退出码 $LASTEXITCODE）" }
    }
    & gh release upload $tag @assets --repo $repo --clobber
    if ($LASTEXITCODE -ne 0) { throw "上传游戏数据表失败（退出码 $LASTEXITCODE）" }
    & gh release edit $tag --repo $repo --notes '内置抓包使用的自托管游戏数据表；当前运行时读取 game-data-v2.json，旧客户端继续使用 game-data.json。'
    if ($LASTEXITCODE -ne 0) { throw "更新 $tag 发布说明失败（退出码 $LASTEXITCODE）" }
    $remoteAssets = (& gh release view $tag --repo $repo --json assets | Out-String | ConvertFrom-Json).assets.name
    if ($LASTEXITCODE -ne 0) { throw "回读 $tag 发布资产失败（退出码 $LASTEXITCODE）" }
    foreach ($name in @('game-data-v2.json', 'game-data.json') | Where-Object {
            -not $SkipLegacy -or $_ -ne 'game-data.json'
        }) {
        if ($remoteAssets -notcontains $name) {
            throw "回读 $tag 发布资产缺少 $name"
        }
        Write-Host ("已确认发布资产：{0}" -f $name)
    }
}
finally {
    Pop-Location
}
