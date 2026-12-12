#requires -Version 7.2
<#
.SYNOPSIS
    Publishes the versioned `encyclopedia-v3.json` pack and its raw-deflate baseline.

.DESCRIPTION
    Runs the offline `genshin-data-gen verify --dist ... --release-minimums` gate
    over the packed artifacts, then previews or uploads the two versioned assets
    to the `genshin-db` release. Existing release assets are never deleted or
    overwritten: the legacy `encyclopedia.json` stays published for older builds.
    After an upload the script downloads both assets again and compares their
    SHA-256 with the local files.

.PARAMETER Dist
    Directory written by `genshin-data-gen pack`. Defaults to `dist`.

.PARAMETER Apply
    Actually upload to GitHub. Without it the script only prints the preview.
#>
[CmdletBinding()]
param(
    [string]$Dist = (Join-Path $PSScriptRoot '..' 'dist'),
    [switch]$Apply
)

$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)

$repo = 'IannTao/genshin-go'
$tag = 'genshin-db'
$assetName = 'encyclopedia-v3.json'
$deflateName = "$assetName.deflate"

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
Write-Host "资料包：$plain"
Write-Host "字节：$((Get-Item -LiteralPath $plain).Length)"
Write-Host "文件 SHA256：$sha"
Write-Host "deflate：$deflate（$((Get-Item -LiteralPath $deflate).Length) 字节，SHA256 $deflateSha）"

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

gh release upload $tag $plain $deflate --repo $repo --clobber
if ($LASTEXITCODE -ne 0) { throw '上传 encyclopedia-v3 资产失败' }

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
    gh release download $tag --repo $repo --pattern $assetName --pattern $deflateName --dir $readback --clobber
    if ($LASTEXITCODE -ne 0) { throw '回读 encyclopedia-v3 资产失败' }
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
Write-Host '已上传并回读校验 encyclopedia-v3.json 与 encyclopedia-v3.json.deflate；旧 encyclopedia.json 保持不变。'
