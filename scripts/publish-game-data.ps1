#requires -Version 7.2
<#
.SYNOPSIS
    Publishes the versioned `game-data-v2.json` table to the `game-data` release.

.DESCRIPTION
    Runs the offline `genshin-data-gen verify --dist ... --release-minimums` gate
    over the packed artifacts, then previews or uploads the two versioned assets
    used by the current launcher runtime. Existing release assets are never
    deleted or overwritten: the legacy `game-data.json` stays published for
    older clients. After an upload the script downloads both assets again and
    compares their SHA-256 with the local files. Preview the target and
    checksums without changing GitHub unless `-Apply` is supplied.

.PARAMETER Dist
    Directory written by `genshin-data-gen pack`. Defaults to `dist`.

.PARAMETER Apply
    Actually create/update the versioned release assets on GitHub.
#>
[CmdletBinding()]
param(
    [string]$Dist = (Join-Path $PSScriptRoot '..' 'dist'),
    [switch]$Apply
)

$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)

$repo = 'IannTao/genshin-go'
$tag = 'game-data'
$assetName = 'game-data-v2.json'
$deflateName = "$assetName.deflate"
$releaseNotes = '内置抓包使用的自托管游戏数据表；当前运行时读取 game-data-v2.json，旧客户端继续使用 game-data.json。'

$resolvedDist = (Resolve-Path -LiteralPath $Dist).Path
$plain = Join-Path $resolvedDist $assetName
$deflate = Join-Path $resolvedDist $deflateName
foreach ($path in @($plain, $deflate)) {
    if (-not (Test-Path -LiteralPath $path -PathType Leaf)) {
        throw "缺少打包产物：$path（请先运行 genshin-data-gen pack）"
    }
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

$sha = (Get-FileHash -LiteralPath $plain -Algorithm SHA256).Hash.ToLowerInvariant()
$deflateSha = (Get-FileHash -LiteralPath $deflate -Algorithm SHA256).Hash.ToLowerInvariant()
Write-Host "数据表：$plain"
Write-Host "字节：$((Get-Item -LiteralPath $plain).Length)"
Write-Host "文件 SHA256：$sha"
Write-Host "deflate：$deflate（$((Get-Item -LiteralPath $deflate).Length) 字节，SHA256 $deflateSha）"

if (-not $Apply) {
    Write-Host "预览完成。确认后加 -Apply 上传到 $repo 的 $tag 发布；旧资产 game-data.json 不会被覆盖或删除。"
    return
}

$existing = @()
gh release view $tag --repo $repo *> $null
if ($LASTEXITCODE -ne 0) {
    Write-Host "创建 $tag 发布"
    & gh release create $tag --repo $repo --latest=false --title '游戏数据表' --notes $releaseNotes
    if ($LASTEXITCODE -ne 0) { throw "创建 $tag 发布失败（退出码 $LASTEXITCODE）" }
} else {
    $existing = @(& gh release view $tag --repo $repo --json assets --jq '.assets[].name')
    if ($LASTEXITCODE -ne 0) { throw "读取 $tag 现有资产失败" }
}

& gh release upload $tag $plain $deflate --repo $repo --clobber
if ($LASTEXITCODE -ne 0) { throw "上传游戏数据表失败（退出码 $LASTEXITCODE）" }
& gh release edit $tag --repo $repo --notes $releaseNotes
if ($LASTEXITCODE -ne 0) { throw "更新 $tag 发布说明失败（退出码 $LASTEXITCODE）" }

$after = @(& gh release view $tag --repo $repo --json assets --jq '.assets[].name')
if ($LASTEXITCODE -ne 0) { throw "读取 $tag 发布资产失败" }
foreach ($name in $existing) {
    if ($after -notcontains $name) {
        throw "发布后旧资产 $name 消失；旧客户端热更新通道必须保持并存"
    }
}
Write-Host "旧资产并存检查通过：$($existing.Count) 个既有资产未删除。"
foreach ($name in @($assetName, $deflateName)) {
    if ($after -notcontains $name) { throw "发布后缺少资产 $name" }
    Write-Host "已确认发布资产：$name"
}

$readback = Join-Path ([IO.Path]::GetTempPath()) ('gg-game-data-v2-' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $readback -Force | Out-Null
try {
    gh release download $tag --repo $repo --pattern $assetName --pattern $deflateName --dir $readback --clobber
    if ($LASTEXITCODE -ne 0) { throw '回读游戏数据表资产失败' }
    foreach ($name in @($assetName, $deflateName)) {
        $expected = if ($name -eq $assetName) { $sha } else { $deflateSha }
        $downloaded = (Get-FileHash -LiteralPath (Join-Path $readback $name) -Algorithm SHA256).Hash.ToLowerInvariant()
        if ($downloaded -ne $expected) {
            throw "回读 $name 的 SHA-256 不一致（期望 $expected，实际 $downloaded）"
        }
        Write-Host "回读校验通过：$name（SHA256 $downloaded）"
    }
} finally {
    Remove-Item -LiteralPath $readback -Recurse -Force -ErrorAction SilentlyContinue
}
Write-Host '已上传并回读校验 game-data-v2.json 与 game-data-v2.json.deflate；旧 game-data.json 保持不变。'
