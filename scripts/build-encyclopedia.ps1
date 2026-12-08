#requires -Version 7.2
<#
.SYNOPSIS
    Projects the enabled genshin-db categories into the compact Chinese
    encyclopedia data pack consumed by the launcher.

.DESCRIPTION
    The upstream source is a checkout of https://github.com/theBowja/genshin-db
    (main). Only the twelve in-scope ChineseSimplified folders are projected.
    Stories, CVs, image URLs and raw rich-text fields are dropped; internal IDs,
    GOOD keys, version numbers, growth stats and curves are kept for silent
    cross-module lookup.

.PARAMETER SourcePath
    Root of the genshin-db checkout (the directory containing `src/data`).

.PARAMETER OutputPath
    Destination document. Defaults to `assets/encyclopedia.json`.

.PARAMETER GameVersion
    Game version recorded in the published document, for example `7.2`.

.PARAMETER SourceRevision
    Upstream revision. Defaults to the checkout's `git rev-parse HEAD`.

.PARAMETER GeneratedAt
    Optional RFC 3339 generation timestamp. Defaults to the current UTC time.

.PARAMETER AchievementCatalogPath
    Existing achievement catalog used as the version fallback when upstream
    omits a version. Defaults to `assets/achievement-catalog-zh-cn.json`.
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory)]
    [string]$SourcePath,
    [string]$OutputPath = (Join-Path $PSScriptRoot '..' 'assets' 'encyclopedia.json'),
    [Parameter(Mandatory)]
    [string]$GameVersion,
    [string]$SourceRevision = '',
    [string]$GeneratedAt = (Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ssZ'),
    [string]$AchievementCatalogPath = (Join-Path $PSScriptRoot '..' 'assets' 'achievement-catalog-zh-cn.json'),
    [string]$GrowthRulesPath = (Join-Path $PSScriptRoot 'growth-rules.json')
)

$ErrorActionPreference = 'Stop'

. (Join-Path $PSScriptRoot 'encyclopedia.ps1')

function Get-SourceVersionMap {
    param([string]$Category)
    $path = Join-Path $dataRoot 'version' "$Category.json"
    if (Test-Path -LiteralPath $path -PathType Leaf) {
        return Read-EncyclopediaJson -Path $path
    }
    return $null
}

function Get-VersionForSlug {
    param($VersionMap, [string]$Slug)
    if ($null -eq $VersionMap) {
        return ''
    }
    $property = $VersionMap.PSObject.Properties[$Slug]
    if ($null -eq $property) {
        return ''
    }
    return [string]$property.Value
}

function Get-EnglishName {
    param([string]$DataRoot, [string]$Category, [string]$Slug)
    $path = Join-Path $DataRoot 'English' $Category "$Slug.json"
    if (-not (Test-Path -LiteralPath $path -PathType Leaf)) {
        return ''
    }
    return [string](Read-EncyclopediaJson -Path $path).name
}

function Set-EntryField {
    param($Entry, [string]$Name, $Value)
    $Entry | Add-Member -NotePropertyName $Name -NotePropertyValue $Value -Force
}

function Get-ProjectedGoodKey {
    param([string]$Category, [string]$DataRoot, $Source, [string]$Slug, $MaterialGoodKeys)
    $englishName = Get-EnglishName -DataRoot $DataRoot -Category $Category -Slug $Slug
    switch ($Category) {
        'characters' {
            if ($Slug -in @('aether', 'lumine')) {
                return 'Traveler'
            }
            return Get-EncyclopediaGoodKey $englishName
        }
        'materials' {
            if ($null -ne $Source.id -and $MaterialGoodKeys.ContainsKey([string]$Source.id)) {
                return [string]$MaterialGoodKeys[[string]$Source.id]
            }
            return Get-EncyclopediaGoodKey $englishName
        }
        { $_ -in @('weapons', 'artifacts') } {
            return Get-EncyclopediaGoodKey $englishName
        }
        default {
            return ''
        }
    }
}

$sourceRoot = (Resolve-Path -LiteralPath $SourcePath).Path
$dataRoot = Join-Path $sourceRoot 'src' 'data'
$chineseRoot = Join-Path $dataRoot 'ChineseSimplified'
if (-not (Test-Path -LiteralPath $chineseRoot -PathType Container)) {
    throw "上游 genshin-db 缺少简中数据目录：$chineseRoot"
}
foreach ($required in 'stats', 'curve', 'version') {
    $requiredPath = Join-Path $dataRoot $required
    if (-not (Test-Path -LiteralPath $requiredPath -PathType Container)) {
        throw "上游 genshin-db 缺少 $required 目录：$requiredPath"
    }
}

if ([string]::IsNullOrWhiteSpace($GameVersion)) {
    throw '请使用 -GameVersion 指定游戏版本'
}
if ([string]::IsNullOrWhiteSpace($SourceRevision)) {
    try {
        $SourceRevision = (& git -C $sourceRoot rev-parse HEAD 2>$null | Select-Object -First 1).Trim()
    }
    catch {
        $SourceRevision = ''
    }
}
if ([string]::IsNullOrWhiteSpace($SourceRevision)) {
    throw '无法从上游仓库确定 sourceRevision，请使用 -SourceRevision 指定'
}
if ([string]::IsNullOrWhiteSpace($GeneratedAt)) {
    throw '请使用 -GeneratedAt 指定生成时间'
}

$materialGoodKeys = @{}
$materialMapPath = Join-Path $PSScriptRoot '..' 'assets' 'growth-material-good-keys.json'
if (Test-Path -LiteralPath $materialMapPath -PathType Leaf) {
    $materialMap = Read-EncyclopediaJson -Path $materialMapPath
    foreach ($property in $materialMap.PSObject.Properties) {
        $materialGoodKeys[$property.Name] = [string]$property.Value
    }
}

if (-not (Test-Path -LiteralPath $GrowthRulesPath -PathType Leaf)) {
    throw "缺少养成规则：$GrowthRulesPath"
}
$growthRules = Read-EncyclopediaJson -Path $GrowthRulesPath

$fallbackById = @{}
if (Test-Path -LiteralPath $AchievementCatalogPath -PathType Leaf) {
    $catalog = Read-EncyclopediaJson -Path $AchievementCatalogPath
    foreach ($fallback in @($catalog.entries)) {
        $fallbackId = [string]$fallback.id
        if (-not $fallbackById.ContainsKey($fallbackId)) {
            $fallbackById[$fallbackId] = $fallback
        }
    }
}

$stats = [ordered]@{}
foreach ($statCategory in $EncyclopediaStatCategories) {
    $statPath = Join-Path $dataRoot 'stats' "$statCategory.json"
    if (-not (Test-Path -LiteralPath $statPath -PathType Leaf)) {
        throw "上游 genshin-db 缺少 stats/$statCategory.json"
    }
    $stats[$statCategory] = ConvertTo-EncyclopediaProjection (Read-EncyclopediaJson -Path $statPath)
}

$curves = [ordered]@{}
foreach ($curveCategory in $EncyclopediaCurveCategories) {
    $curvePath = Join-Path $dataRoot 'curve' "$curveCategory.json"
    if (-not (Test-Path -LiteralPath $curvePath -PathType Leaf)) {
        throw "上游 genshin-db 缺少 curve/$curveCategory.json"
    }
    $curves[$curveCategory] = ConvertTo-EncyclopediaProjection (Read-EncyclopediaJson -Path $curvePath)
}

$sections = [ordered]@{}
$counts = [ordered]@{}
$missingAchievementVersions = 0
foreach ($spec in $EncyclopediaCategories) {
    $categoryRoot = Join-Path $chineseRoot $spec.Name
    if (-not (Test-Path -LiteralPath $categoryRoot -PathType Container)) {
        throw "上游 genshin-db 缺少分类目录：$($spec.Name)"
    }
    $files = @(Get-ChildItem -LiteralPath $categoryRoot -Filter '*.json' -File | Sort-Object Name)
    if ($files.Count -eq 0) {
        throw "上游 genshin-db 分类为空：$($spec.Name)"
    }
    $versionMap = Get-SourceVersionMap -Category $spec.Name
    $entries = [Collections.Generic.List[object]]::new()
    foreach ($file in $files) {
        $slug = [IO.Path]::GetFileNameWithoutExtension($file.Name)
        $source = Read-EncyclopediaJson -Path $file.FullName
        $version = Get-VersionForSlug -VersionMap $versionMap -Slug $slug

        if ($spec.Name -eq 'achievements') {
            $ids = @($source.id | ForEach-Object { [int64]$_ })
            $stageCount = [int]$source.stages
            if ($ids.Count -eq 0 -or $ids.Count -ne $stageCount) {
                throw "成就 ID 与阶段数不一致：$slug（ID $($ids.Count) / 阶段 $stageCount）"
            }
            for ($stageNumber = 1; $stageNumber -le $stageCount; $stageNumber++) {
                $stage = $source.("stage$stageNumber")
                if ($null -eq $stage) {
                    throw "成就缺少阶段数据：$slug · 第 $stageNumber 阶段"
                }
                $stageId = $ids[$stageNumber - 1]
                $stageFallback = if ($fallbackById.ContainsKey([string]$stageId)) {
                    $fallbackById[[string]$stageId]
                }
                else {
                    $null
                }
                $stageVersion = $version
                if ([string]::IsNullOrWhiteSpace($stageVersion) -and $null -ne $stageFallback) {
                    $stageVersion = [string]$stageFallback.version
                }
                if ([string]::IsNullOrWhiteSpace($stageVersion)) {
                    $missingAchievementVersions++
                }
                $hidden = if ($null -ne $source.PSObject.Properties['isHidden']) {
                    [bool]$source.isHidden
                }
                elseif ($null -ne $stageFallback) {
                    [bool]$stageFallback.hidden
                }
                else {
                    $false
                }
                $reward = 0
                if ($null -ne $stage.reward -and [int]$stage.reward.id -eq 201) {
                    $reward = [int]$stage.reward.count
                }
                elseif ($null -ne $stageFallback) {
                    $reward = [int]$stageFallback.reward
                }
                $achievement = [ordered]@{
                    id                   = $stageId
                    name                 = [string]$source.name
                    title                = [string]$stage.title
                    description          = ([string]$stage.description).Replace('{param0}', [string][int]$stage.progress)
                    category             = [int]$source.achievementGroupId
                    version              = $stageVersion
                    reward               = $reward
                    hidden               = $hidden
                    stage                = [ordered]@{
                        first_id = $ids[0]
                        number   = $stageNumber
                        target   = [int]$stage.progress
                    }
                    slug                 = $slug
                    ids                  = $ids
                    achievementGroupName = [string]$source.achievementGroupName
                    sortOrder            = [int]$source.sortOrder
                    stages               = $stageCount
                }
                if ($null -ne $stage.PSObject.Properties['ps5title']) {
                    $achievement['ps5title'] = [string]$stage.ps5title
                }
                $entries.Add([pscustomobject]$achievement)
            }
            continue
        }

        $entry = ConvertTo-EncyclopediaProjection $source
        Set-EntryField -Entry $entry -Name 'slug' -Value $slug
        Set-EntryField -Entry $entry -Name 'version' -Value $version
        $goodKey = Get-ProjectedGoodKey -Category $spec.Name -DataRoot $dataRoot -Source $source -Slug $slug -MaterialGoodKeys $materialGoodKeys
        if (-not [string]::IsNullOrWhiteSpace($goodKey)) {
            Set-EntryField -Entry $entry -Name 'goodKey' -Value $goodKey
        }
        if ($spec.Name -eq 'weapons' -and $null -ne $source.PSObject.Properties['effectTemplateRaw']) {
            $effectTemplate = [regex]::Replace([string]$source.effectTemplateRaw, '<[^>]+>', '')
            Set-EntryField -Entry $entry -Name 'effectTemplate' -Value $effectTemplate
        }
        $entries.Add($entry)
    }

    $sections[$spec.Name] = $entries.ToArray()
    $counts[$spec.Name] = $entries.Count
}

$document = [ordered]@{}
$document['format'] = $EncyclopediaFormat
$document['version'] = $EncyclopediaVersion
$document['gameVersion'] = $GameVersion
$document['sourceRevision'] = $SourceRevision
$document['generatedAt'] = $GeneratedAt
$document['counts'] = $counts
foreach ($spec in $EncyclopediaCategories) {
    $document[$spec.Name] = $sections[$spec.Name]
}
$document['stats'] = $stats
$document['curves'] = $curves
$document['growth'] = ConvertTo-EncyclopediaGrowth `
    -Characters $sections['characters'] `
    -Talents $sections['talents'] `
    -Weapons $sections['weapons'] `
    -Rules $growthRules

Test-EncyclopediaDocument -Document $document
Write-EncyclopediaDocument -Document $document -Path $OutputPath
if ([IO.Path]::GetFullPath($OutputPath) -eq [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..' 'assets' 'encyclopedia.json'))) {
    & (Join-Path $PSScriptRoot 'compress-assets.ps1') -Only encyclopedia
}

Write-Host ("已生成游戏资料包：{0}" -f ([IO.Path]::GetFullPath($OutputPath)))
foreach ($spec in $EncyclopediaCategories) {
    Write-Host ("{0}：{1}" -f $spec.Label, $counts[$spec.Name])
}
if ($missingAchievementVersions -gt 0) {
    Write-Warning ("{0} 条成就缺少上游与兜底版本号，已保留空版本" -f $missingAchievementVersions)
}
