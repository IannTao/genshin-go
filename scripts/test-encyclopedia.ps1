#requires -Version 7.2
$ErrorActionPreference = 'Stop'

# Keep Chinese output and JSON assertions readable in Windows terminals.
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)

$repo = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..')).Path
$fixture = Join-Path $repo 'tests' 'data' 'genshin-db-min'
$baseline = Join-Path $repo 'assets' 'encyclopedia.json'
$work = Join-Path ([IO.Path]::GetTempPath()) ('genshin-go-encyclopedia-' + [guid]::NewGuid())
$null = New-Item -ItemType Directory -Path $work -Force

. (Join-Path $PSScriptRoot 'encyclopedia.ps1')

function Assert-Equal {
    param($Actual, $Expected, [string]$Message)
    if ($Actual -cne $Expected) {
        throw "$Message (expected '$Expected', got '$Actual')"
    }
}

function Assert-True {
    param([bool]$Condition, [string]$Message)
    if (-not $Condition) {
        throw $Message
    }
}

function Assert-Match {
    param([string]$Actual, [string]$Pattern, [string]$Message)
    if ($Actual -notmatch $Pattern) {
        throw "$Message (got '$Actual')"
    }
}

function Invoke-EncyclopediaBuild {
    param([string]$OutputPath)
    & "$PSScriptRoot/build-encyclopedia.ps1" `
        -SourcePath $fixture `
        -OutputPath $OutputPath `
        -GameVersion '9.9' `
        -SourceRevision 'fixture-revision' `
        -GeneratedAt '2026-01-02T03:04:05Z' `
        -AchievementCatalogPath (Join-Path $fixture 'achievement-catalog.json')
}

try {
    if (-not (Test-Path -LiteralPath $baseline -PathType Leaf)) {
        throw "缺少游戏资料包基线：$baseline"
    }
    $baselineDocument = Read-EncyclopediaJson -Path $baseline
    Assert-Equal $baselineDocument.format 'genshin-go-encyclopedia' '基线格式'
    Assert-Equal ([int]$baselineDocument.version) 2 '基线格式版本'
    Assert-True (Test-EncyclopediaChecksum -Path $baseline) '基线校验和应通过'
    Assert-Equal (@($baselineDocument.counts.PSObject.Properties).Count) 12 '基线应覆盖 12 类资料'
    foreach ($spec in $script:EncyclopediaCategories) {
        $items = @($baselineDocument.($spec.Name))
        Assert-Equal $items.Count ([int]$baselineDocument.counts.($spec.Name)) "基线分类计数不一致：$($spec.Name)"
        Assert-True ($items.Count -ge $spec.Minimum) "基线低于生产最低条目数：$($spec.Name)"
    }
    Assert-Equal (@($baselineDocument.achievements).Count) 1909 '基线成就应按阶段展开为 1909 条'
    Assert-Equal (@($baselineDocument.growth.characterExperience).Count) 90 '基线角色经验曲线'
    Assert-Equal (@($baselineDocument.growth.weaponExperience).Count) 5 '基线武器经验曲线'
    Assert-True (@($baselineDocument.growth.characters).Count -ge 100) '基线养成角色数量'
    Assert-True (@($baselineDocument.growth.weapons).Count -ge 200) '基线养成武器数量'
    $traveler = @($baselineDocument.growth.characters) | Where-Object { $_.key -eq 'traveler-704' }
    Assert-Equal $traveler.talentSlug 'traveleranemo' '旅行者按元素复用天赋材料'
    $wonderland = @($baselineDocument.growth.characters) | Where-Object { $_.key -eq '10000117' }
    Assert-Equal $wonderland.wonderland $true '奇偶养成规则'
    $questWeapon = @($baselineDocument.growth.weapons) | Where-Object { $_.key -eq '11521' }
    Assert-Equal (@($questWeapon.questLevels) -join ',') '1,20,40,60,80,90' '任务武器等级节点'

    $output = Join-Path $work 'fixture-pack' 'encyclopedia.json'
    Invoke-EncyclopediaBuild -OutputPath $output
    Assert-True (Test-Path -LiteralPath $output -PathType Leaf) '投影脚本应生成输出文件'

    $bytes = [IO.File]::ReadAllBytes($output)
    Assert-True (-not ($bytes.Length -ge 3 -and $bytes[0] -eq 0xEF -and $bytes[1] -eq 0xBB -and $bytes[2] -eq 0xBF)) '输出应为 UTF-8 无 BOM'
    $document = Read-EncyclopediaJson -Path $output

    Assert-Equal $document.format 'genshin-go-encyclopedia' '资料包格式'
    Assert-Equal ([int]$document.version) 2 '资料包格式版本'
    Assert-Equal $document.gameVersion '9.9' '游戏版本'
    Assert-Equal $document.sourceRevision 'fixture-revision' '来源版本'
    Assert-Equal $document.generatedAt '2026-01-02T03:04:05Z' '生成时间'
    Assert-Match ([string]$document.checksum) '^[0-9a-f]{64}$' '校验和格式'
    Assert-True (Test-EncyclopediaChecksum -Path $output) '资料包校验和应通过'

    $categories = @($script:EncyclopediaCategories | ForEach-Object { $_.Name })
    Assert-Equal (@($document.counts.PSObject.Properties).Count) $categories.Count '计数应覆盖 12 类资料'
    foreach ($category in $categories) {
        Assert-True ($null -ne $document.PSObject.Properties[$category]) "缺少分类：$category"
        Assert-Equal (@($document.$category).Count) ([int]$document.counts.$category) "分类计数不一致：$category"
    }
    Assert-True ($document.PSObject.Properties.Name -notcontains 'namecards') '不应投影范围外分类'
    Assert-True ($document.PSObject.Properties.Name -notcontains 'images') '不应投影二进制位图字段'

    $character = @($document.characters)[0]
    Assert-Equal $character.slug 'hutao' '角色 slug'
    Assert-Equal $character.goodKey 'HuTao' '角色 GOOD 键'
    Assert-Equal $character.costs.ascend1[0].name '摩拉' '角色突破材料'
    Assert-Equal $character.elementText '火' '角色元素'

    $talent = @($document.talents)[0]
    Assert-True ($talent.combat1.description -notmatch '<color=') '天赋说明应移除富文本标签'
    Assert-True ($talent.combat1.attributes.labels.Count -ge 1) '天赋倍率标签'
    Assert-Equal $talent.costs.lvl2[0].id 202 '天赋升级材料'

    $constellation = @($document.constellations)[0]
    Assert-Equal $constellation.c1.name '赤团开时斜飞去' '命座名称'
    Assert-True ($null -ne $constellation.c6.description) '命座说明'

    $weapon = @($document.weapons)[0]
    Assert-Equal $weapon.goodKey 'StaffOfHoma' '武器 GOOD 键'
    Assert-True ($weapon.effectTemplate -notmatch '<color=') '武器特效模板应移除富文本标签'
    Assert-Equal (@($weapon.r1.values).Count) 2 '武器精炼数值'
    Assert-Equal $weapon.costs.ascend1[0].count 10000 '武器突破材料'

    $artifact = @($document.artifacts)[0]
    Assert-Equal $artifact.goodKey 'CrimsonWitchOfFlames' '圣遗物套装 GOOD 键'
    Assert-True ($artifact.effect2Pc -match '火元素') '圣遗物二件套效果'
    Assert-True ($artifact.flower.PSObject.Properties.Name -notcontains 'story') '圣遗物故事应裁剪'

    $material = @($document.materials)[0]
    Assert-Equal (@($material.daysOfWeek).Count) 3 '材料秘境开放日'
    Assert-Equal $material.dropDomainId 5259 '材料秘境 ID'
    Assert-True (@($material.sources).Count -ge 1) '材料获取来源'

    $domain = @($document.domains)[0]
    Assert-Equal (@($domain.daysOfWeek).Count) 2 '秘境开放日'
    Assert-True (@($domain.rewardPreview).Count -ge 1) '秘境奖励预览'
    Assert-True (@($domain.monsterList).Count -ge 1) '秘境敌人列表'

    $enemy = @($document.enemies)[0]
    Assert-True (@($enemy.rewardPreview).Count -ge 1) '敌人掉落预览'
    Assert-True ($null -ne $enemy.investigation.description) '敌人调查说明'

    $achievements = @($document.achievements)
    Assert-Equal $achievements.Count 3 '成就按阶段展开后的条目数'
    $upstreamVersion = $achievements | Where-Object { $_.slug -eq '25gansas' }
    Assert-Equal $upstreamVersion.version '1.0' '优先保留上游成就版本'
    Assert-Equal $upstreamVersion.category 0 '保留成就合辑 ID'
    Assert-Equal $upstreamVersion.title '二十五只甘撒' '保留阶段标题'
    Assert-True ($upstreamVersion.description -match '登月') '保留阶段说明'
    Assert-Equal $upstreamVersion.hidden $true '保留隐藏成就标记'
    Assert-Equal $upstreamVersion.reward 5 '保留原石奖励'
    Assert-Equal $upstreamVersion.stage.first_id 81669 'stage.first_id 保留首个内部 ID'
    $fallbackVersion = $achievements | Where-Object { $_.slug -eq 'legacyachievement' -and $_.stage.number -eq 1 }
    Assert-Equal $fallbackVersion.version '2.8' '缺失版本应使用兜底映射补齐'
    Assert-Equal $fallbackVersion.reward 5 '兜底时仍使用上游奖励'
    Assert-Equal (@($fallbackVersion.ids) -join ',') '81669,81670' '保留成就内部 ID'
    $fallbackSecondStage = $achievements | Where-Object { $_.slug -eq 'legacyachievement' -and $_.stage.number -eq 2 }
    Assert-Equal $fallbackSecondStage.version '2.8' '后续阶段缺失版本也应兜底'
    Assert-Equal $fallbackSecondStage.reward 10 '保留后续阶段原石奖励'
    Assert-Equal $fallbackSecondStage.stage.target 1 '保留阶段目标值'

    $group = @($document.achievementgroups)[0]
    Assert-Equal $group.reward.id 210072 '成就合辑奖励'

    $food = @($document.foods)[0]
    Assert-True ($food.normal.effect -match '生命值') '食物普通品质效果'
    Assert-True (@($food.ingredients).Count -ge 1) '食物配方'

    $craft = @($document.crafts)[0]
    Assert-True (@($craft.recipe).Count -ge 1) '合成配方'
    Assert-True (@($craft.altrecipes).Count -ge 1) '替代合成配方'

    Assert-Equal $document.stats.characters.hutao.base.hp 100 '角色成长基础值'
    Assert-Equal $document.curves.characters.PSObject.Properties['1'].Value.GROW_CURVE_HP_S5 1 '角色成长曲线'
    Assert-Equal $document.stats.enemies.hilichurl.resistance.pyro 0.1 '敌人抗性'

    Assert-Equal (@($document.growth.characterExperience).Count) 90 '投影角色经验曲线'
    Assert-Equal (@($document.growth.weaponExperience).Count) 5 '投影武器经验曲线'
    Assert-Equal (@($document.growth.characters).Count) 1 '投影养成角色'
    Assert-Equal (@($document.growth.characters)[0].talentSlug) 'hutao' '养成角色关联天赋'
    Assert-Equal (@($document.growth.weapons).Count) 1 '投影养成武器'
    Assert-Equal (@($document.growth.weapons)[0].key) '13501' '养成武器内部 ID'

    $runtimeSource = Join-Path $repo 'crates' 'core' 'src' 'encyclopedia.rs'
    $runtimeText = [IO.File]::ReadAllText($runtimeSource, [Text.UTF8Encoding]::new($false, $true))
    $publishedUrl = 'https://github.com/IannTao/genshin-go/releases/download/genshin-db/encyclopedia-v3.json'
    Assert-True ($runtimeText.Contains($publishedUrl)) "运行时下载地址应与发布资产的 tag/资产名一致：$publishedUrl"

    $previewBaseline = Join-Path $work 'baseline-preview'
    $null = New-Item -ItemType Directory -Path $previewBaseline -Force
    $previewPath = Join-Path $previewBaseline 'encyclopedia.json'
    Copy-Item -LiteralPath $baseline -Destination $previewPath

    function gh {
        throw '预览模式不应调用 gh'
    }
    try {
        $preview = (& "$PSScriptRoot/publish-encyclopedia.ps1" -Path $previewPath *>&1 | Out-String)
    } finally {
        Remove-Item Function:\gh -ErrorAction SilentlyContinue
    }
    Assert-Match $preview 'SHA256' '预览应输出文件 SHA256'
    Assert-Match $preview '预览完成' '预览应停留在只读阶段'
    $expectedSha = (Get-FileHash -LiteralPath $baseline -Algorithm SHA256).Hash.ToLowerInvariant()
    Assert-Match $preview ([regex]::Escape("SHA256：$expectedSha")) '预览应输出基线文件的正确 SHA256'

    try {
        & "$PSScriptRoot/publish-encyclopedia.ps1" -Path $output 2>&1 | Out-Null
        throw '夹具资料包应被生产校验拒绝'
    } catch {
        Assert-Match $_.Exception.Message '最低' '发布预览应校验最低条目阈值'
    }

    $tamperedDir = Join-Path $work 'tampered'
    $null = New-Item -ItemType Directory -Path $tamperedDir -Force
    $tampered = Join-Path $tamperedDir 'encyclopedia.json'
    $baselineText = [IO.File]::ReadAllText($baseline, [Text.UTF8Encoding]::new($false, $true))
    $tamperedText = $baselineText.Replace(
        '"gameVersion":"' + $baselineDocument.gameVersion + '"',
        '"gameVersion":"0.0"')
    [IO.File]::WriteAllText($tampered, $tamperedText + [Environment]::NewLine, [Text.UTF8Encoding]::new($false))
    try {
        & "$PSScriptRoot/publish-encyclopedia.ps1" -Path $tampered 2>&1 | Out-Null
        throw '篡改后的资料包应被拒绝'
    } catch {
        Assert-Match $_.Exception.Message '校验和' '发布预览应校验资料包校验和'
    }

    $global:ghCalls = [Collections.Generic.List[object]]::new()
    $global:ghReleaseExists = $false
    function gh {
        $global:ghCalls.Add(@($args))
        $global:LASTEXITCODE = 0
        if ($args[0] -eq 'release' -and $args[1] -eq 'view') {
            if ($args -contains '--json') {
                'encyclopedia.json'
                return
            }
            if (-not $global:ghReleaseExists) {
                $global:LASTEXITCODE = 1
            }
            return
        }
        if ($args[0] -eq 'release' -and $args[1] -eq 'create') {
            $global:ghReleaseExists = $true
            return
        }
        if ($args[0] -eq 'release' -and $args[1] -eq 'upload') {
            return
        }
        throw "Unexpected gh call: $($args -join ' ')"
    }
    try {
        $applyOutput = (& "$PSScriptRoot/publish-encyclopedia.ps1" -Path $previewPath -Apply *>&1 | Out-String)
    } finally {
        Remove-Item Function:\gh -ErrorAction SilentlyContinue
    }
    Assert-Match $applyOutput '已上传' '显式上传应报告结果'
    $flatCalls = @($global:ghCalls | ForEach-Object { $_ -join ' ' })
    Assert-True (($flatCalls | Where-Object { $_ -match '^release create genshin-db ' }).Count -eq 1) '应创建 genshin-db 发布'
    Assert-True (($flatCalls | Where-Object { $_ -match '^release upload genshin-db .*encyclopedia\.json.*--clobber$' }).Count -eq 1) '应上传 encyclopedia.json'
    Assert-True (-not ($flatCalls | Where-Object { $_ -match 'game-data' })) '不得触碰 game-data 发布通道'

    Write-Output 'Offline encyclopedia projection checks passed.'
} finally {
    $tempRoot = [IO.Path]::GetFullPath([IO.Path]::GetTempPath()).TrimEnd('\', '/')
    $target = [IO.Path]::GetFullPath($work)
    if ([IO.Path]::GetDirectoryName($target).TrimEnd('\', '/') -eq $tempRoot) {
        Remove-Item -LiteralPath $target -Recurse -Force
    }
}
