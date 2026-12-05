#requires -Version 7.2
# Shared helpers for projecting, writing, validating and publishing the
# locally hosted genshin-db encyclopedia data pack.

$EncyclopediaFormat = 'genshin-go-encyclopedia'
$EncyclopediaVersion = 2
$EncyclopediaChecksumMarker = ',"checksum":"'
$EncyclopediaStatCategories = @('characters', 'weapons', 'talents', 'enemies')
$EncyclopediaCurveCategories = @('characters', 'weapons', 'enemies')
$EncyclopediaCategories = @(
    [pscustomobject]@{ Name = 'characters'; Label = '角色'; Minimum = 100 }
    [pscustomobject]@{ Name = 'talents'; Label = '天赋'; Minimum = 100 }
    [pscustomobject]@{ Name = 'constellations'; Label = '命座'; Minimum = 100 }
    [pscustomobject]@{ Name = 'weapons'; Label = '武器'; Minimum = 200 }
    [pscustomobject]@{ Name = 'artifacts'; Label = '圣遗物'; Minimum = 50 }
    [pscustomobject]@{ Name = 'materials'; Label = '材料'; Minimum = 700 }
    [pscustomobject]@{ Name = 'domains'; Label = '秘境'; Minimum = 200 }
    [pscustomobject]@{ Name = 'enemies'; Label = '敌人'; Minimum = 250 }
    [pscustomobject]@{ Name = 'achievements'; Label = '成就'; Minimum = 1200 }
    [pscustomobject]@{ Name = 'achievementgroups'; Label = '成就合辑'; Minimum = 50 }
    [pscustomobject]@{ Name = 'foods'; Label = '食物'; Minimum = 300 }
    [pscustomobject]@{ Name = 'crafts'; Label = '合成'; Minimum = 200 }
)
$EncyclopediaDroppedFields = @('story', 'cv', 'images', 'url', 'dupealias')

function Read-EncyclopediaJson {
    param([Parameter(Mandatory)][string]$Path)
    $resolved = (Resolve-Path -LiteralPath $Path).Path
    $bytes = [IO.File]::ReadAllBytes($resolved)
    try {
        $text = [Text.UTF8Encoding]::new($false, $true).GetString($bytes)
    }
    catch {
        throw "文件不是有效的 UTF-8 JSON：$resolved"
    }
    $text = $text.TrimStart([char]0xFEFF)
    try {
        $jsonParameters = @{}
        if ((Get-Command ConvertFrom-Json).Parameters.ContainsKey('DateKind')) {
            $jsonParameters['DateKind'] = 'String'
        }
        $result = $text | ConvertFrom-Json @jsonParameters
        if ($null -ne $result -and $null -ne $result.PSObject.Properties['generatedAt']) {
            if ($result.generatedAt -is [DateTime] -or $result.generatedAt -is [DateTimeOffset]) {
                $result.generatedAt = $result.generatedAt.ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ssZ')
            }
        }
        return $result
    }
    catch {
        throw "无法解析 JSON：$resolved（$($_.Exception.Message)）"
    }
}

function ConvertTo-EncyclopediaProjection {
    param($Value)
    if ($null -eq $Value) {
        return $null
    }
    if ($Value -is [System.Array]) {
        $items = [Collections.Generic.List[object]]::new()
        foreach ($item in $Value) {
            $items.Add((ConvertTo-EncyclopediaProjection $item))
        }
        return , $items.ToArray()
    }
    if ($Value -is [System.Management.Automation.PSCustomObject]) {
        $projected = [ordered]@{}
        foreach ($property in $Value.PSObject.Properties) {
            if ($EncyclopediaDroppedFields -contains $property.Name) {
                continue
            }
            if ($property.Name -like '*Raw') {
                continue
            }
            $projected[$property.Name] = ConvertTo-EncyclopediaProjection $property.Value
        }
        return [pscustomobject]$projected
    }
    return $Value
}

function Get-EncyclopediaGoodKey {
    param([string]$Value)
    if ([string]::IsNullOrWhiteSpace($Value)) {
        return ''
    }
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
    return $builder.ToString()
}

function ConvertTo-EncyclopediaGrowth {
    param(
        [Parameter(Mandatory)]$Characters,
        [Parameter(Mandatory)]$Talents,
        [Parameter(Mandatory)]$Weapons,
        [Parameter(Mandatory)]$Rules
    )
    $talentSlugs = @{}
    foreach ($talent in @($Talents)) {
        $talentSlugs[[string]$talent.slug] = $true
    }
    $wonderland = @{}
    foreach ($key in @($Rules.wonderland)) {
        $wonderland[[string]$key] = $true
    }
    $questLevels = @{}
    if ($null -ne $Rules.questLevels) {
        foreach ($property in $Rules.questLevels.PSObject.Properties) {
            $questLevels[[string]$property.Name] = @($property.Value | ForEach-Object { [int]$_ })
        }
    }
    $growthCharacters = [Collections.Generic.List[object]]::new()
    foreach ($character in @($Characters)) {
        $slug = [string]$character.slug
        if ($slug -in @('aether', 'lumine')) {
            if ($slug -eq 'lumine') {
                continue
            }
            foreach ($traveler in @($Rules.travelers)) {
                $talentSlug = [string]$traveler.talentSlug
                if (-not $talentSlugs.ContainsKey($talentSlug)) {
                    throw "养成规则缺少旅行者天赋：$talentSlug"
                }
                $growthCharacters.Add([pscustomobject][ordered]@{
                        key        = [string]$traveler.key
                        slug       = $slug
                        talentSlug = $talentSlug
                        name       = "旅行者（$($traveler.label)）"
                        rarity     = [int]$character.rarity
                        wonderland = $false
                    })
            }
            continue
        }
        $talentSlug = if ($talentSlugs.ContainsKey($slug)) { $slug } else { '' }
        $id = [string]$character.id
        $growthCharacters.Add([pscustomobject][ordered]@{
                key        = $id
                slug       = $slug
                talentSlug = $talentSlug
                name       = [string]$character.name
                rarity     = [int]$character.rarity
                wonderland = $wonderland.ContainsKey($id)
            })
    }
    $growthWeapons = [Collections.Generic.List[object]]::new()
    foreach ($weapon in @($Weapons)) {
        $id = [string]$weapon.id
        $levels = @()
        if ($questLevels.ContainsKey($id)) {
            $levels = @($questLevels[$id])
        }
        $growthWeapons.Add([pscustomobject][ordered]@{
                key         = $id
                slug        = [string]$weapon.slug
                name        = [string]$weapon.name
                rarity      = [int]$weapon.rarity
                questLevels = $levels
            })
    }
    $weaponCurves = [Collections.Generic.List[object]]::new()
    foreach ($curve in @($Rules.weaponExperience)) {
        $weaponCurves.Add(@($curve | ForEach-Object { [int]$_ }))
    }
    return [pscustomobject][ordered]@{
        characterExperience = @($Rules.characterExperience | ForEach-Object { [int]$_ })
        weaponExperience    = $weaponCurves.ToArray()
        characters          = $growthCharacters.ToArray()
        weapons             = $growthWeapons.ToArray()
    }
}

function Get-EncyclopediaSha256 {
    param([byte[]]$Bytes)
    $hash = [Security.Cryptography.SHA256]::HashData($Bytes)
    return [Convert]::ToHexString($hash).ToLowerInvariant()
}

function Get-EncyclopediaChecksumPayload {
    param([Parameter(Mandatory)][string]$Path)
    $resolved = (Resolve-Path -LiteralPath $Path).Path
    $raw = [IO.File]::ReadAllText($resolved, [Text.UTF8Encoding]::new($false, $true))
    $raw = $raw.TrimEnd([char[]]"`r`n")
    $index = $raw.LastIndexOf($EncyclopediaChecksumMarker)
    if ($index -lt 0 -or -not $raw.EndsWith('"}')) {
        throw "资料包缺少位于末尾的校验和：$resolved"
    }
    $tail = $raw.Substring($index + $EncyclopediaChecksumMarker.Length)
    $tail = $tail.Substring(0, $tail.Length - 2)
    if ($tail -notmatch '^[0-9a-f]{64}$') {
        throw "资料包校验和格式无效：$resolved"
    }
    return [pscustomobject]@{
        PayloadJson = $raw.Substring(0, $index) + '}'
        Checksum    = $tail
    }
}

function Test-EncyclopediaChecksum {
    param([Parameter(Mandatory)][string]$Path)
    $payload = Get-EncyclopediaChecksumPayload -Path $Path
    $actual = Get-EncyclopediaSha256 ([Text.UTF8Encoding]::new($false)).GetBytes($payload.PayloadJson)
    return $actual -eq $payload.Checksum
}

function Test-EncyclopediaDocument {
    param(
        $Document,
        [switch]$EnforceMinimums
    )
    if ($null -eq $Document) {
        throw '游戏资料包为空'
    }
    if ([string]$Document.format -ne $EncyclopediaFormat) {
        throw "不是受支持的游戏资料包格式：$($Document.format)"
    }
    if ([int]$Document.version -ne $EncyclopediaVersion) {
        throw "游戏资料包格式版本不受支持：$($Document.version)"
    }
    foreach ($field in 'gameVersion', 'sourceRevision', 'generatedAt') {
        if ([string]::IsNullOrWhiteSpace([string]$Document.$field)) {
            throw "游戏资料包缺少 $field"
        }
    }
    if ($null -eq $Document.counts) {
        throw '游戏资料包缺少 counts'
    }

    foreach ($spec in $EncyclopediaCategories) {
        $section = $Document.($spec.Name)
        if ($null -eq $section) {
            throw "游戏资料包缺少分类：$($spec.Name)"
        }
        if ($section -isnot [System.Array]) {
            throw "游戏资料包分类格式无效：$($spec.Name)"
        }
        $declared = if ($Document.counts -is [System.Collections.IDictionary]) {
            [int]$Document.counts[$spec.Name]
        }
        else {
            [int]$Document.counts.PSObject.Properties[$spec.Name].Value
        }
        if ($declared -ne $section.Count) {
            throw ("{0}目录不完整：声明 {1}，实际 {2}" -f $spec.Label, $declared, $section.Count)
        }
        if ($EnforceMinimums -and $section.Count -lt $spec.Minimum) {
            throw ("{0}目录不完整：仅 {1} 项，少于最低 {2} 项" -f $spec.Label, $section.Count, $spec.Minimum)
        }
        foreach ($entry in $section) {
            if ([string]::IsNullOrWhiteSpace([string]$entry.slug)) {
                throw ("{0}目录包含缺少 slug 的条目" -f $spec.Label)
            }
            if ([string]::IsNullOrWhiteSpace([string]$entry.name)) {
                throw ("{0}目录包含缺少名称的条目：{1}" -f $spec.Label, $entry.slug)
            }
            if ($null -eq $entry.id) {
                throw ("{0}目录包含缺少内部 ID 的条目：{1}" -f $spec.Label, $entry.slug)
            }
        }
    }

    foreach ($sectionName in 'stats', 'curves') {
        if ($null -eq $Document.$sectionName) {
            throw "游戏资料包缺少 $sectionName"
        }
    }
    foreach ($sectionName in $EncyclopediaStatCategories) {
        if ($null -eq $Document.stats.$sectionName) {
            throw "游戏资料包统计缺少 $sectionName"
        }
    }
    foreach ($sectionName in $EncyclopediaCurveCategories) {
        if ($null -eq $Document.curves.$sectionName) {
            throw "游戏资料包成长曲线缺少 $sectionName"
        }
    }

    if ($null -eq $Document.growth) {
        throw '游戏资料包缺少养成规则'
    }
    if (@($Document.growth.characterExperience).Count -ne 90) {
        throw '游戏资料包角色经验曲线必须包含 90 级'
    }
    if (@($Document.growth.weaponExperience).Count -ne 5) {
        throw '游戏资料包武器经验曲线必须覆盖 1 至 5 星'
    }
    foreach ($curve in @($Document.growth.weaponExperience)) {
        if (@($curve).Count -notin 70, 90) {
            throw '游戏资料包武器经验曲线必须覆盖 70 或 90 级'
        }
    }
    if (@($Document.growth.characters).Count -eq 0) {
        throw '游戏资料包养成角色为空'
    }
    if (@($Document.growth.weapons).Count -eq 0) {
        throw '游戏资料包养成武器为空'
    }
}

function Write-EncyclopediaDocument {
    param(
        [Parameter(Mandatory)]$Document,
        [Parameter(Mandatory)][string]$Path
    )
    $isDictionary = $Document -is [System.Collections.IDictionary]
    if (($isDictionary -and $Document.Contains('checksum')) -or
        (-not $isDictionary -and $null -ne $Document.PSObject.Properties['checksum'])) {
        throw '写入前不应包含 checksum 字段'
    }
    $json = $Document | ConvertTo-Json -Depth 100 -Compress
    if (-not $json.EndsWith('}')) {
        throw '序列化游戏资料包失败'
    }
    $payloadBytes = [Text.UTF8Encoding]::new($false).GetBytes($json)
    $checksum = Get-EncyclopediaSha256 $payloadBytes
    $final = $json.Substring(0, $json.Length - 1) + $EncyclopediaChecksumMarker + $checksum + '"}'
    $output = [IO.Path]::GetFullPath($Path)
    $parent = Split-Path -Parent $output
    if (-not [string]::IsNullOrEmpty($parent)) {
        New-Item -ItemType Directory -Path $parent -Force | Out-Null
    }
    [IO.File]::WriteAllText($output, $final + [Environment]::NewLine, [Text.UTF8Encoding]::new($false))
}
