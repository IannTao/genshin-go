#requires -Version 7.2
<#
.SYNOPSIS
    Publishes the versioned `encyclopedia-v3.json` pack and its raw-deflate baseline.

.DESCRIPTION
    Verifies the sealed document (format, version, trailing SHA-256 and provenance),
    then previews or uploads both assets to the `genshin-db` release. The legacy
    `encyclopedia.json` asset is never deleted, so older builds keep working.
    After an upload the script downloads both assets again and compares their
    SHA-256 with the local files.

.PARAMETER Path
    The plain `encyclopedia-v3.json` document.

.PARAMETER DeflatePath
    The raw-deflate baseline. Defaults to `<Path>.deflate`.

.PARAMETER Apply
    Actually upload to GitHub. Without it the script only prints the preview.
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory)]
    [string]$Path,
    [string]$DeflatePath,
    [switch]$Apply
)

$ErrorActionPreference = 'Stop'

$repo = 'IannTao/genshin-go'
$tag = 'genshin-db'
$assetName = 'encyclopedia-v3.json'

$resolved = (Resolve-Path -LiteralPath $Path).Path
if ([IO.Path]::GetFileName($resolved) -ne $assetName) {
    throw "游戏资料包必须命名为 $assetName：$resolved"
}
if ([string]::IsNullOrWhiteSpace($DeflatePath)) {
    $DeflatePath = "$resolved.deflate"
}
$resolvedDeflate = (Resolve-Path -LiteralPath $DeflatePath).Path
if ([IO.Path]::GetFileName($resolvedDeflate) -ne "$assetName.deflate") {
    throw "deflate 基线必须命名为 $assetName.deflate：$resolvedDeflate"
}

$bytes = [IO.File]::ReadAllBytes($resolved)
$text = [Text.Encoding]::UTF8.GetString($bytes)
if (-not $text.Contains('"format":"genshin-go-encyclopedia"')) {
    throw "游戏资料包 format 不是 genshin-go-encyclopedia"
}
if (-not $text.Contains('"version":3')) {
    throw "游戏资料包不是 version 3"
}
$marker = ',"checksum":"'
$index = $text.LastIndexOf($marker)
if ($index -lt 0 -or -not $text.EndsWith('"}')) {
    throw "游戏资料包缺少末尾校验和"
}
$checksum = $text.Substring($index + $marker.Length, 64)
$payload = [Text.Encoding]::UTF8.GetBytes($text.Substring(0, $index) + '}')
$actual = -join ([Security.Cryptography.SHA256]::HashData($payload) | ForEach-Object { $_.ToString('x2') })
if ($checksum -ne $actual) {
    throw "游戏资料包校验和不匹配：声明 $checksum，实际 $actual"
}

$sha = (Get-FileHash -LiteralPath $resolved -Algorithm SHA256).Hash.ToLowerInvariant()
$deflateSha = (Get-FileHash -LiteralPath $resolvedDeflate -Algorithm SHA256).Hash.ToLowerInvariant()
Write-Host "资料包：$resolved"
Write-Host "字节：$($bytes.Length)"
Write-Host "内容校验和：$checksum"
Write-Host "文件 SHA256：$sha"
Write-Host "deflate：$resolvedDeflate（$((Get-Item -LiteralPath $resolvedDeflate).Length) 字节，SHA256 $deflateSha）"

if (-not $Apply) {
    Write-Host "预览完成。确认后加 -Apply 上传到 $repo 的 $tag 发布，并保留 encyclopedia.json。"
    return
}

$releaseExists = $true
gh release view $tag --repo $repo *> $null
if ($LASTEXITCODE -ne 0) {
    $releaseExists = $false
}
if (-not $releaseExists) {
    gh release create $tag --repo $repo --title 'Genshin game data' --notes 'Self-hosted game data pack.'
    if ($LASTEXITCODE -ne 0) { throw '无法创建 genshin-db 发布' }
}
gh release upload $tag $resolved $resolvedDeflate --repo $repo --clobber
if ($LASTEXITCODE -ne 0) { throw '上传 encyclopedia-v3 资产失败' }

$readback = Join-Path ([IO.Path]::GetTempPath()) ('gg-encyclopedia-v3-' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $readback -Force | Out-Null
try {
    gh release download $tag --repo $repo --pattern $assetName --pattern "$assetName.deflate" --dir $readback --clobber
    if ($LASTEXITCODE -ne 0) { throw '回读 encyclopedia-v3 资产失败' }
    foreach ($name in @($assetName, "$assetName.deflate")) {
        $expected = if ($name -eq $assetName) { $sha } else { $deflateSha }
        $downloaded = (Get-FileHash -LiteralPath (Join-Path $readback $name) -Algorithm SHA256).Hash.ToLowerInvariant()
        if ($downloaded -ne $expected) {
            throw "回读 $name 的 SHA-256 不一致：期望 $expected，实际 $downloaded"
        }
        Write-Host "回读校验通过：$name（SHA256 $downloaded）"
    }
} finally {
    Remove-Item -LiteralPath $readback -Recurse -Force -ErrorAction SilentlyContinue
}
Write-Host '已上传并回读校验 encyclopedia-v3.json 与 encyclopedia-v3.json.deflate；旧 encyclopedia.json 保持不变。'
