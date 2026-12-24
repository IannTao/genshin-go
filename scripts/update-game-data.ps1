#requires -Version 7.2
<#
.SYNOPSIS
    检查三个上游游戏数据仓库，有更新时重新生成并提交 assets/ 下的数据产物。

.DESCRIPTION
    先读取仓库当前 assets/game-data-v2.json 与 assets/encyclopedia-v3.json 记录的
    gameVersion 与 sourceRevision（格式为
    animeGameData@<sha>;genshinDb@<sha>;snapMetadata@<sha>），再以 git ls-remote
    读取三个上游默认分支 HEAD。上游全部未变化时直接成功退出：不构建、不克隆、
    不提交，但仍会核对两个 GitHub Release（genshin-db / game-data）的版本化资产
    与仓库 assets/ 是否一致，缺失或 SHA-256 不一致时自动补发。

    任一上游 HEAD 变化时，使用 blobless + sparse checkout 只检出 genshin-data-gen
    实际读取的目录与文件（避免检出上游仓库里与生成无关的大体积历史与资源），
    依次运行 build、verify --repository、pack、verify --dist --release-minimums。
    四个产物复制到 assets/ 后仅在内容实际变化时提交到 main，并在推送前
    fetch + rebase origin/main；rebase 冲突或任何一步失败都会非零退出。
    推送成功后（或上游无更新但 Release 资产缺失/不一致时）复用
    publish-encyclopedia-v3.ps1 与 publish-game-data.ps1 发布对应数据包：
    仅对不一致的包调用 -Apply，发布后复核 Release 资产 SHA-256 与 assets/ 一致；
    发布失败会明确报错并以非零退出码中止。

    观测枢快照不在每日自动更新范围内：数据产物保持与现有仓库构建一致的纯三源输入。

.PARAMETER CheckOnly
    只读取上游 HEAD 并与仓库记录比较，不克隆、不生成、不提交，也不检查或发布 Release。

.PARAMETER NoPush
    创建本地提交但不 fetch/rebase/push，并跳过 Release 资产核对与发布；仅用于本地演练。

.PARAMETER GameVersion
    写入产物的 gameVersion（major.minor）；默认从 genshin-db 的 src/data/version/*.json
    自动识别最高版本，不再沿用 assets/game-data-v2.json 的旧值。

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
$script:ReleaseRepository = 'IannTao/genshin-go'
$script:ReleasePacks = @(
    [pscustomobject]@{
        Tag = 'genshin-db'
        Publisher = 'publish-encyclopedia-v3.ps1'
        Assets = @('encyclopedia-v3.json', 'encyclopedia-v3.json.deflate', 'official-icon-overrides.json')
    }
    [pscustomobject]@{
        Tag = 'game-data'
        Publisher = 'publish-game-data.ps1'
        Assets = @('game-data-v2.json', 'game-data-v2.json.deflate')
    }
)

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

function Get-UpstreamGameVersion {
    [CmdletBinding()]
    param(
        [Parameter(Mandatory)]
        [string]$GenshinDbPath
    )

    $versionDirectory = Join-Path $GenshinDbPath 'src' 'data' 'version'
    if (-not (Test-Path -LiteralPath $versionDirectory -PathType Container)) {
        throw "genshin-db 缺少版本元数据目录：$versionDirectory"
    }
    $files = @(Get-ChildItem -LiteralPath $versionDirectory -Filter '*.json' -File | Sort-Object Name)
    if ($files.Count -eq 0) {
        throw "genshin-db 版本元数据目录为空：$versionDirectory"
    }
    $best = $null
    foreach ($file in $files) {
        $document = [IO.File]::ReadAllText($file.FullName, [Text.Encoding]::UTF8) |
            ConvertFrom-Json -AsHashtable
        if ($document -isnot [System.Collections.IDictionary]) { continue }
        foreach ($value in $document.Values) {
            if ($value -isnot [string]) { continue }
            $match = [regex]::Match($value.Trim(), '^(\d+)\.(\d+)$')
            if (-not $match.Success) { continue }
            $candidate = [pscustomobject]@{
                Text = $match.Value
                Major = [int]$match.Groups[1].Value
                Minor = [int]$match.Groups[2].Value
            }
            if ($null -eq $best -or $candidate.Major -gt $best.Major -or
                ($candidate.Major -eq $best.Major -and $candidate.Minor -gt $best.Minor)) {
                $best = $candidate
            }
        }
    }
    if ($null -eq $best) {
        throw "genshin-db 版本文件未提供任何 major.minor 版本号：$versionDirectory"
    }
    return $best.Text
}

function Resolve-GameVersion {
    [CmdletBinding()]
    param(
        [AllowEmptyString()]
        [string]$Requested = '',
        [Parameter(Mandatory)]
        [string]$GenshinDbPath
    )

    $resolved = if ([string]::IsNullOrWhiteSpace($Requested)) {
        Get-UpstreamGameVersion -GenshinDbPath $GenshinDbPath
    } else {
        $Requested.Trim()
    }
    if ($resolved -notmatch '^\d+\.\d+$') {
        throw "gameVersion 格式非法（应为 major.minor）：$resolved"
    }
    return $resolved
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
    # 丢弃 git 的 stdout：git checkout 等命令会向 stdout 打印分支状态，
    # 若未捕获会混入函数返回值，导致调用方把提示文本当成 HEAD。
    $null = & git @cloneArgs
    if ($LASTEXITCODE -ne 0) {
        throw "克隆上游 $($Upstream.Label) 失败（退出码 $LASTEXITCODE）"
    }
    $null = & git -C $Path sparse-checkout init --no-cone
    if ($LASTEXITCODE -ne 0) {
        throw "初始化上游 $($Upstream.Label) 的 sparse checkout 失败（退出码 $LASTEXITCODE）"
    }
    $sparseArgs = @('-C', $Path, 'sparse-checkout', 'set', '--no-cone') + $Upstream.SparsePaths
    $null = & git @sparseArgs
    if ($LASTEXITCODE -ne 0) {
        throw "配置上游 $($Upstream.Label) 的 sparse checkout 失败（退出码 $LASTEXITCODE）"
    }
    $null = & git -C $Path checkout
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

function Assert-GeneratedUpstreamHeads {
    [CmdletBinding()]
    param(
        [Parameter(Mandatory)]
        [System.Collections.IDictionary]$Revisions,
        [Parameter(Mandatory)]
        [System.Collections.IDictionary]$ExpectedHeads
    )

    foreach ($upstream in $script:Upstreams) {
        $key = $upstream.Key
        if (-not $Revisions.Contains($key)) {
            throw "新生成产物缺少 $($upstream.Label) 修订"
        }
        if (-not $ExpectedHeads.Contains($key)) {
            throw "检出结果缺少 $($upstream.Label) HEAD"
        }
        $generated = [string]$Revisions[$key]
        $expected = [string]$ExpectedHeads[$key]
        if ($generated -ne $expected) {
            throw "新生成产物记录的 $($upstream.Label) 修订与检出 HEAD 不一致：产物 $generated，HEAD $expected"
        }
    }
}

function Get-Sha256Hex {
    [CmdletBinding()]
    param(
        [Parameter(Mandatory)]
        [string]$Path
    )

    if (-not (Test-Path -LiteralPath $Path -PathType Leaf)) {
        throw "缺少文件：$Path"
    }
    return (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant()
}

function Get-LocalAssetHashes {
    [CmdletBinding()]
    param(
        [Parameter(Mandatory)]
        [string]$AssetsDirectory,
        [Parameter(Mandatory)]
        [string[]]$Names
    )

    $hashes = @{}
    foreach ($name in $Names) {
        $hashes[$name] = Get-Sha256Hex (Join-Path $AssetsDirectory $name)
    }
    return $hashes
}

function Invoke-IconOverrideRefresh {
    [CmdletBinding()]
    param(
        [Parameter(Mandatory)]
        [string]$Repository,
        [scriptblock]$Runner = $null
    )

    $scriptPath = Join-Path $Repository 'scripts' 'refresh-official-icon-overrides.mjs'
    Write-Host '刷新官方图标覆盖表（HoYoWiki；失败时保留现有已验证覆盖项）...'
    $result = if ($null -eq $Runner) {
        $node = Get-Command node -ErrorAction SilentlyContinue
        if ($null -eq $node) {
            [pscustomobject]@{ ExitCode = 127; Lines = @('未找到 node') }
        } elseif (-not (Test-Path -LiteralPath $scriptPath -PathType Leaf)) {
            [pscustomobject]@{ ExitCode = 127; Lines = @("找不到刷新脚本：$scriptPath") }
        } else {
            $PSNativeCommandUseErrorActionPreference = $false
            try {
                $lines = @(& $node.Source $scriptPath 2>&1 | ForEach-Object { [string]$_ })
                $exitCode = $LASTEXITCODE
            } catch {
                $lines = @($_.Exception.Message)
                $exitCode = 1
            }
            [pscustomobject]@{ ExitCode = $exitCode; Lines = $lines }
        }
    } else {
        & $Runner $scriptPath
    }
    if ($null -eq $result) {
        Write-Warning '官方图标覆盖表刷新未返回结果，保留现有 assets/official-icon-overrides.json'
        return $false
    }
    $lines = @($result.Lines | ForEach-Object { [string]$_ } | Where-Object { -not [string]::IsNullOrWhiteSpace($_) })
    if ([int]$result.ExitCode -ne 0) {
        $detail = if ($lines.Count -gt 0) { $lines -join ' | ' } else { '无输出' }
        Write-Warning "官方图标覆盖表刷新失败（退出码 $($result.ExitCode)），保留现有 assets/official-icon-overrides.json：$detail"
        return $false
    }
    foreach ($line in $lines) {
        Write-Host "  [icon-overrides] $line"
    }
    return $true
}

function Publish-DataCommit {
    [CmdletBinding()]
    param(
        [Parameter(Mandatory)]
        [string]$Repository
    )

    $pushed = $false
    for ($attempt = 1; $attempt -le 3; $attempt++) {
        & git -C $Repository fetch origin main
        if ($LASTEXITCODE -ne 0) {
            throw "git fetch origin main 失败（退出码 $LASTEXITCODE）"
        }
        & git -C $Repository rebase FETCH_HEAD
        if ($LASTEXITCODE -ne 0) {
            & git -C $Repository rebase --abort *> $null
            throw '数据提交 rebase 到 origin/main 时发生冲突：已中止 rebase，请人工合并后重跑'
        }
        & git -C $Repository push origin HEAD:main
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
}

function ConvertFrom-ReleaseAssetsJson {
    [CmdletBinding()]
    param(
        [AllowEmptyString()]
        [string]$Json
    )

    $assets = @{}
    if ([string]::IsNullOrWhiteSpace($Json)) {
        return $assets
    }
    $document = $Json | ConvertFrom-Json
    if ($null -eq $document -or $null -eq $document.assets) {
        return $assets
    }
    foreach ($asset in @($document.assets)) {
        if ($null -eq $asset) { continue }
        $name = [string]$asset.name
        if ([string]::IsNullOrWhiteSpace($name)) { continue }
        $digest = [string]$asset.digest
        $value = ''
        if ($digest -match '^sha256:([0-9a-fA-F]{64})$') {
            $value = $Matches[1].ToLowerInvariant()
        }
        $assets[$name] = $value
    }
    return $assets
}

function Get-RemoteReleaseAssets {
    [CmdletBinding()]
    param(
        [Parameter(Mandatory)]
        [string]$Tag,
        [Parameter(Mandatory)]
        [string]$RepositorySlug
    )

    if (-not (Get-Command gh -ErrorAction SilentlyContinue)) {
        throw '未找到 gh CLI，无法核对或发布 GitHub Release 资产'
    }
    $output = & gh release view $Tag --repo $RepositorySlug --json assets 2>&1
    $code = $LASTEXITCODE
    $text = (@($output | ForEach-Object { [string]$_ }) -join "`n").Trim()
    if ($code -ne 0) {
        Write-Warning "读取 $RepositorySlug 的 $Tag Release 资产失败（退出码 $code）：$text；按资产缺失处理并尝试发布补齐"
        return @{ Exists = $false; Assets = @{}; Error = $text }
    }
    return @{
        Exists = $true
        Assets = (ConvertFrom-ReleaseAssetsJson -Json $text)
        Error = ''
    }
}

function Get-ReleasePackPlan {
    [CmdletBinding()]
    param(
        [Parameter(Mandatory)]
        [pscustomobject]$Pack,
        [Parameter(Mandatory)]
        [System.Collections.IDictionary]$LocalHashes,
        [Parameter(Mandatory)]
        [System.Collections.IDictionary]$RemoteAssets
    )

    $reasons = @()
    foreach ($name in $Pack.Assets) {
        if (-not $LocalHashes.Contains($name)) {
            throw "本地缺少待发布资产哈希：$name"
        }
        $local = [string]$LocalHashes[$name]
        if (-not $RemoteAssets.Contains($name)) {
            $reasons += "$name 缺失"
            continue
        }
        $remote = [string]$RemoteAssets[$name]
        if ([string]::IsNullOrWhiteSpace($remote)) {
            $reasons += "$name 缺少 Release SHA-256 摘要"
        } elseif ($remote -ne $local) {
            $reasons += "$name SHA-256 不一致（本地 $local，Release $remote）"
        }
    }
    return [pscustomobject]@{
        Tag = [string]$Pack.Tag
        Publisher = [string]$Pack.Publisher
        Assets = @($Pack.Assets)
        NeedsPublish = ($reasons.Count -gt 0)
        Reasons = @($reasons)
    }
}

function Sync-ReleaseAssets {
    [CmdletBinding()]
    param(
        [Parameter(Mandatory)]
        [string]$Repository,
        [string]$RepositorySlug = $script:ReleaseRepository,
        [scriptblock]$ReadRemoteAssets = $null,
        [scriptblock]$PublishPack = $null
    )

    $assetsSource = Join-Path $Repository 'assets'
    $stageRoot = Join-Path ([IO.Path]::GetTempPath()) ('genshin-go-release-stage-' + [guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Path $stageRoot -Force | Out-Null
    try {
        $assetNames = @($script:ReleasePacks | ForEach-Object { $_.Assets })
        foreach ($name in $assetNames) {
            $source = Join-Path $assetsSource $name
            if (-not (Test-Path -LiteralPath $source -PathType Leaf)) {
                throw "仓库 assets 缺少待发布资产：$source"
            }
            Copy-Item -LiteralPath $source -Destination (Join-Path $stageRoot $name) -Force
        }
        $localHashes = Get-LocalAssetHashes -AssetsDirectory $stageRoot -Names $assetNames

        Write-Host '核对 Release 版本化资产与仓库 assets/（SHA-256）...'
        foreach ($pack in $script:ReleasePacks) {
            if ($null -eq $ReadRemoteAssets) {
                $remoteAssets = (Get-RemoteReleaseAssets -Tag $pack.Tag -RepositorySlug $RepositorySlug).Assets
            } else {
                $remoteAssets = & $ReadRemoteAssets $pack.Tag
            }
            if ($null -eq $remoteAssets) { $remoteAssets = @{} }
            $plan = Get-ReleasePackPlan -Pack $pack -LocalHashes $localHashes -RemoteAssets $remoteAssets
            if (-not $plan.NeedsPublish) {
                Write-Host "  $($pack.Tag): 无需发布，Release 资产与 assets 一致。"
                continue
            }

            Write-Host "  $($pack.Tag): 需要发布（$($plan.Reasons -join '；')）"
            $publisherPath = Join-Path $PSScriptRoot $pack.Publisher
            if (-not (Test-Path -LiteralPath $publisherPath -PathType Leaf)) {
                throw "找不到发布脚本：$publisherPath"
            }
            try {
                if ($null -eq $PublishPack) {
                    $pwsh = Get-Command pwsh -ErrorAction SilentlyContinue
                    if ($null -eq $pwsh) {
                        throw '未找到 pwsh（PowerShell 7）'
                    }
                    & $pwsh.Source -NoProfile -File $publisherPath -Dist $stageRoot -Apply
                    if ($LASTEXITCODE -ne 0) {
                        throw "发布脚本 $($pack.Publisher) 返回非零退出码 $LASTEXITCODE"
                    }
                } else {
                    & $PublishPack $plan $stageRoot $publisherPath
                }
            } catch {
                $detail = $_.Exception.Message
                throw "自动发布 $($pack.Tag) 失败：$detail。修复后可在本地执行 pwsh -NoProfile -File ./scripts/$($pack.Publisher) -Dist <dist目录> -Apply 手动补发，并用 gh release view $($pack.Tag) --repo $RepositorySlug --json assets 核对。"
            }

            if ($null -eq $ReadRemoteAssets) {
                $afterAssets = (Get-RemoteReleaseAssets -Tag $pack.Tag -RepositorySlug $RepositorySlug).Assets
            } else {
                $afterAssets = & $ReadRemoteAssets $pack.Tag
            }
            if ($null -eq $afterAssets) { $afterAssets = @{} }
            $afterPlan = Get-ReleasePackPlan -Pack $pack -LocalHashes $localHashes -RemoteAssets $afterAssets
            if ($afterPlan.NeedsPublish) {
                throw "自动发布 $($pack.Tag) 后复核 Release 资产仍不一致：$($afterPlan.Reasons -join '；')。请人工执行 pwsh -NoProfile -File ./scripts/$($pack.Publisher) -Dist <dist目录> -Apply 补发并核对。"
            }
            Write-Host "  $($pack.Tag): 发布后复核通过，Release 资产与 assets SHA-256 一致。"
        }
    } finally {
        if (Test-Path -LiteralPath $stageRoot) {
            Remove-Item -LiteralPath $stageRoot -Recurse -Force -ErrorAction SilentlyContinue
        }
    }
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

        $fakeDb = Join-Path $work 'genshin-db'
        $fakeVersionDir = Join-Path $fakeDb 'src/data/version'
        New-Item -ItemType Directory -Path $fakeVersionDir -Force | Out-Null
        $utf8 = [Text.UTF8Encoding]::new($false)
        [IO.File]::WriteAllText(
            (Join-Path $fakeVersionDir 'characters.json'),
            '{"a":"7.2","b":"7.3","c":"1.0"}',
            $utf8
        )
        [IO.File]::WriteAllText(
            (Join-Path $fakeVersionDir 'materials.json'),
            '{"x":"7.3","y":"","z":{"nested":"9.9"}}',
            $utf8
        )
        if ((Get-UpstreamGameVersion -GenshinDbPath $fakeDb) -ne '7.3') {
            throw '自测失败：应从 genshin-db 版本元数据识别最高 major.minor 版本 7.3'
        }
        if ((Resolve-GameVersion -GenshinDbPath $fakeDb) -ne '7.3') {
            throw '自测失败：未显式指定 gameVersion 时应自动识别为 7.3'
        }
        if ((Resolve-GameVersion -Requested ' 7.2 ' -GenshinDbPath $fakeDb) -ne '7.2') {
            throw '自测失败：显式 -GameVersion 应覆盖自动识别结果'
        }
        Assert-SelfTestRejects {
            Resolve-GameVersion -Requested '7' -GenshinDbPath $fakeDb
        } '非法 gameVersion 应被拒绝'
        Assert-SelfTestRejects {
            Get-UpstreamGameVersion -GenshinDbPath (Join-Path $work 'missing-db')
        } '缺少 genshin-db 版本目录应被拒绝'
        $emptyDb = Join-Path $work 'empty-db'
        $emptyVersionDir = Join-Path $emptyDb 'src/data/version'
        New-Item -ItemType Directory -Path $emptyVersionDir -Force | Out-Null
        [IO.File]::WriteAllText(
            (Join-Path $emptyVersionDir 'characters.json'),
            '{"a":""}',
            $utf8
        )
        Assert-SelfTestRejects {
            Get-UpstreamGameVersion -GenshinDbPath $emptyDb
        } '版本文件没有合法 major.minor 时应被拒绝'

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

        Assert-GeneratedUpstreamHeads -Revisions $header.Revisions -ExpectedHeads @{
            animeGameData = $shaA
            genshinDb = $shaB
            snapMetadata = $shaC
        }
        Assert-SelfTestRejects {
            Assert-GeneratedUpstreamHeads -Revisions $header.Revisions -ExpectedHeads @{
                animeGameData = $shaD
                genshinDb = $shaB
                snapMetadata = $shaC
            }
        } '产物修订与检出 HEAD 不一致时应拒绝'
        Assert-SelfTestRejects {
            Assert-GeneratedUpstreamHeads -Revisions $header.Revisions -ExpectedHeads @{
                animeGameData = $shaA
                genshinDb = $shaB
            }
        } '检出结果缺少上游 HEAD 时应拒绝'

        $fixtureUpstream = Join-Path $work 'fixture-upstream'
        New-Item -ItemType Directory -Path $fixtureUpstream -Force | Out-Null
        $fixtureGit = {
            param([string[]]$Arguments)
            $result = & git @Arguments 2>&1
            if ($LASTEXITCODE -ne 0) {
                throw "自测失败：git $($Arguments -join ' ') 失败（退出码 $LASTEXITCODE）：$($result -join ' ')"
            }
            return $result
        }
        $null = & $fixtureGit @('init', '-q', '-b', 'main', $fixtureUpstream)
        [IO.File]::WriteAllText((Join-Path $fixtureUpstream 'a.txt'), 'a', $utf8)
        [IO.File]::WriteAllText((Join-Path $fixtureUpstream 'b.txt'), 'b', $utf8)
        $null = & $fixtureGit @('-C', $fixtureUpstream, 'add', '--', 'a.txt', 'b.txt')
        $null = & $fixtureGit @('-C', $fixtureUpstream, '-c', 'user.name=selftest',
            '-c', 'user.email=selftest@example.invalid', 'commit', '-q', '-m', 'fixture')
        $fixtureHead = ((& git -C $fixtureUpstream rev-parse HEAD) | Out-String).Trim()
        $fixtureCheckout = Join-Path $work 'fixture-checkout'
        $fixtureResult = @(Initialize-UpstreamCheckout -Upstream ([pscustomobject]@{
                    Key = 'fixture'
                    Label = 'Fixture'
                    Url = $fixtureUpstream
                    Directory = 'Fixture'
                    SparsePaths = @('/a.txt')
                    RequiredFiles = @('a.txt')
                    RequiredDirectories = @()
                }) -Path $fixtureCheckout)
        if ($fixtureResult.Count -ne 1 -or $fixtureResult[0] -isnot [string] -or
            $fixtureResult[0] -ne $fixtureHead) {
            throw "自测失败：检出函数应只返回检出后的 HEAD，实际：$($fixtureResult -join ' | ')"
        }

        $sampleJson = '{"assets":[{"name":"a.json","digest":"sha256:' + ('A' * 64) +
            '"},{"name":"b.json","digest":null}]}'
        $parsedAssets = ConvertFrom-ReleaseAssetsJson -Json $sampleJson
        if ($parsedAssets['a.json'] -ne ('a' * 64) -or
            -not $parsedAssets.Contains('b.json') -or
            -not [string]::IsNullOrEmpty([string]$parsedAssets['b.json'])) {
            throw '自测失败：Release 资产 JSON 摘要解析不匹配'
        }

        $fakeAssetsDir = Join-Path $work 'assets'
        New-Item -ItemType Directory -Path $fakeAssetsDir | Out-Null
        foreach ($pack in $script:ReleasePacks) {
            foreach ($name in $pack.Assets) {
                [IO.File]::WriteAllText(
                    (Join-Path $fakeAssetsDir $name),
                    "fixture:$name",
                    [Text.UTF8Encoding]::new($false)
                )
            }
        }
        $allAssetNames = @($script:ReleasePacks | ForEach-Object { $_.Assets })
        $localHashes = Get-LocalAssetHashes -AssetsDirectory $fakeAssetsDir -Names $allAssetNames
        $encyclopediaPack = $script:ReleasePacks | Where-Object { $_.Tag -eq 'genshin-db' }
        $gameDataPack = $script:ReleasePacks | Where-Object { $_.Tag -eq 'game-data' }
        if (-not ($encyclopediaPack.Assets -contains 'official-icon-overrides.json')) {
            throw '自测失败：genshin-db 发布包应包含 official-icon-overrides.json 覆盖表资产'
        }

        $consistentRemote = @{}
        foreach ($name in $allAssetNames) { $consistentRemote[$name] = $localHashes[$name] }
        $plan = Get-ReleasePackPlan -Pack $encyclopediaPack -LocalHashes $localHashes -RemoteAssets $consistentRemote
        if ($plan.NeedsPublish -or $plan.Reasons.Count -ne 0) {
            throw '自测失败：Release 资产全部一致时不应计划发布'
        }
        $missingDeflateRemote = @{}
        foreach ($name in $allAssetNames) { $missingDeflateRemote[$name] = $localHashes[$name] }
        $missingDeflateRemote.Remove('game-data-v2.json.deflate')
        $plan = Get-ReleasePackPlan -Pack $gameDataPack -LocalHashes $localHashes -RemoteAssets $missingDeflateRemote
        if (-not $plan.NeedsPublish -or
            ($plan.Reasons -join ';') -notmatch 'game-data-v2\.json\.deflate 缺失') {
            throw '自测失败：Release 缺失 .deflate 应计划发布'
        }
        $mismatchRemote = @{}
        foreach ($name in $allAssetNames) { $mismatchRemote[$name] = $localHashes[$name] }
        $mismatchRemote['encyclopedia-v3.json'] = 'f' * 64
        $plan = Get-ReleasePackPlan -Pack $encyclopediaPack -LocalHashes $localHashes -RemoteAssets $mismatchRemote
        if (-not $plan.NeedsPublish -or
            ($plan.Reasons -join ';') -notmatch 'encyclopedia-v3\.json SHA-256 不一致') {
            throw '自测失败：Release 资产 SHA-256 不一致应计划发布'
        }
        $noDigestRemote = @{}
        foreach ($name in $allAssetNames) { $noDigestRemote[$name] = $localHashes[$name] }
        $noDigestRemote['game-data-v2.json'] = ''
        $plan = Get-ReleasePackPlan -Pack $gameDataPack -LocalHashes $localHashes -RemoteAssets $noDigestRemote
        if (-not $plan.NeedsPublish -or
            ($plan.Reasons -join ';') -notmatch '缺少 Release SHA-256 摘要') {
            throw '自测失败：Release 资产缺少摘要应计划发布'
        }

        $remoteByTag = @{
            'genshin-db' = @{}
            'game-data' = @{}
        }
        foreach ($pack in $script:ReleasePacks) {
            foreach ($name in $pack.Assets) {
                $remoteByTag[$pack.Tag][$name] = $localHashes[$name]
            }
        }
        $publishedTags = [Collections.Generic.List[string]]::new()
        $reader = { param($tag) $remoteByTag[$tag] }.GetNewClosure()
        $publisher = {
            param($pack, $stage, $publisherPath)
            $publishedTags.Add([string]$pack.Tag)
            foreach ($name in $pack.Assets) {
                $stageHash = (Get-FileHash -LiteralPath (Join-Path $stage $name) -Algorithm SHA256).Hash.ToLowerInvariant()
                $remoteByTag[$pack.Tag][$name] = $stageHash
            }
        }.GetNewClosure()

        Sync-ReleaseAssets -Repository $work -ReadRemoteAssets $reader -PublishPack $publisher
        if ($publishedTags.Count -ne 0) {
            throw '自测失败：Release 资产全部一致时不应调用发布脚本'
        }

        $remoteByTag['game-data'].Remove('game-data-v2.json.deflate')
        $publishedTags.Clear()
        Sync-ReleaseAssets -Repository $work -ReadRemoteAssets $reader -PublishPack $publisher
        if ($publishedTags.Count -ne 1 -or $publishedTags[0] -ne 'game-data') {
            throw "自测失败：仅 game-data 缺 .deflate 时只应发布 game-data，实际：$($publishedTags -join ',')"
        }

        $remoteByTag['genshin-db']['encyclopedia-v3.json'] = '0' * 64
        $remoteByTag['game-data']['game-data-v2.json'] = '1' * 64
        $publishedTags.Clear()
        Sync-ReleaseAssets -Repository $work -ReadRemoteAssets $reader -PublishPack $publisher
        if ($publishedTags.Count -ne 2 -or -not ($publishedTags -contains 'genshin-db') -or
            -not ($publishedTags -contains 'game-data')) {
            throw "自测失败：两个包不一致时都应发布，实际：$($publishedTags -join ',')"
        }

        $remoteByTag['game-data'].Remove('game-data-v2.json.deflate')
        $publishedTags.Clear()
        $failingPublisher = {
            param($pack, $stage, $publisherPath)
            throw '模拟上传失败'
        }.GetNewClosure()
        $failureMessage = ''
        try {
            Sync-ReleaseAssets -Repository $work -ReadRemoteAssets $reader -PublishPack $failingPublisher
        } catch {
            $failureMessage = $_.Exception.Message
        }
        if ($failureMessage -notmatch '自动发布 game-data 失败' -or
            $failureMessage -notmatch '模拟上传失败' -or $failureMessage -notmatch '手动补发') {
            throw "自测失败：发布失败应给出带恢复指引的明确错误，实际：$failureMessage"
        }

        $noopPublisher = {
            param($pack, $stage, $publisherPath)
        }.GetNewClosure()
        $verifyMessage = ''
        try {
            Sync-ReleaseAssets -Repository $work -ReadRemoteAssets $reader -PublishPack $noopPublisher
        } catch {
            $verifyMessage = $_.Exception.Message
        }
        if ($verifyMessage -notmatch '复核 Release 资产仍不一致' -or
            $verifyMessage -notmatch 'game-data-v2\.json\.deflate 缺失') {
            throw "自测失败：发布后复核不一致应明确报错，实际：$verifyMessage"
        }

        $refreshSuccess = {
            param($scriptPath)
            [pscustomobject]@{ ExitCode = 0; Lines = @("wrote $scriptPath", 'changes added=2 updated=0 retained=10 removed=0') }
        }.GetNewClosure()
        if (-not (Invoke-IconOverrideRefresh -Repository $work -Runner $refreshSuccess)) {
            throw '自测失败：图标覆盖表刷新成功时应返回 true'
        }
        $refreshFailure = {
            param($scriptPath)
            [pscustomobject]@{ ExitCode = 2; Lines = @('模拟 wiki 网络失败') }
        }.GetNewClosure()
        if (Invoke-IconOverrideRefresh -Repository $work -Runner $refreshFailure) {
            throw '自测失败：图标覆盖表刷新失败时应返回 false 而不是中止日更'
        }
    } finally {
        if (Test-Path -LiteralPath $work) {
            Remove-Item -LiteralPath $work -Recurse -Force
        }
    }
    Write-Host '自测通过：sourceRevision 解析、资产头部读取、gameVersion 自动识别、上游变更比较、Release 资产核对与自动发布编排、官方图标覆盖表刷新失败告警（离线 stub）。'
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
    if ($CheckOnly) {
        Write-Host 'CheckOnly：仅核对上游修订，跳过 Release 资产核对与发布。'
        return
    }
    if ($NoPush) {
        Write-Host '已指定 -NoPush：跳过 Release 资产核对与发布。'
        return
    }
    $overridePath = Join-Path $repository 'assets' 'official-icon-overrides.json'
    $overrideBefore = if (Test-Path -LiteralPath $overridePath -PathType Leaf) {
        Get-Sha256Hex $overridePath
    } else {
        ''
    }
    $refreshSucceeded = Invoke-IconOverrideRefresh -Repository $repository
    $overrideAfter = if (Test-Path -LiteralPath $overridePath -PathType Leaf) {
        Get-Sha256Hex $overridePath
    } else {
        ''
    }
    if (-not $refreshSucceeded) {
        Write-Host '官方图标覆盖表刷新失败：保留现有 assets/official-icon-overrides.json，继续核对 Release 资产。'
    }
    if ([string]::IsNullOrWhiteSpace($overrideAfter) -or $overrideBefore -eq $overrideAfter) {
        Write-Host '官方图标覆盖表无变化：不创建提交。'
    } else {
        $overrideBytes = (Get-Item -LiteralPath $overridePath).Length
        $commitDate = [DateTime]::UtcNow.ToString('yyyy-MM-dd', [Globalization.CultureInfo]::InvariantCulture)
        $title = "chore(data): 刷新官方图标覆盖表（$commitDate）"
        $message = $title + "`n`n每日官方图标覆盖表刷新：`n" +
            "- assets/official-icon-overrides.json: $overrideBytes 字节，SHA-256 $overrideAfter`n"
        $messageFile = Join-Path ([IO.Path]::GetTempPath()) ('genshin-go-icon-overrides-' + [guid]::NewGuid().ToString('N') + '.txt')
        try {
            [IO.File]::WriteAllText($messageFile, $message, [Text.UTF8Encoding]::new($false))
            & git -C $repository add -- 'assets/official-icon-overrides.json'
            if ($LASTEXITCODE -ne 0) {
                throw "git add 官方图标覆盖表失败（退出码 $LASTEXITCODE）"
            }
            & git -C $repository -c 'user.name=github-actions[bot]' `
                -c 'user.email=41898282+github-actions[bot]@users.noreply.github.com' `
                commit -F $messageFile
            if ($LASTEXITCODE -ne 0) {
                throw "git commit 官方图标覆盖表失败（退出码 $LASTEXITCODE）"
            }
            Write-Host "已创建提交：$title"
        } finally {
            Remove-Item -LiteralPath $messageFile -Force -ErrorAction SilentlyContinue
        }
        Publish-DataCommit -Repository $repository
    }
    Sync-ReleaseAssets -Repository $repository
    return
}
if ($CheckOnly) {
    Write-Host "CheckOnly：检测到 $($changedRows.Count) 个上游仓库有更新，跳过克隆、生成与提交。"
    Write-Host 'CheckOnly：跳过 Release 资产核对与发布。'
    return
}

if (-not [string]::IsNullOrWhiteSpace($GameVersion) -and
    $GameVersion.Trim() -notmatch '^\d+\.\d+$') {
    throw "gameVersion 格式非法（应为 major.minor）：$($GameVersion.Trim())"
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

    $resolvedGameVersion = Resolve-GameVersion -Requested $GameVersion `
        -GenshinDbPath (Join-Path $workRoot 'genshin-db')
    Write-Host "识别 gameVersion：$resolvedGameVersion"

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
    Assert-GeneratedUpstreamHeads -Revisions $newGameDataHeader.Revisions -ExpectedHeads $actualHeads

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
    $overrideRelative = 'assets/official-icon-overrides.json'
    $overridePath = Join-Path $assetsDirectory 'official-icon-overrides.json'
    $overrideBefore = if (Test-Path -LiteralPath $overridePath -PathType Leaf) {
        Get-Sha256Hex $overridePath
    } else {
        ''
    }
    $refreshSucceeded = Invoke-IconOverrideRefresh -Repository $repository
    $overrideAfter = if (Test-Path -LiteralPath $overridePath -PathType Leaf) {
        Get-Sha256Hex $overridePath
    } else {
        ''
    }
    if (-not $refreshSucceeded) {
        Write-Host '官方图标覆盖表刷新失败：保留现有覆盖项，继续生成提交流程。'
    }
    $overrideChanged = -not [string]::IsNullOrWhiteSpace($overrideAfter) -and $overrideBefore -ne $overrideAfter
    if ($overrideChanged) {
        Write-Host "  官方图标覆盖表已刷新：$((Get-Item -LiteralPath $overridePath).Length) 字节，SHA-256 $overrideAfter"
    }
    $assetRelative = @($artifactNames | ForEach-Object { "assets/$_" })
    $trackedRelative = @($assetRelative)
    if (Test-Path -LiteralPath $overridePath -PathType Leaf) {
        $trackedRelative += $overrideRelative
    }
    $diffArgs = @('-C', $repository, 'diff', '--quiet', '--') + $trackedRelative
    & git @diffArgs
    $diffCode = $LASTEXITCODE
    if ($diffCode -eq 0) {
        Write-Host '上游已变化，但生成产物与仓库现有 assets 逐字节一致：不创建提交。'
        if ($NoPush) {
            Write-Host '已指定 -NoPush：跳过 Release 资产核对与发布。'
        } else {
            Sync-ReleaseAssets -Repository $repository
        }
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
    if ($overrideChanged) {
        $messageLines += "- official-icon-overrides.json: $((Get-Item -LiteralPath $overridePath).Length) 字节，SHA-256 $overrideAfter（官方图标覆盖表刷新）"
    }
    $message = $title + "`n`n" + ($messageLines -join "`n") + "`n"
    $messageFile = Join-Path $workRoot 'commit-message.txt'
    [IO.File]::WriteAllText($messageFile, $message, [Text.UTF8Encoding]::new($false))

    $addArgs = @('-C', $repository, 'add', '--') + $trackedRelative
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
        Write-Host '已指定 -NoPush：跳过 fetch/rebase/push 与 Release 资产核对与发布。'
        return
    }

    Publish-DataCommit -Repository $repository

    Sync-ReleaseAssets -Repository $repository
} finally {
    if (Test-Path -LiteralPath $workRoot) {
        try {
            Remove-Item -LiteralPath $workRoot -Recurse -Force
        } catch {
            Write-Warning "清理临时目录失败：$workRoot（$($_.Exception.Message)）"
        }
    }
}
