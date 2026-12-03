#requires -Version 7.2
<#
.SYNOPSIS
    Publishes the committed encyclopedia data pack to the `genshin-db` release.

.DESCRIPTION
    Revalidates the format, metadata, category counts, minimum entry thresholds
    and content checksum, then previews the target and SHA256 without changing
    GitHub unless `-Apply` is supplied. The asset name is always
    `encyclopedia.json` so the launcher can use a stable download URL.

.PARAMETER Path
    Document to publish. Defaults to `assets/encyclopedia.json` and must use the
    stable `encyclopedia.json` file name.

.PARAMETER Apply
    Actually create/update the release asset on GitHub.
#>
[CmdletBinding()]
param(
    [string]$Path = (Join-Path $PSScriptRoot '..' 'assets' 'encyclopedia.json'),
    [switch]$Apply
)

$ErrorActionPreference = 'Stop'

. (Join-Path $PSScriptRoot 'encyclopedia.ps1')

$repo = 'IannTao/genshin-go'
$tag = 'genshin-db'
$assetName = 'encyclopedia.json'

$resolved = (Resolve-Path -LiteralPath $Path).Path
if ([IO.Path]::GetFileName($resolved) -ne $assetName) {
    throw "待发布的游戏资料包必须命名为 $assetName：$resolved"
}

$document = Read-EncyclopediaJson -Path $resolved
Test-EncyclopediaDocument -Document $document -EnforceMinimums
if (-not (Test-EncyclopediaChecksum -Path $resolved)) {
    throw "游戏资料包校验和不符：$resolved"
}

$fileHash = (Get-FileHash -LiteralPath $resolved -Algorithm SHA256).Hash.ToLowerInvariant()
Write-Host ("待发布：{0}" -f $resolved)
Write-Host ("格式：{0} v{1}" -f $document.format, $document.version)
Write-Host ("游戏版本：{0}" -f $document.gameVersion)
Write-Host ("来源版本：{0}" -f $document.sourceRevision)
Write-Host ("生成时间：{0}" -f $document.generatedAt)
Write-Host ("内容校验和：{0}" -f $document.checksum)
Write-Host ("SHA256：{0}" -f $fileHash)
foreach ($spec in $EncyclopediaCategories) {
    Write-Host ("{0}：{1}" -f $spec.Label, $document.counts.($spec.Name))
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
        & gh release create $tag --repo $repo --title '游戏资料包' --notes 'genshin-db 简体中文游戏资料包；覆盖角色、天赋、命座、武器、圣遗物、材料、秘境、敌人、成就、成就合辑、食物与合成。'
        if ($LASTEXITCODE -ne 0) {
            throw "创建 $tag 发布失败（退出码 $LASTEXITCODE）"
        }
    }
    & gh release upload $tag $resolved --repo $repo --clobber
    if ($LASTEXITCODE -ne 0) {
        throw "上传 $assetName 失败（退出码 $LASTEXITCODE）"
    }
    $uploaded = (& gh release view $tag --repo $repo --json assets --jq ".assets[] | select(.name == `"$assetName`") | .name" |
        Select-Object -Last 1)
    if ($LASTEXITCODE -ne 0 -or "$uploaded".Trim() -ne $assetName) {
        throw "回读 $tag 发布资产失败（退出码 $LASTEXITCODE）"
    }
    Write-Host ("已上传：{0} -> {1} 的 {2}" -f $assetName, $tag, $repo)
}
finally {
    Pop-Location
}
