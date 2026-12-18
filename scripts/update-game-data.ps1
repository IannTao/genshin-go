#requires -Version 7.2
<#
.SYNOPSIS
    检查三个上游游戏数据仓库，有更新时重新生成并提交 assets/ 下的数据产物。

.DESCRIPTION
    先读取仓库当前 assets/game-data-v2.json 与 assets/encyclopedia-v3.json 记录的
    gameVersion 与 sourceRevision（格式为
    animeGameData@<sha>;genshinDb@<sha>;snapMetadata@<sha>），再以 git ls-remote
    读取三个上游默认分支 HEAD。上游全部未变化时直接成功退出：不构建、不克隆、
    不提交。

    任一上游 HEAD 变化时，使用 blobless + sparse checkout 只检出 genshin-data-gen
    实际读取的目录与文件（避免检出上游仓库里与生成无关的大体积历史与资源），
    依次运行 build、verify --repository、pack、verify --dist --release-minimums。
    四个产物复制到 assets/ 后仅在内容实际变化时提交到 main，并在推送前
    fetch + rebase origin/main；rebase 冲突或任何一步失败都会非零退出。

    观测枢快照不在每日自动更新范围内：数据产物保持与现有仓库构建一致的纯三源输入。

.PARAMETER CheckOnly
    只读取上游 HEAD 并与仓库记录比较，不克隆、不生成、不提交。

.PARAMETER NoPush
    创建本地提交但不 fetch/rebase/push；仅用于本地演练。

.PARAMETER GameVersion
    写入产物的 gameVersion；默认沿用 assets/game-data-v2.json 的当前值。

.PARAMETER GeneratedAt
    写入产物的 generatedAt（RFC3339 UTC 秒精度）；默认当前 UTC 时间。

.PARAMETER SelfTest
    运行离线自测后退出，不访问网络、不修改仓库。
#>
param(
    [switch]$CheckOnly,
    [switch]$NoPush,
    [string]$GameVersion = '',
    [string]$GeneratedAt = '',
    [switch]$SelfTest
)

$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)

$script:SourceKeys = @('animeGameData', 'genshinDb', 'snapMetadata')

$animeExcelFiles = @(
    'AvatarExcelConfigData.json',
    'AvatarPromoteExcelConfigData.json',
    'WeaponPromoteExcelConfigData.json',
    'WeaponExcelConfigData.json',
    'ReliquarySetExcelConfigData.json',
    'MaterialExcelConfigData.json',
    'AchievementExcelConfigData.json',
    'AchievementGoalExcelConfigData.json',
    'DungeonExcelConfigData.json',
    'MonsterExcelConfigData.json',
    'CookRecipeExcelConfigData.json',
    'CombineExcelConfigData.json',
    'AvatarCurveExcelConfigData.json',
    'WeaponCurveExcelConfigData.json',
    'MonsterCurveExcelConfigData.json',
    'AvatarLevelExcelConfigData.json',
    'WeaponLevelExcelConfigData.json',
    'AvatarExtraLevelExcelConfigData.json',
    'ReliquaryLevelExcelConfigData.json',
    'ReliquaryAffixExcelConfigData.json'
)
$animeTextMapFiles = @(
    'TextMap_MediumCHS.json',
    'TextMap_MediumEN.json',
    'TextMapCHS.json',
    'TextMapEN.json'
)
$animeSparsePaths = @($animeExcelFiles | ForEach-Object { "/ExcelBinOutput/$_" }) +
    @($animeTextMapFiles | ForEach-Object { "/TextMap/$_" })
$animeRequiredFiles = @($animeExcelFiles | ForEach-Object { "ExcelBinOutput/$_" }) +
    @($animeTextMapFiles | ForEach-Object { "TextMap/$_" })

$genshinDbCategories = @(
    'characters',
    'weapons',
    'artifacts',
    'materials',
    'domains',
    'enemies',
    'achievements',
    'achievementgroups',
    'foods',
    'crafts',
    'talents',
    'constellations'
)
$genshinDbSparsePaths = @()
$genshinDbRequiredDirectories = @('src/data/stats', 'src/data/version')
foreach ($language in @('ChineseSimplified', 'English')) {
    foreach ($category in $genshinDbCategories) {
        $relative = "src/data/$language/$category"
        $genshinDbSparsePaths += "/$relative/"
        $genshinDbRequiredDirectories += $relative
    }
}
$genshinDbSparsePaths += @('/src/data/stats/', '/src/data/version/')
$genshinDbRequiredFiles = @(
    'src/data/stats/characters.json',
    'src/data/stats/weapons.json',
    'src/data/stats/talents.json',
    'src/data/stats/enemies.json',
    'src/data/version/characters.json',
    'src/data/version/weapons.json',
    'src/data/version/talents.json',
    'src/data/version/enemies.json'
)

$script:Upstreams = @(
    [pscustomobject]@{
        Key = 'animeGameData'
        Label = 'AnimeGameData'
        Url = 'https://github.com/DimbreathBot/AnimeGameData.git'
        Directory = 'AnimeGameData'
        SparsePaths = $animeSparsePaths
        RequiredFiles = $animeRequiredFiles
        RequiredDirectories = @('ExcelBinOutput', 'TextMap')
    }
    [pscustomobject]@{
        Key = 'snapMetadata'
        Label = 'Snap.Metadata'
        Url = 'https://github.com/SnapHutaoRemasteringProject/Snap.Metadata.git'
        Directory = 'Snap.Metadata'
        SparsePaths = @(
            '/Genshin/CHS/',
            '/Genshin/EN/Avatar/',
            '/Genshin/EN/Weapon.json',
            '/Genshin/EN/ReliquarySet.json'
        )
        RequiredFiles = @(
            'Genshin/CHS/AvatarPromote.json',
            'Genshin/CHS/Weapon.json',
            'Genshin/CHS/ReliquarySet.json',
            'Genshin/CHS/Material.json',
            'Genshin/CHS/Achievement.json',
            'Genshin/CHS/AchievementGoal.json',
            'Genshin/CHS/Monster.json',
            'Genshin/CHS/CookRecipe.json',
            'Genshin/CHS/Combine.json',
            'Genshin/CHS/GachaEvent.json',
            'Genshin/CHS/Reliquary.json',
            'Genshin/CHS/ReliquaryMainAffix.json',
            'Genshin/CHS/ReliquaryMainAffixLevel.json',
            'Genshin/CHS/ReliquarySubAffix.json',
            'Genshin/EN/Weapon.json',
            'Genshin/EN/ReliquarySet.json'
        )
        RequiredDirectories = @('Genshin/CHS', 'Genshin/CHS/Avatar', 'Genshin/EN/Avatar')
    }
    [pscustomobject]@{
        Key = 'genshinDb'
        Label = 'genshin-db'
        Url = 'https://github.com/theBowja/genshin-db.git'
        Directory = 'genshin-db'
        SparsePaths = $genshinDbSparsePaths
        RequiredFiles = $genshinDbRequiredFiles
        RequiredDirectories = $genshinDbRequiredDirectories
    }
)

function ConvertFrom-SourceRevision {
    [CmdletBinding()]
    param(
        [Parameter(Mandatory)]
        [AllowEmptyString()]
        [string]$Revision
    )

    if ([string]::IsNullOrWhiteSpace($Revision)) {
        throw 'sourceRevision 为空'
    }
    $map = [ordered]@{}
    foreach ($entry in $Revision.Split(';')) {
        if ([string]::IsNullOrWhiteSpace($entry)) {
            throw "sourceRevision 含空段：$Revision"
        }
        $parts = $entry.Split('@', 2)
        if ($parts.Count -ne 2 -or [string]::IsNullOrWhiteSpace($parts[0]) -or
            $parts[1] -notmatch '^[0-9a-f]{40}$') {
            throw "sourceRevision 条目格式非法：$entry"
        }
        if ($map.Contains($parts[0])) {
            throw "sourceRevision 含重复来源：$($parts[0])"
        }
        $map[$parts[0]] = $parts[1]
    }
    foreach ($key in $script:SourceKeys) {
        if (-not $map.Contains($key)) {
            throw "sourceRevision 缺少来源 $key：$Revision"
        }
    }
    return $map
}

function Get-AssetHeader {
    [CmdletBinding()]
    param(
        [Parameter(Mandatory)]
        [string]$Path
    )

    if (-not (Test-Path -LiteralPath $Path -PathType Leaf)) {
        throw "缺少数据资产文件：$Path"
    }
    $reader = [IO.StreamReader]::new($Path, [Text.Encoding]::UTF8, $true)
    try {
        $buffer = [char[]]::new(2048)
        $read = $reader.ReadBlock($buffer, 0, $buffer.Length)
        $prefix = [string]::new($buffer, 0, $read)
    } finally {
        $reader.Dispose()
    }
    $match = [regex]::Match(
        $prefix,
        '^\{"format":"([^"]+)","version":(\d+),"gameVersion":"([^"]+)","sourceRevision":"([^"]+)","generatedAt":"([^"]+)"'
    )
    if (-not $match.Success) {
        throw "数据资产文件头部不符合生成格式：$Path"
    }
    return [pscustomobject]@{
        Path = $Path
        Format = $match.Groups[1].Value
        Version = [int]$match.Groups[2].Value
        GameVersion = $match.Groups[3].Value
        SourceRevision = $match.Groups[4].Value
        GeneratedAt = $match.Groups[5].Value
        Revisions = ConvertFrom-SourceRevision $match.Groups[4].Value
    }
}

function Get-UpstreamHead {
    [CmdletBinding()]
    param(
        [Parameter(Mandatory)]
        [string]$Name,
        [Parameter(Mandatory)]
        [string]$Url,
        [int]$Retries = 3
    )

    $lastError = ''
    for ($attempt = 1; $attempt -le [Math]::Max($Retries, 1); $attempt++) {
        $output = & git ls-remote --exit-code $Url HEAD 2>&1
        $code = $LASTEXITCODE
        if ($code -eq 0) {
            $text = (($output | ForEach-Object { [string]$_ }) -join "`n").Trim()
            $match = [regex]::Match($text, '(?m)^([0-9a-f]{40})\s+HEAD$')
            if ($match.Success) {
                return $match.Groups[1].Value
            }
            $lastError = "无法解析 git ls-remote 输出：$text"
        } else {
            $lastError = (($output | ForEach-Object { [string]$_ }) -join "`n").Trim()
        }
        if ($attempt -lt $Retries) {
            Start-Sleep -Seconds $attempt
        }
    }
    throw "读取上游 $Name 最新 HEAD 失败（$Url）：$lastError"
}

function Compare-UpstreamRevisions {
    [CmdletBinding()]
    param(
        [Parameter(Mandatory)]
        [System.Collections.IDictionary]$Recorded,
        [Parameter(Mandatory)]
        [System.Collections.IDictionary]$Latest
    )

    $rows = @()
    foreach ($upstream in $script:Upstreams) {
        $key = $upstream.Key
        if (-not $Recorded.Contains($key)) {
            throw "仓库记录缺少来源 $key"
        }
        if (-not $Latest.Contains($key)) {
            throw "上游查询结果缺少来源 $key"
        }
        $old = [string]$Recorded[$key]
        $new = [string]$Latest[$key]
        $rows += [pscustomobject]@{
            Key = $key
            Label = $upstream.Label
            Old = $old
            New = $new
            Changed = ($old -ne $new)
        }
    }
    return $rows
}

function Initialize-UpstreamCheckout {
    [CmdletBinding()]
    param(
        [Parameter(Mandatory)]
        [pscustomobject]$Upstream,
        [Parameter(Mandatory)]
        [string]$Path
    )

    Write-Host "检出上游 $($Upstream.Label)（仅生成所需路径）..."
    $cloneArgs = @(
        'clone', '--depth', '1', '--filter=blob:none', '--no-checkout',
        $Upstream.Url, $Path
    )
    & git @cloneArgs
    if ($LASTEXITCODE -ne 0) {
        throw "克隆上游 $($Upstream.Label) 失败（退出码 $LASTEXITCODE）"
    }
    & git -C $Path sparse-checkout init --no-cone
    if ($LASTEXITCODE -ne 0) {
        throw "初始化上游 $($Upstream.Label) 的 sparse checkout 失败（退出码 $LASTEXITCODE）"
    }
    $sparseArgs = @('-C', $Path, 'sparse-checkout', 'set', '--no-cone') + $Upstream.SparsePaths
    & git @sparseArgs
    if ($LASTEXITCODE -ne 0) {
        throw "配置上游 $($Upstream.Label) 的 sparse checkout 失败（退出码 $LASTEXITCODE）"
    }
    & git -C $Path checkout
    if ($LASTEXITCODE -ne 0) {
        throw "检出上游 $($Upstream.Label) 工作树失败（退出码 $LASTEXITCODE）"
    }
    foreach ($directory in $Upstream.RequiredDirectories) {
        $directoryPath = Join-Path $Path $directory
        if (-not (Test-Path -LiteralPath $directoryPath -PathType Container)) {
            throw "上游 $($Upstream.Label) 缺少目录：$directory"
        }
    }
    foreach ($file in $Upstream.RequiredFiles) {
        $filePath = Join-Path $Path $file
        if (-not (Test-Path -LiteralPath $filePath -PathType Leaf)) {
            throw "上游 $($Upstream.Label) 缺少生成输入文件：$file"
        }
    }
    $head = ((& git -C $Path rev-parse HEAD) | Out-String).Trim()
    if ($LASTEXITCODE -ne 0 -or $head -notmatch '^[0-9a-f]{40}$') {
        throw "无法读取上游 $($Upstream.Label) 检出后的 HEAD：$head"
    }
    Write-Host "  $($Upstream.Label) HEAD = $head"
    return $head
}

function Assert-SelfTestRejects {
    param(
        [Parameter(Mandatory)]
        [scriptblock]$Action,
        [Parameter(Mandatory)]
        [string]$Message
    )
    $rejected = $false
    try {
        & $Action | Out-Null
    } catch {
        $rejected = $true
    }
    if (-not $rejected) {
        throw "自测失败：$Message"
    }
}

function Invoke-SelfTest {
    Write-Host 'update-game-data.ps1 离线自测'
    $shaA = 'a' * 40
    $shaB = 'b' * 40
    $shaC = 'c' * 40
    $shaD = 'd' * 40
    $revision = "animeGameData@$shaA;genshinDb@$shaB;snapMetadata@$shaC"

    $parsed = ConvertFrom-SourceRevision $revision
    if ($parsed['animeGameData'] -ne $shaA -or $parsed['genshinDb'] -ne $shaB -or
        $parsed['snapMetadata'] -ne $shaC) {
        throw '自测失败：sourceRevision 解析结果不匹配'
    }
    Assert-SelfTestRejects { ConvertFrom-SourceRevision '' } '空 sourceRevision 应被拒绝'
    Assert-SelfTestRejects {
        ConvertFrom-SourceRevision "animeGameData@$shaA;genshinDb@$shaB"
    } '缺少来源的 sourceRevision 应被拒绝'
    Assert-SelfTestRejects {
        ConvertFrom-SourceRevision "animeGameData@$shaA;animeGameData@$shaB;genshinDb@$shaB;snapMetadata@$shaC"
    } '重复来源的 sourceRevision 应被拒绝'
    Assert-SelfTestRejects {
        ConvertFrom-SourceRevision "animeGameData@short;genshinDb@$shaB;snapMetadata@$shaC"
    } '非 40 位十六进制 SHA 应被拒绝'

    $tempRoot = [IO.Path]::TrimEndingDirectorySeparator(
        [IO.Path]::GetFullPath([IO.Path]::GetTempPath())
    )
    $work = Join-Path $tempRoot ('genshin-go-update-selftest-' + [guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Path $work | Out-Null
    try {
        $gameDataPath = Join-Path $work 'game-data-v2.json'
        $gameData = '{"format":"genshin-go-game-data","version":2,"gameVersion":"7.2",' +
            '"sourceRevision":"' + $revision + '","generatedAt":"2026-01-01T00:00:00Z",' +
            '"characters":{}}'
        [IO.File]::WriteAllText($gameDataPath, $gameData, [Text.UTF8Encoding]::new($false))
        $header = Get-AssetHeader $gameDataPath
        if ($header.Format -ne 'genshin-go-game-data' -or $header.Version -ne 2 -or
            $header.GameVersion -ne '7.2' -or $header.SourceRevision -ne $revision -or
            $header.GeneratedAt -ne '2026-01-01T00:00:00Z') {
            throw '自测失败：资产头部解析结果不匹配'
        }

        $badPath = Join-Path $work 'bad.json'
        [IO.File]::WriteAllText($badPath, '{"format":"broken"}', [Text.UTF8Encoding]::new($false))
        Assert-SelfTestRejects { Get-AssetHeader $badPath } '异常头部应被拒绝'
        Assert-SelfTestRejects {
            Get-AssetHeader (Join-Path $work 'missing.json')
        } '缺失资产文件应被拒绝'

        $latest = @{
            animeGameData = $shaD
            genshinDb = $shaB
            snapMetadata = $shaC
        }
        $rows = @(Compare-UpstreamRevisions -Recorded $header.Revisions -Latest $latest)
        if ($rows.Count -ne 3) {
            throw "自测失败：应比较 3 个来源，实际 $($rows.Count)"
        }
        $changed = @($rows | Where-Object { $_.Changed })
        if ($changed.Count -ne 1 -or $changed[0].Key -ne 'animeGameData' -or
            $changed[0].Old -ne $shaA -or $changed[0].New -ne $shaD) {
            throw '自测失败：变更比较结果不匹配'
        }
        $sameRows = @(Compare-UpstreamRevisions -Recorded $header.Revisions -Latest @{
                animeGameData = $shaA
                genshinDb = $shaB
                snapMetadata = $shaC
            })
        if (@($sameRows | Where-Object { $_.Changed }).Count -ne 0) {
            throw '自测失败：相同修订不应报告更新'
        }
    } finally {
        if (Test-Path -LiteralPath $work) {
            Remove-Item -LiteralPath $work -Recurse -Force
        }
    }
    Write-Host '自测通过：sourceRevision 解析、资产头部读取与上游变更比较。'
}

if ($SelfTest) {
    Invoke-SelfTest
    return
}

$repository = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..'))
$gameDataPath = Join-Path $repository 'assets' 'game-data-v2.json'
$encyclopediaPath = Join-Path $repository 'assets' 'encyclopedia-v3.json'
$gameDataHeader = Get-AssetHeader $gameDataPath
$encyclopediaHeader = Get-AssetHeader $encyclopediaPath

if ($gameDataHeader.Format -ne 'genshin-go-game-data' -or $gameDataHeader.Version -ne 2) {
    throw "assets/game-data-v2.json 的 format/version 不是 game-data v2：$($gameDataHeader.Format) v$($gameDataHeader.Version)"
}
if ($encyclopediaHeader.Format -ne 'genshin-go-encyclopedia' -or $encyclopediaHeader.Version -ne 3) {
    throw "assets/encyclopedia-v3.json 的 format/version 不是 encyclopedia v3：$($encyclopediaHeader.Format) v$($encyclopediaHeader.Version)"
}
if ($gameDataHeader.SourceRevision -ne $encyclopediaHeader.SourceRevision) {
    throw 'assets/game-data-v2.json 与 assets/encyclopedia-v3.json 的 sourceRevision 不一致，请先修复仓库数据一致性'
}
if ($gameDataHeader.GameVersion -ne $encyclopediaHeader.GameVersion) {
    throw 'assets/game-data-v2.json 与 assets/encyclopedia-v3.json 的 gameVersion 不一致，请先修复仓库数据一致性'
}

Write-Host "仓库当前数据版本：gameVersion $($gameDataHeader.GameVersion)"
Write-Host "仓库记录的上游修订：$($gameDataHeader.SourceRevision)"
Write-Host '检查上游最新 HEAD：'
$latest = @{}
foreach ($upstream in $script:Upstreams) {
    $latest[$upstream.Key] = Get-UpstreamHead -Name $upstream.Label -Url $upstream.Url
}
$changes = @(Compare-UpstreamRevisions -Recorded $gameDataHeader.Revisions -Latest $latest)
foreach ($change in $changes) {
    if ($change.Changed) {
        Write-Host "  $($change.Label): $($change.Old) -> $($change.New)（有更新）"
    } else {
        Write-Host "  $($change.Label): $($change.Old)（无变化）"
    }
}

$changedRows = @($changes | Where-Object { $_.Changed })
if ($changedRows.Count -eq 0) {
    Write-Host '上游数据仓库无更新：跳过克隆、生成与提交。'
    return
}
if ($CheckOnly) {
    Write-Host "CheckOnly：检测到 $($changedRows.Count) 个上游仓库有更新，跳过克隆、生成与提交。"
    return
}

$resolvedGameVersion = if ([string]::IsNullOrWhiteSpace($GameVersion)) {
    $gameDataHeader.GameVersion
} else {
    $GameVersion.Trim()
}
if ($resolvedGameVersion -notmatch '^\d+\.\d+$') {
    throw "gameVersion 格式非法（应为 major.minor）：$resolvedGameVersion"
}
$resolvedGeneratedAt = if ([string]::IsNullOrWhiteSpace($GeneratedAt)) {
    [DateTime]::UtcNow.ToString('yyyy-MM-ddTHH:mm:ssZ', [Globalization.CultureInfo]::InvariantCulture)
} else {
    $GeneratedAt.Trim()
}
if ($resolvedGeneratedAt -notmatch '^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}Z$') {
    throw "generatedAt 必须是 RFC3339 UTC 秒精度时间：$resolvedGeneratedAt"
}

$tempBase = if ([string]::IsNullOrWhiteSpace($env:RUNNER_TEMP)) {
    [IO.Path]::GetTempPath()
} else {
    $env:RUNNER_TEMP
}
$tempBase = [IO.Path]::GetFullPath($tempBase)
$workRoot = Join-Path $tempBase ('genshin-go-data-update-' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $workRoot | Out-Null

try {
    $actualHeads = @{}
    foreach ($upstream in $script:Upstreams) {
        $checkoutPath = Join-Path $workRoot $upstream.Directory
        $actualHeads[$upstream.Key] = Initialize-UpstreamCheckout -Upstream $upstream -Path $checkoutPath
    }
    $changes = @(Compare-UpstreamRevisions -Recorded $gameDataHeader.Revisions -Latest $actualHeads)
    $changedRows = @($changes | Where-Object { $_.Changed })
    if ($changedRows.Count -eq 0) {
        Write-Host '检出后的上游 HEAD 与仓库记录一致：跳过生成与提交。'
        return
    }

    Push-Location $repository
    try {
        Write-Host '构建 genshin-data-gen（release）...'
        & cargo build --locked --release -p genshin-data-gen
        if ($LASTEXITCODE -ne 0) {
            throw "cargo build --locked --release -p genshin-data-gen 失败（退出码 $LASTEXITCODE）"
        }
    } finally {
        Pop-Location
    }
    $toolName = if ($IsWindows) { 'genshin-data-gen.exe' } else { 'genshin-data-gen' }
    $tool = Join-Path $repository 'target' 'release' $toolName
    if (-not (Test-Path -LiteralPath $tool -PathType Leaf)) {
        throw "未找到构建产物：$tool"
    }

    $animePath = Join-Path $workRoot 'AnimeGameData'
    $snapPath = Join-Path $workRoot 'Snap.Metadata'
    $dbPath = Join-Path $workRoot 'genshin-db'
    $repositoryData = Join-Path $workRoot 'data-repository'
    $dist = Join-Path $workRoot 'dist'

    Write-Host "生成数据仓库（gameVersion $resolvedGameVersion，generatedAt $resolvedGeneratedAt）..."
    & $tool build --anime-game-data $animePath --snap-metadata $snapPath --genshin-db $dbPath `
        --output $repositoryData --game-version $resolvedGameVersion `
        --generated-at $resolvedGeneratedAt --overwrite
    if ($LASTEXITCODE -ne 0) {
        throw "genshin-data-gen build 失败（退出码 $LASTEXITCODE）"
    }
    & $tool verify --repository $repositoryData
    if ($LASTEXITCODE -ne 0) {
        throw "genshin-data-gen verify --repository 失败（退出码 $LASTEXITCODE）"
    }
    & $tool pack --repository $repositoryData --output $dist --overwrite
    if ($LASTEXITCODE -ne 0) {
        throw "genshin-data-gen pack 失败（退出码 $LASTEXITCODE）"
    }
    & $tool verify --dist $dist --release-minimums
    if ($LASTEXITCODE -ne 0) {
        throw "genshin-data-gen verify --dist --release-minimums 失败（退出码 $LASTEXITCODE）"
    }

    $artifactNames = @(
        'encyclopedia-v3.json',
        'encyclopedia-v3.json.deflate',
        'game-data-v2.json',
        'game-data-v2.json.deflate'
    )
    $artifactSummary = @()
    foreach ($name in $artifactNames) {
        $artifactPath = Join-Path $dist $name
        if (-not (Test-Path -LiteralPath $artifactPath -PathType Leaf)) {
            throw "打包产物缺失：$artifactPath"
        }
        $artifactSummary += [pscustomobject]@{
            Name = $name
            Bytes = (Get-Item -LiteralPath $artifactPath).Length
            Sha256 = (Get-FileHash -LiteralPath $artifactPath -Algorithm SHA256).Hash.ToLowerInvariant()
        }
    }

    $newGameDataHeader = Get-AssetHeader (Join-Path $dist 'game-data-v2.json')
    $newEncyclopediaHeader = Get-AssetHeader (Join-Path $dist 'encyclopedia-v3.json')
    if ($newGameDataHeader.SourceRevision -ne $newEncyclopediaHeader.SourceRevision) {
        throw '新生成的两份产物 sourceRevision 不一致'
    }
    if ($newGameDataHeader.GameVersion -ne $resolvedGameVersion -or
        $newGameDataHeader.GeneratedAt -ne $resolvedGeneratedAt) {
        throw '新生成产物的 gameVersion/generatedAt 与请求参数不一致'
    }
    foreach ($upstream in $script:Upstreams) {
        if ($newGameDataHeader.Revisions[$upstream.Key] -ne $actualHeads[$upstream.Key]) {
            throw "新生成产物记录的 $($upstream.Label) 修订与检出 HEAD 不一致"
        }
    }

    Write-Host ''
    Write-Host '上游版本变更摘要：'
    foreach ($change in $changes) {
        if ($change.Changed) {
            Write-Host "  $($change.Label): $($change.Old) -> $($change.New)"
        } else {
            Write-Host "  $($change.Label): $($change.New)（未变化）"
        }
    }
    Write-Host '生成结果摘要：'
    Write-Host "  gameVersion: $resolvedGameVersion"
    Write-Host "  generatedAt: $resolvedGeneratedAt"
    Write-Host "  sourceRevision: $($newGameDataHeader.SourceRevision)"
    foreach ($artifact in $artifactSummary) {
        Write-Host "  $($artifact.Name): $($artifact.Bytes) 字节，SHA-256 $($artifact.Sha256)"
    }

    $assetsDirectory = Join-Path $repository 'assets'
    foreach ($name in $artifactNames) {
        Copy-Item -LiteralPath (Join-Path $dist $name) -Destination (Join-Path $assetsDirectory $name) -Force
    }
    $assetRelative = @($artifactNames | ForEach-Object { "assets/$_" })
    $diffArgs = @('-C', $repository, 'diff', '--quiet', '--') + $assetRelative
    & git @diffArgs
    $diffCode = $LASTEXITCODE
    if ($diffCode -eq 0) {
        Write-Host '上游已变化，但生成产物与仓库现有 assets 逐字节一致：不创建提交。'
        return
    }
    if ($diffCode -ne 1) {
        throw "git diff 失败（退出码 $diffCode）"
    }

    $commitDate = [DateTime]::UtcNow.ToString('yyyy-MM-dd', [Globalization.CultureInfo]::InvariantCulture)
    $title = "chore(data): 每日同步上游游戏数据（$commitDate）"
    $messageLines = @('上游数据仓库更新：')
    foreach ($change in $changes) {
        if ($change.Changed) {
            $messageLines += "- $($change.Label): $($change.Old) -> $($change.New)"
        } else {
            $messageLines += "- $($change.Label): $($change.New)（未变化）"
        }
    }
    $messageLines += ''
    $messageLines += '生成结果：'
    $messageLines += "- gameVersion: $resolvedGameVersion"
    $messageLines += "- generatedAt: $resolvedGeneratedAt"
    $messageLines += "- sourceRevision: $($newGameDataHeader.SourceRevision)"
    foreach ($artifact in $artifactSummary) {
        $messageLines += "- $($artifact.Name): $($artifact.Bytes) 字节，SHA-256 $($artifact.Sha256)"
    }
    $message = $title + "`n`n" + ($messageLines -join "`n") + "`n"
    $messageFile = Join-Path $workRoot 'commit-message.txt'
    [IO.File]::WriteAllText($messageFile, $message, [Text.UTF8Encoding]::new($false))

    $addArgs = @('-C', $repository, 'add', '--') + $assetRelative
    & git @addArgs
    if ($LASTEXITCODE -ne 0) {
        throw "git add 失败（退出码 $LASTEXITCODE）"
    }
    & git -C $repository -c 'user.name=github-actions[bot]' `
        -c 'user.email=41898282+github-actions[bot]@users.noreply.github.com' `
        commit -F $messageFile
    if ($LASTEXITCODE -ne 0) {
        throw "git commit 失败（退出码 $LASTEXITCODE）"
    }
    Write-Host "已创建提交：$title"

    if ($NoPush) {
        Write-Host '已指定 -NoPush：跳过 fetch/rebase/push。'
        return
    }

    $pushed = $false
    for ($attempt = 1; $attempt -le 3; $attempt++) {
        & git -C $repository fetch origin main
        if ($LASTEXITCODE -ne 0) {
            throw "git fetch origin main 失败（退出码 $LASTEXITCODE）"
        }
        & git -C $repository rebase FETCH_HEAD
        if ($LASTEXITCODE -ne 0) {
            & git -C $repository rebase --abort *> $null
            throw '数据提交 rebase 到 origin/main 时发生冲突：已中止 rebase，请人工合并后重跑'
        }
        & git -C $repository push origin HEAD:main
        if ($LASTEXITCODE -eq 0) {
            $pushed = $true
            Write-Host "已推送数据提交到 origin/main（第 $attempt 次尝试）。"
            break
        }
        if ($attempt -lt 3) {
            Write-Host "推送 origin/main 失败（退出码 $LASTEXITCODE），5 秒后重试..."
            Start-Sleep -Seconds 5
        }
    }
    if (-not $pushed) {
        throw '推送数据提交到 origin/main 失败（已重试 3 次）'
    }
} finally {
    if (Test-Path -LiteralPath $workRoot) {
        try {
            Remove-Item -LiteralPath $workRoot -Recurse -Force
        } catch {
            Write-Warning "清理临时目录失败：$workRoot（$($_.Exception.Message)）"
        }
    }
}
