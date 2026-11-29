#requires -Version 7.2
<#
.SYNOPSIS
    Publishes the committed game data tables to the `game-data` GitHub release.

.DESCRIPTION
    Validates the committed document, then uploads it as the stable
    `game-data.json` release asset used by the launcher runtime. Preview the
    target and checksum without changing GitHub unless `-Apply` is supplied.

.PARAMETER Path
    Document to publish. Defaults to `assets/game-data.json`.

.PARAMETER Apply
    Actually create/update the release asset on GitHub.
#>
[CmdletBinding()]
param(
    [string]$Path = (Join-Path $PSScriptRoot '..' 'assets' 'game-data.json'),
    [switch]$Apply
)

$ErrorActionPreference = 'Stop'
$repo = 'IannTao/genshin-go'
$tag = 'game-data'

$resolved = (Resolve-Path -LiteralPath $Path).Path
$document = Get-Content -Raw -Encoding utf8 -LiteralPath $resolved | ConvertFrom-Json

if ($document.format -ne 'genshin-go-game-data' -or $document.version -ne 1) {
    throw "不是受支持的游戏数据表：$resolved"
}
if ([string]::IsNullOrWhiteSpace([string]$document.sourceRevision)) {
    throw "游戏数据表缺少 sourceRevision：$resolved"
}
if ([string]::IsNullOrWhiteSpace([string]$document.gameVersion)) {
    throw "游戏数据表缺少 gameVersion：$resolved"
}
$counts = $document.counts
$tables = @(
    @{ Name = 'weapons'; Label = '武器'; Count = $counts.weapons; Minimum = 200 },
    @{ Name = 'artifacts'; Label = '圣遗物'; Count = $counts.artifacts; Minimum = 3000 },
    @{ Name = 'affixes'; Label = '词条'; Count = $counts.affixes; Minimum = 200 },
    @{ Name = 'characters'; Label = '角色'; Count = $counts.characters; Minimum = 100 },
    @{ Name = 'skills'; Label = '技能'; Count = $counts.skills; Minimum = 100 }
)
foreach ($table in $tables) {
    $actual = ($document.($table.Name).PSObject.Properties | Measure-Object).Count
    if ($table.Count -ne $actual -or $actual -lt $table.Minimum) {
        throw ("{0}目录不完整：声明 {1}，实际 {2}，最低 {3}" -f
            $table.Label, $table.Count, $actual, $table.Minimum)
    }
}

$hash = (Get-FileHash -LiteralPath $resolved -Algorithm SHA256).Hash
Write-Host ("待发布：{0}" -f $resolved)
Write-Host ("游戏版本：{0}" -f $document.gameVersion)
Write-Host ("来源版本：{0}" -f $document.sourceRevision)
Write-Host ("SHA256：{0}" -f $hash)
foreach ($table in $tables) {
    Write-Host ("{0}：{1}" -f $table.Label, $table.Count)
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
        & gh release create $tag --repo $repo --title '游戏数据表' --notes '内置抓包使用的自托管游戏数据表；每个游戏版本更新此发布中的 game-data.json。'
        if ($LASTEXITCODE -ne 0) { throw "创建 $tag 发布失败（退出码 $LASTEXITCODE）" }
    }
    & gh release upload $tag $resolved --repo $repo --clobber
    if ($LASTEXITCODE -ne 0) { throw "上传 game-data.json 失败（退出码 $LASTEXITCODE）" }
    & gh release view $tag --repo $repo --json assets --jq '.assets[] | select(.name == "game-data.json") | .name'
    if ($LASTEXITCODE -ne 0) { throw "回读 $tag 发布资产失败（退出码 $LASTEXITCODE）" }
}
finally {
    Pop-Location
}
