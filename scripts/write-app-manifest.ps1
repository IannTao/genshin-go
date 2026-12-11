#requires -Version 7.2
# Write the unsigned app update manifest (`latest.json`) for one release asset.
#
# The asset URL is the bare file name: clients resolve it next to the manifest
# they fetched, so the same manifest works for the fixed `app` and `app-beta`
# release tags. The format is documented in docs/app-update.md.

param(
    [Parameter(Mandatory = $true)]
    [string]$ZipPath,

    [Parameter(Mandatory = $true)]
    [string]$Version,

    [Parameter(Mandatory = $true)]
    [ValidateSet('stable', 'beta')]
    [string]$Channel,

    [Parameter(Mandatory = $true)]
    [string]$Notes,

    [Parameter(Mandatory = $true)]
    [string]$OutputPath,

    [string]$AppId,

    [string]$PublishedAt
)

$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)

. (Join-Path $PSScriptRoot 'semver.ps1')
Assert-SemVer -Version $Version

$zip = [IO.Path]::GetFullPath($ZipPath)
if (-not (Test-Path -LiteralPath $zip -PathType Leaf)) {
    throw "未找到应用更新包：$zip"
}

$notesText = $Notes.Trim()
if ([string]::IsNullOrWhiteSpace($notesText)) {
    throw '发布说明不能为空'
}

if ([string]::IsNullOrWhiteSpace($AppId)) {
    $nshJson = Get-Content -LiteralPath (Join-Path (Split-Path -Parent $PSScriptRoot) 'nsh.json') -Raw -Encoding UTF8 | ConvertFrom-Json
    $AppId = [string]$nshJson.id
}
if ([string]::IsNullOrWhiteSpace($AppId)) {
    throw '无法确定应用 id（nsh.json 缺少 id）'
}

$culture = [Globalization.CultureInfo]::InvariantCulture
if ([string]::IsNullOrWhiteSpace($PublishedAt)) {
    $PublishedAt = [DateTime]::UtcNow.ToString('yyyy-MM-ddTHH:mm:ssZ', $culture)
} else {
    $parsed = [DateTimeOffset]::Parse($PublishedAt, $culture)
    $PublishedAt = $parsed.UtcDateTime.ToString('yyyy-MM-ddTHH:mm:ssZ', $culture)
}

$zipItem = Get-Item -LiteralPath $zip
$sha256 = (Get-FileHash -LiteralPath $zip -Algorithm SHA256).Hash.ToLowerInvariant()

$manifest = [ordered]@{
    schema       = 1
    id           = $AppId
    version      = $Version
    channel      = $Channel
    published_at = $PublishedAt
    notes        = $notesText
    assets       = [ordered]@{
        'windows-x86_64' = [ordered]@{
            url    = $zipItem.Name
            sha256 = $sha256
            size   = [long]$zipItem.Length
        }
    }
}

$json = $manifest | ConvertTo-Json -Depth 6
$output = [IO.Path]::GetFullPath($OutputPath)
[IO.File]::WriteAllText($output, $json + "`n", [Text.UTF8Encoding]::new($false))

Write-Host "已写入更新清单：$output"
Write-Host "  version=$Version channel=$Channel size=$($zipItem.Length) sha256=$sha256"
