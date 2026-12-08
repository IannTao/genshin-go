#requires -Version 7.2
<#
.SYNOPSIS
    Projects an upstream Genshin capture catalog into the compact subset the
    launcher downloads at runtime.

.DESCRIPTION
    The upstream catalog is the JSON document produced from stardb-exporter's
    `data/` inputs by the capture-data pipeline. Only the tables used by the
    built-in packet capture are emitted; OCR mappings, descriptions, stories
    and any other unrelated upstream content are dropped.

    The resulting document is written as UTF-8 without a BOM so it can be
    committed under `assets/` and uploaded to the `game-data` GitHub release.

.PARAMETER SourcePath
    Path to the upstream capture catalog (`genshin_scanner_data.json` shape).

.PARAMETER OutputPath
    Destination document. Defaults to `assets/game-data.json`.

.PARAMETER GameVersion
    Game version recorded in the published document, for example `7.2`.

.PARAMETER SourceRevision
    Optional revision override. Defaults to the catalog's `sourceRevision`.

.PARAMETER GeneratedAt
    Optional RFC 3339 generation timestamp. Defaults to the current UTC time.
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory)]
    [string]$SourcePath,
    [string]$OutputPath = (Join-Path $PSScriptRoot '..' 'assets' 'game-data.json'),
    [Parameter(Mandatory)]
    [string]$GameVersion,
    [string]$SourceRevision = '',
    [string]$GeneratedAt = (Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ssZ')
)

$ErrorActionPreference = 'Stop'

function ConvertTo-GoodKey {
    param([string]$Value)
    $builder = [Text.StringBuilder]::new()
    $capitalize = $true
    foreach ($character in $Value.ToCharArray()) {
        if ([char]::IsAsciiLetterOrDigit($character)) {
            if ($capitalize) {
                [void]$builder.Append([char]::ToUpperInvariant($character))
                $capitalize = $false
            }
            else {
                [void]$builder.Append($character)
            }
        }
        elseif ($character -eq ' ') {
            $capitalize = $true
        }
    }
    $builder.ToString()
}

$propertyMap = @{
    Hp               = 'hp'
    HpPercent        = 'hp_'
    Attack           = 'atk'
    AttackPercent    = 'atk_'
    Defense          = 'def'
    DefensePercent   = 'def_'
    ElementalMastery = 'eleMas'
    EnergyRecharge   = 'enerRech_'
    Healing          = 'heal_'
    CritRate         = 'critRate_'
    CritDamage       = 'critDMG_'
    PhysicalDamage   = 'physical_dmg_'
    AnemoDamage      = 'anemo_dmg_'
    GeoDamage        = 'geo_dmg_'
    ElectroDamage    = 'electro_dmg_'
    HydroDamage      = 'hydro_dmg_'
    PyroDamage       = 'pyro_dmg_'
    CryoDamage       = 'cryo_dmg_'
    DendroDamage     = 'dendro_dmg_'
}

$slotMap = @{
    Flower  = 'flower'
    Plume   = 'plume'
    Sands   = 'sands'
    Goblet  = 'goblet'
    Circlet = 'circlet'
}

function SortedEntries {
    param($Map)
    $Map.PSObject.Properties | Sort-Object { [int]$_.Name }
}

function Read-Source {
    param([string]$Path)
    $resolved = (Resolve-Path -LiteralPath $Path).Path
    $document = Get-Content -Raw -LiteralPath $resolved | ConvertFrom-Json
    if ($null -eq $document.capture -or $null -eq $document.mappings) {
        throw "上游目录缺少 capture 或 mappings 段：$resolved"
    }
    $document
}

function LocalizedNames {
    param($Entries)
    $names = @{}
    foreach ($entry in $Entries) {
        $names[$entry.id] = $entry.n.zh
    }
    $names
}

$source = Read-Source -Path $SourcePath
$characterNames = LocalizedNames -Entries $source.mappings.characters
$weaponNames = LocalizedNames -Entries $source.mappings.weapons
$setNames = LocalizedNames -Entries $source.mappings.artifactSets

# Low-rarity weapons are absent from the OCR-only name mapping. The growth
# catalog already ships the full weapon roster with Chinese names.
$growthWeaponNames = @{}
$weaponGrowthPath = Join-Path $PSScriptRoot '..' 'assets' 'weapon-growth-zh-cn.json'
if (Test-Path -LiteralPath $weaponGrowthPath -PathType Leaf) {
    $growth = Get-Content -Raw -Encoding utf8 -LiteralPath $weaponGrowthPath | ConvertFrom-Json
    foreach ($item in $growth.items) {
        $growthWeaponNames[[string]$item.key] = [string]$item.name
    }
}

$weapons = [ordered]@{}
$englishWeapons = 0
foreach ($entry in (SortedEntries -Map $source.capture.weapon_map)) {
    $key = ConvertTo-GoodKey $entry.Value.name
    $name = if ($weaponNames.ContainsKey($key)) {
        $weaponNames[$key]
    }
    elseif ($growthWeaponNames.ContainsKey($entry.Name)) {
        $growthWeaponNames[$entry.Name]
    }
    else {
        $englishWeapons++
        $entry.Value.name
    }
    $weapons[$entry.Name] = [ordered]@{
        key    = $key
        name   = $name
        rarity = [int]$entry.Value.rarity
    }
}

$artifacts = [ordered]@{}
$englishSets = [Collections.Generic.HashSet[string]]::new()
foreach ($entry in (SortedEntries -Map $source.capture.artifact_map)) {
    $setKey = ConvertTo-GoodKey $entry.Value.set
    $setName = if ($setNames.ContainsKey($setKey)) {
        $setNames[$setKey]
    }
    else {
        [void]$englishSets.Add($entry.Value.set)
        $entry.Value.set
    }
    if (-not $slotMap.ContainsKey($entry.Value.slot)) {
        throw "未知圣遗物部位：$($entry.Value.slot)"
    }
    $artifacts[$entry.Name] = [ordered]@{
        set     = $setKey
        setName = $setName
        slot    = $slotMap[$entry.Value.slot]
        rarity  = [int]$entry.Value.rarity
    }
}

$affixes = [ordered]@{}
foreach ($entry in (SortedEntries -Map $source.capture.affix_map)) {
    if (-not $propertyMap.ContainsKey($entry.Value.property)) {
        throw "未知词条属性：$($entry.Value.property)"
    }
    $affixes[$entry.Name] = [ordered]@{
        property = $propertyMap[$entry.Value.property]
        value    = [double]$entry.Value.value
    }
}

$characters = [ordered]@{}
$skippedCharacters = 0
foreach ($entry in (SortedEntries -Map $source.capture.character_map)) {
    $key = ConvertTo-GoodKey $entry.Value
    if (-not $characterNames.ContainsKey($key)) {
        # Test avatars, NPC bodies and other non-playable entries have no GOOD
        # character mapping; keep them out of the published subset.
        $skippedCharacters++
        continue
    }
    $characters[$entry.Name] = [ordered]@{
        key  = $key
        name = $characterNames[$key]
    }
}

$skills = [ordered]@{}
foreach ($entry in (SortedEntries -Map $source.capture.skill_type_map)) {
    $skills[$entry.Name] = $entry.Value.ToLowerInvariant()
}

if ($weapons.Count -eq 0 -or $artifacts.Count -eq 0 -or $affixes.Count -eq 0 -or
    $characters.Count -eq 0 -or $skills.Count -eq 0) {
    throw '上游目录生成结果中存在空表，拒绝发布不完整的数据表'
}

$revision = if ([string]::IsNullOrWhiteSpace($SourceRevision)) {
    [string]$source.sourceRevision
}
else {
    $SourceRevision
}
if ([string]::IsNullOrWhiteSpace($revision)) {
    throw '上游目录缺少 sourceRevision，请使用 -SourceRevision 指定'
}
if ([string]::IsNullOrWhiteSpace($GameVersion)) {
    throw '请使用 -GameVersion 指定游戏版本'
}

$document = [ordered]@{}
$document['format'] = 'genshin-go-game-data'
$document['version'] = 1
$document['sourceRevision'] = $revision
$document['generatedAt'] = $GeneratedAt
$document['gameVersion'] = $GameVersion
$document['counts'] = [ordered]@{
    weapons    = $weapons.Count
    artifacts  = $artifacts.Count
    affixes    = $affixes.Count
    characters = $characters.Count
    skills     = $skills.Count
}
$document['weapons'] = $weapons
$document['artifacts'] = $artifacts
$document['affixes'] = $affixes
$document['characters'] = $characters
$document['skills'] = $skills

$output = [IO.Path]::GetFullPath($OutputPath)
$parent = Split-Path -Parent $output
if (-not [string]::IsNullOrEmpty($parent)) {
    New-Item -ItemType Directory -Path $parent -Force | Out-Null
}
$json = $document | ConvertTo-Json -Depth 16
[IO.File]::WriteAllText($output, $json + [Environment]::NewLine, [Text.UTF8Encoding]::new($false))
if ([IO.Path]::GetFullPath($output) -eq [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..' 'assets' 'game-data.json'))) {
    & (Join-Path $PSScriptRoot 'compress-assets.ps1') -Only game-data
}

Write-Host ("已生成游戏数据表：{0}" -f $output)
Write-Host ("武器 {0} · 圣遗物 {1} · 词条 {2} · 角色 {3} · 技能 {4}" -f
    $weapons.Count, $artifacts.Count, $affixes.Count, $characters.Count, $skills.Count)
if ($englishWeapons -gt 0) {
    Write-Warning ("{0} 把武器缺少本地化名称，已保留上游英文名" -f $englishWeapons)
}
if ($englishSets.Count -gt 0) {
    $setLabels = ($englishSets | Sort-Object) -join '、'
    Write-Warning ("{0} 个圣遗物套装缺少本地化名称，已保留上游英文名：{1}" -f
        $englishSets.Count, $setLabels)
}
if ($skippedCharacters -gt 0) {
    Write-Host ("已跳过 {0} 个无 GOOD 角色映射的测试/NPC 条目" -f $skippedCharacters)
}
