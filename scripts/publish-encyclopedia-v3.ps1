#requires -Version 7.2
<#
.SYNOPSIS
    Publishes the versioned `encyclopedia-v3.json` pack, its raw-deflate baseline,
    and the compiled official icon override table to the `genshin-db` release.

.DESCRIPTION
    Runs the offline `genshin-data-gen verify --dist ... --release-minimums` gate
    over the packed artifacts, then previews or uploads the versioned assets to the
    `genshin-db` release. `official-icon-overrides.json` is taken from `Dist` when
    present (the automatic release sync stages it from `assets/`), otherwise from
    the repository `assets/` directory. Existing release assets are never deleted
    or overwritten in the sense that legacy compatibility assets stay published:
    the legacy `encyclopedia.json` stays available for older builds. After an
    upload the script downloads every uploaded asset again and compares SHA-256.

    `-FromRepoAssets` skips a pre-built `Dist` and assembles a temporary dist from
    the repository `assets/` directory with all five tracked artifacts required by
    the verify gate and release flow: `encyclopedia-v3.json`,
    `encyclopedia-v3.json.deflate`, `game-data-v2.json`,
    `game-data-v2.json.deflate`, and `official-icon-overrides.json`. The temporary
    dist is always removed when the script ends, including errors and previews.
    The companion `game-data-v2.json` pair is verified in the temporary dist and
    published to the `game-data` release by `publish-game-data.ps1`; this script
    keeps uploading the same three `genshin-db` assets as `-Dist` mode.

.PARAMETER Dist
    Directory written by `genshin-data-gen pack`. Defaults to `dist`.
    Ignored when `-FromRepoAssets` is supplied.

.PARAMETER FromRepoAssets
    Assemble a temporary dist from the repository `assets/` directory instead of
    reading `-Dist`, then run the same verify, preview/upload, and SHA-256 readback
    flow. Requires all five repository artifacts to exist.

.PARAMETER Apply
    Actually upload to GitHub. Without it the script only prints the preview.

.PARAMETER SelfTest
    Runs offline asset assembly and input-resolution self-tests and exits without
    running cargo or touching GitHub.
#>
[CmdletBinding()]
param(
    [string]$Dist = (Join-Path $PSScriptRoot '..' 'dist'),
    [switch]$FromRepoAssets,
    [switch]$Apply,
    [switch]$SelfTest
)

$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)

$script:RepoSlug = 'IannTao/genshin-go'
$script:Tag = 'genshin-db'
$script:EncyclopediaAsset = 'encyclopedia-v3.json'
$script:EncyclopediaDeflateAsset = "$($script:EncyclopediaAsset).deflate"
$script:GameDataAsset = 'game-data-v2.json'
$script:GameDataDeflateAsset = "$($script:GameDataAsset).deflate"
$script:OverridesAsset = 'official-icon-overrides.json'
$script:RepoAssetNames = @(
    $script:EncyclopediaAsset,
    $script:EncyclopediaDeflateAsset,
    $script:GameDataAsset,
    $script:GameDataDeflateAsset,
    $script:OverridesAsset
)

function Get-PublishFileSha256([string]$Path) {
    return (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant()
}

function Copy-RepoAssetDist([string]$AssetsRoot) {
    foreach ($name in $script:RepoAssetNames) {
        $source = Join-Path $AssetsRoot $name
        if (-not (Test-Path -LiteralPath $source -PathType Leaf)) {
            throw "缺少仓库资产：$source"
        }
    }
    $dist = Join-Path ([IO.Path]::GetTempPath()) ('gg-encyclopedia-v3-dist-' + [guid]::NewGuid().ToString('N'))
    [void](New-Item -ItemType Directory -Path $dist -Force)
    try {
        foreach ($name in $script:RepoAssetNames) {
            Copy-Item -LiteralPath (Join-Path $AssetsRoot $name) -Destination (Join-Path $dist $name) -Force
        }
        return $dist
    } catch {
        Remove-Item -LiteralPath $dist -Recurse -Force -ErrorAction SilentlyContinue
        throw
    }
}

function Resolve-PublishInputs {
    param(
        [string]$DistPath,
        [string]$AssetsRoot,
        [bool]$RequireGameData
    )
    $plain = Join-Path $DistPath $script:EncyclopediaAsset
    $deflate = Join-Path $DistPath $script:EncyclopediaDeflateAsset
    foreach ($path in @($plain, $deflate)) {
        if (-not (Test-Path -LiteralPath $path -PathType Leaf)) {
            throw "缺少打包产物：$path（请先运行 genshin-data-gen pack）"
        }
    }
    $overrides = Join-Path $DistPath $script:OverridesAsset
    $overridesFromAssets = $false
    if (-not (Test-Path -LiteralPath $overrides -PathType Leaf)) {
        $fallbackOverrides = Join-Path $AssetsRoot $script:OverridesAsset
        if (-not (Test-Path -LiteralPath $fallbackOverrides -PathType Leaf)) {
            throw "缺少官方图标覆盖表：$overrides（请从仓库 assets/ 复制或确认仓库资产）"
        }
        $overrides = (Resolve-Path -LiteralPath $fallbackOverrides).Path
        $overridesFromAssets = $true
    }
    $gameData = Join-Path $DistPath $script:GameDataAsset
    $gameDeflate = Join-Path $DistPath $script:GameDataDeflateAsset
    $hasGameData = Test-Path -LiteralPath $gameData -PathType Leaf
    $hasGameDeflate = Test-Path -LiteralPath $gameDeflate -PathType Leaf
    if ($RequireGameData -or $hasGameData -or $hasGameDeflate) {
        if (-not $hasGameData) {
            throw "缺少打包产物：$gameData（请先运行 genshin-data-gen pack）"
        }
        if (-not $hasGameDeflate) {
            throw "缺少打包产物：$gameDeflate（请先运行 genshin-data-gen pack）"
        }
    }
    return [pscustomobject]@{
        Encyclopedia        = $plain
        Deflate             = $deflate
        Overrides           = $overrides
        OverridesFromAssets = $overridesFromAssets
        GameData            = $(if ($hasGameData) { $gameData } else { $null })
        GameDeflate         = $(if ($hasGameDeflate) { $gameDeflate } else { $null })
    }
}

function Invoke-PublishSelfTest {
    $root = Join-Path ([IO.Path]::GetTempPath()) ('gg-publish-selftest-' + [guid]::NewGuid().ToString('N'))
    $assets = Join-Path $root 'assets'
    $legacyDist = Join-Path $root 'dist-legacy'
    $fullDist = Join-Path $root 'dist-full'
    [void](New-Item -ItemType Directory -Path $assets, $legacyDist, $fullDist -Force)
    try {
        foreach ($name in $script:RepoAssetNames) {
            [IO.File]::WriteAllText((Join-Path $assets $name), "repo-$name")
        }
        $assembled = Copy-RepoAssetDist -AssetsRoot $assets
        try {
            $files = @(Get-ChildItem -LiteralPath $assembled -File)
            if ($files.Count -ne $script:RepoAssetNames.Count) {
                throw "自测失败：临时 dist 文件数不符（期望 $($script:RepoAssetNames.Count)，实际 $($files.Count)）"
            }
            foreach ($name in $script:RepoAssetNames) {
                $copied = Join-Path $assembled $name
                if (-not (Test-Path -LiteralPath $copied -PathType Leaf)) {
                    throw "自测失败：临时 dist 缺少 $name"
                }
                if ((Get-PublishFileSha256 $copied) -ne (Get-PublishFileSha256 (Join-Path $assets $name))) {
                    throw "自测失败：临时 dist 中 $name SHA-256 与仓库资产不一致"
                }
            }
        } finally {
            Remove-Item -LiteralPath $assembled -Recurse -Force -ErrorAction SilentlyContinue
        }

        $missing = Join-Path $root 'assets-missing'
        [void](New-Item -ItemType Directory -Path $missing -Force)
        [IO.File]::WriteAllText((Join-Path $missing $script:EncyclopediaAsset), 'plain')
        $missingMessage = ''
        try {
            $null = Copy-RepoAssetDist -AssetsRoot $missing
        } catch {
            $missingMessage = $_.Exception.Message
        }
        if ($missingMessage -notmatch '缺少仓库资产') {
            throw "自测失败：缺少仓库资产时应明确报错，实际：$missingMessage"
        }

        foreach ($name in @($script:EncyclopediaAsset, $script:EncyclopediaDeflateAsset)) {
            [IO.File]::WriteAllText((Join-Path $legacyDist $name), "legacy-$name")
        }
        $legacy = Resolve-PublishInputs -DistPath $legacyDist -AssetsRoot $assets -RequireGameData $false
        if (-not $legacy.OverridesFromAssets -or
            $legacy.Overrides -ne (Resolve-Path -LiteralPath (Join-Path $assets $script:OverridesAsset)).Path -or
            $null -ne $legacy.GameData) {
            throw '自测失败：旧版 -Dist 输入解析未保持覆盖表回退且不强制 game-data'
        }

        foreach ($name in $script:RepoAssetNames) {
            [IO.File]::WriteAllText((Join-Path $fullDist $name), "dist-$name")
        }
        $full = Resolve-PublishInputs -DistPath $fullDist -AssetsRoot $assets -RequireGameData $true
        if ($full.OverridesFromAssets -or
            $full.Overrides -ne (Join-Path $fullDist $script:OverridesAsset) -or
            $full.GameData -ne (Join-Path $fullDist $script:GameDataAsset) -or
            $full.GameDeflate -ne (Join-Path $fullDist $script:GameDataDeflateAsset)) {
            throw '自测失败：完整 dist 未解析全部发布输入'
        }
        Write-Host 'publish-encyclopedia-v3.ps1 仓库资产组装与输入解析自测通过'
    } finally {
        Remove-Item -LiteralPath $root -Recurse -Force -ErrorAction SilentlyContinue
    }
}

if ($SelfTest) {
    Invoke-PublishSelfTest
    exit 0
}

$repo = $script:RepoSlug
$tag = $script:Tag
$assetName = $script:EncyclopediaAsset
$deflateName = $script:EncyclopediaDeflateAsset
$gameDataName = $script:GameDataAsset
$gameDeflateName = $script:GameDataDeflateAsset
$overridesName = $script:OverridesAsset
$assetsRoot = Join-Path $PSScriptRoot '..' 'assets'
$tempDist = $null
try {
    if ($FromRepoAssets) {
        $resolvedAssets = (Resolve-Path -LiteralPath $assetsRoot).Path
        $tempDist = Copy-RepoAssetDist -AssetsRoot $resolvedAssets
        $resolvedDist = $tempDist
        Write-Host "已从仓库 assets/ 组装临时 dist：$resolvedDist"
    } else {
        $resolvedDist = (Resolve-Path -LiteralPath $Dist).Path
    }
    $inputs = Resolve-PublishInputs -DistPath $resolvedDist -AssetsRoot $assetsRoot -RequireGameData $FromRepoAssets
    $plain = $inputs.Encyclopedia
    $deflate = $inputs.Deflate
    $overrides = $inputs.Overrides
    if ($inputs.OverridesFromAssets) {
        Write-Host "Dist 未包含覆盖表，使用仓库资产：$overrides"
    }

    Push-Location (Join-Path $PSScriptRoot '..')
    try {
        & cargo run --locked -p genshin-data-gen -- verify --dist $resolvedDist --release-minimums
        if ($LASTEXITCODE -ne 0) {
            throw "genshin-data-gen verify 失败（退出码 $LASTEXITCODE）"
        }
    } finally {
        Pop-Location
    }

    $sha = Get-PublishFileSha256 $plain
    $deflateSha = Get-PublishFileSha256 $deflate
    $overridesSha = Get-PublishFileSha256 $overrides
    Write-Host "资料包：$plain"
    Write-Host "字节：$((Get-Item -LiteralPath $plain).Length)"
    Write-Host "文件 SHA256：$sha"
    Write-Host "deflate：$deflate（$((Get-Item -LiteralPath $deflate).Length) 字节，SHA256 $deflateSha）"
    Write-Host "官方图标覆盖表：$overrides（$((Get-Item -LiteralPath $overrides).Length) 字节，SHA256 $overridesSha）"
    if ($null -ne $inputs.GameData) {
        $gameSha = Get-PublishFileSha256 $inputs.GameData
        $gameDeflateSha = Get-PublishFileSha256 $inputs.GameDeflate
        Write-Host "配套游戏数据表（由 publish-game-data.ps1 发布到 game-data）：$($inputs.GameData)（SHA256 $gameSha），deflate $($inputs.GameDeflate)（SHA256 $gameDeflateSha）"
    }

    if (-not $Apply) {
        Write-Host "预览完成。确认后加 -Apply 上传到 $repo 的 $tag 发布；旧资产 encyclopedia.json 不会被覆盖或删除。"
        return
    }

    $existing = @()
    gh release view $tag --repo $repo *> $null
    if ($LASTEXITCODE -ne 0) {
        gh release create $tag --repo $repo --title 'Genshin game data' --notes 'Self-hosted game data pack.'
        if ($LASTEXITCODE -ne 0) { throw '无法创建 genshin-db 发布' }
    } else {
        $existing = @(& gh release view $tag --repo $repo --json assets --jq '.assets[].name')
        if ($LASTEXITCODE -ne 0) { throw '读取 genshin-db 现有资产失败' }
    }

    gh release upload $tag $plain $deflate $overrides --repo $repo --clobber
    if ($LASTEXITCODE -ne 0) { throw '上传 encyclopedia-v3 / official-icon-overrides 资产失败' }

    $after = @(& gh release view $tag --repo $repo --json assets --jq '.assets[].name')
    if ($LASTEXITCODE -ne 0) { throw '读取 genshin-db 发布资产失败' }
    foreach ($name in $existing) {
        if ($after -notcontains $name) {
            throw "发布后旧资产 $name 消失；旧客户端热更新通道必须保持并存"
        }
    }
    Write-Host "旧资产并存检查通过：$($existing.Count) 个既有资产未删除。"

    $readback = Join-Path ([IO.Path]::GetTempPath()) ('gg-encyclopedia-v3-' + [guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Path $readback -Force | Out-Null
    try {
        gh release download $tag --repo $repo --pattern $assetName --pattern $deflateName --pattern $overridesName --dir $readback --clobber
        if ($LASTEXITCODE -ne 0) { throw '回读 encyclopedia-v3 资产失败' }
        $expectedHashes = @{
            $assetName = $sha
            $deflateName = $deflateSha
            $overridesName = $overridesSha
        }
        foreach ($name in @($assetName, $deflateName, $overridesName)) {
            $expected = $expectedHashes[$name]
            $downloaded = (Get-FileHash -LiteralPath (Join-Path $readback $name) -Algorithm SHA256).Hash.ToLowerInvariant()
            if ($downloaded -ne $expected) {
                throw "回读 $name 的 SHA-256 不一致（期望 $expected，实际 $downloaded）"
            }
            Write-Host "回读校验通过：$name（SHA256 $downloaded）"
        }
    } finally {
        Remove-Item -LiteralPath $readback -Recurse -Force -ErrorAction SilentlyContinue
    }
    Write-Host '已上传并回读校验 encyclopedia-v3.json、encyclopedia-v3.json.deflate 与 official-icon-overrides.json；旧 encyclopedia.json 保持不变。'
} finally {
    if ($null -ne $tempDist -and (Test-Path -LiteralPath $tempDist)) {
        Remove-Item -LiteralPath $tempDist -Recurse -Force -ErrorAction SilentlyContinue
    }
}
