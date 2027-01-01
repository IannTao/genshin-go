#requires -Version 7.2
<#
.SYNOPSIS
    Verifies docs/design/README.md final/archive tables match the actual HTML
    archive files (with only the explicit active sample allowed outside tables).
#>
param(
    [switch]$SelfTest,
    [string]$Root
)
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)

function Read-Utf8Text([string]$path) {
    if (-not (Test-Path -LiteralPath $path -PathType Leaf)) { return $null }
    $text = [IO.File]::ReadAllText($path, [Text.Encoding]::UTF8)
    return $text.Replace("`r`n", "`n").Replace("`r", "`n")
}

function Get-MarkdownSection([string]$text, [string]$heading) {
    $match = [regex]::Match($text, '(?ms)^' + [regex]::Escape($heading) + '\s*$(.*?)(?=^##\s|\z)')
    if ($match.Success) { return $match.Groups[1].Value }
    return ''
}

function Get-DesignIndexViolations([string]$root) {
    $violations = [Collections.Generic.List[string]]::new()
    $designDir = Join-Path $root 'docs/design'
    $readmePath = Join-Path $designDir 'README.md'
    $readme = Read-Utf8Text $readmePath
    if ($null -eq $readme) {
        $violations.Add('docs/design/README.md: 缺少设计稿归档索引')
        return $violations
    }

    $finalSection = Get-MarkdownSection $readme '## 最新定稿一览'
    $archiveSection = Get-MarkdownSection $readme '## 历史归档'
    if ([string]::IsNullOrWhiteSpace($finalSection)) {
        $violations.Add('docs/design/README.md: 缺少「最新定稿一览」索引表')
    }
    if ([string]::IsNullOrWhiteSpace($archiveSection)) {
        $violations.Add('docs/design/README.md: 缺少「历史归档」索引表')
    }

    $finalLinks = [Collections.Generic.List[string]]::new()
    foreach ($match in [regex]::Matches($finalSection, '\]\((\./[^)#\s]+\.html)\)')) {
        $name = $match.Groups[1].Value.Substring(2)
        if ($name -match '/') { continue }
        $finalLinks.Add($name)
    }
    $archiveLinks = [Collections.Generic.List[string]]::new()
    foreach ($match in [regex]::Matches($archiveSection, '\]\((\./archive/[^)#\s]+\.html)\)')) {
        $name = $match.Groups[1].Value.Substring('./archive/'.Length)
        $archiveLinks.Add($name)
    }
    foreach ($pair in @(
            @{ Name = '最新定稿一览'; Links = $finalLinks },
            @{ Name = '历史归档'; Links = $archiveLinks }
        )) {
        $seen = [Collections.Generic.HashSet[string]]::new([StringComparer]::OrdinalIgnoreCase)
        foreach ($entry in $pair.Links) {
            if (-not $seen.Add($entry)) {
                $violations.Add("docs/design/README.md:「$($pair.Name)」重复登记 $entry")
            }
        }
    }

    $topHtml = @()
    if (Test-Path -LiteralPath $designDir -PathType Container) {
        $topHtml = @(Get-ChildItem -LiteralPath $designDir -File -Filter '*.html' | ForEach-Object { $_.Name } | Sort-Object)
    }
    $archiveDir = Join-Path $designDir 'archive'
    $archiveHtml = @()
    if (Test-Path -LiteralPath $archiveDir -PathType Container) {
        $archiveHtml = @(Get-ChildItem -LiteralPath $archiveDir -File -Filter '*.html' | ForEach-Object { $_.Name } | Sort-Object)
    }

    $allowedUnindexedTopHtml = @('sample-home.html')
    $finalSet = [Collections.Generic.HashSet[string]]::new([StringComparer]::OrdinalIgnoreCase)
    foreach ($name in $finalLinks) { [void]$finalSet.Add($name) }
    $archiveSet = [Collections.Generic.HashSet[string]]::new([StringComparer]::OrdinalIgnoreCase)
    foreach ($name in $archiveLinks) { [void]$archiveSet.Add($name) }
    $topSet = [Collections.Generic.HashSet[string]]::new([StringComparer]::OrdinalIgnoreCase)
    foreach ($name in $topHtml) { [void]$topSet.Add($name) }
    $archiveActualSet = [Collections.Generic.HashSet[string]]::new([StringComparer]::OrdinalIgnoreCase)
    foreach ($name in $archiveHtml) { [void]$archiveActualSet.Add($name) }

    foreach ($name in $finalLinks) {
        if (-not (Test-Path -LiteralPath (Join-Path $designDir $name) -PathType Leaf)) {
            $violations.Add("docs/design/README.md: 定稿表登记的 $name 不存在于 docs/design/")
        }
    }
    foreach ($name in $archiveLinks) {
        if (-not (Test-Path -LiteralPath (Join-Path $archiveDir $name) -PathType Leaf)) {
            $violations.Add("docs/design/README.md: 历史归档表登记的 archive/$name 不存在于 docs/design/archive/")
        }
    }
    foreach ($name in $topHtml) {
        if ($finalSet.Contains($name)) { continue }
        if ($allowedUnindexedTopHtml -contains $name) {
            if (-not $readme.Contains("](./$name)")) {
                $violations.Add("docs/design/README.md: 非定稿样板 $name 未在 README 中明确说明与链接")
            }
            continue
        }
        $violations.Add("docs/design/${name}: 顶层 HTML 未登记到「最新定稿一览」，也不是已声明的非归档样板 sample-home.html")
    }
    foreach ($name in $archiveHtml) {
        if (-not $archiveSet.Contains($name)) {
            $violations.Add("docs/design/archive/${name}: 归档 HTML 未登记到「历史归档」表")
        }
    }
    foreach ($name in $archiveLinks) {
        if (-not $archiveActualSet.Contains($name)) {
            # Missing file already reported above; keep table/actual symmetric.
        }
    }

    $allHtml = @()
    if (Test-Path -LiteralPath $designDir -PathType Container) {
        $allHtml = @(Get-ChildItem -LiteralPath $designDir -Recurse -File -Filter '*.html')
    }
    foreach ($file in $allHtml) {
        $rel = [IO.Path]::GetRelativePath($root, $file.FullName).Replace('\', '/')
        if ($rel -match '^docs/design/[^/]+\.html$') { continue }
        if ($rel -match '^docs/design/archive/[^/]+\.html$') { continue }
        $violations.Add("${rel}: HTML 文件位置不在 docs/design 顶层或 archive/")
    }

    $finalCountMatch = [regex]::Match($readme, '顶层目录[^\n]*?(\d+)\s*份')
    if (-not $finalCountMatch.Success) {
        $violations.Add('docs/design/README.md: 缺少「顶层目录…N 份」定稿数量声明')
    } elseif ([int]$finalCountMatch.Groups[1].Value -ne $finalLinks.Count) {
        $violations.Add("docs/design/README.md: 声明的定稿数量 $($finalCountMatch.Groups[1].Value) 与定稿表实际行数 $($finalLinks.Count) 不一致")
    }
    $archiveCountMatch = [regex]::Match($readme, '收纳\s*(\d+)\s*份')
    if (-not $archiveCountMatch.Success) {
        $violations.Add('docs/design/README.md: 缺少「收纳 N 份」历史归档数量声明')
    } elseif ([int]$archiveCountMatch.Groups[1].Value -ne $archiveLinks.Count) {
        $violations.Add("docs/design/README.md: 声明的归档数量 $($archiveCountMatch.Groups[1].Value) 与历史归档表实际行数 $($archiveLinks.Count) 不一致")
    }

    return $violations
}

if ($SelfTest) {
    $temp = Join-Path ([IO.Path]::GetTempPath()) ('genshin-go-design-index-' + [guid]::NewGuid().ToString('N'))
    $utf8 = [Text.UTF8Encoding]::new($false)
    try {
        $designDir = Join-Path $temp 'docs/design'
        New-Item -ItemType Directory -Force -Path (Join-Path $designDir 'archive') | Out-Null
        foreach ($name in @('home-v1.html', 'settings-v1.html', 'sample-home.html')) {
            [IO.File]::WriteAllText((Join-Path $designDir $name), '<!doctype html>', $utf8)
        }
        [IO.File]::WriteAllText((Join-Path $designDir 'archive/home-v0.html'), '<!doctype html>', $utf8)
        $readme = @'
# 高保真 HTML 设计稿

活跃样板为 [sample-home.html](./sample-home.html)。

## 最新定稿一览

顶层目录收录各模块当前采用的 2 份最新定稿预览稿：

| 模块 | 预览稿 | 采用方案 |
|---|---|---|
| 首页 Home | [home-v1.html](./home-v1.html) | v1 |
| 系统设置 Settings | [settings-v1.html](./settings-v1.html) | v1 |

## 历史归档

[archive/](./archive/) 收纳 1 份历史演进版本：

| 文件 | 说明 |
|---|---|
| [home-v0.html](./archive/home-v0.html) | 首页 v0 |
'@
        $readmePath = Join-Path $designDir 'README.md'
        [IO.File]::WriteAllText($readmePath, $readme, $utf8)
        $clean = @(Get-DesignIndexViolations $temp)
        if ($clean.Count -ne 0) {
            throw "设计稿索引自测失败：正确样例被误报（$($clean -join '; ')）"
        }

        [IO.File]::WriteAllText((Join-Path $designDir 'unindexed.html'), '<!doctype html>', $utf8)
        $hits = @(Get-DesignIndexViolations $temp) -join "`n"
        if (-not $hits.Contains('unindexed.html')) { throw "设计稿索引自测失败：未登记顶层 HTML 未命中（实际：$hits）" }
        Remove-Item -LiteralPath (Join-Path $designDir 'unindexed.html') -Force

        Remove-Item -LiteralPath (Join-Path $designDir 'archive/home-v0.html') -Force
        $hits = @(Get-DesignIndexViolations $temp) -join "`n"
        if (-not $hits.Contains('archive/home-v0.html')) { throw "设计稿索引自测失败：缺失归档文件未命中（实际：$hits）" }
        [IO.File]::WriteAllText((Join-Path $designDir 'archive/home-v0.html'), '<!doctype html>', $utf8)

        [IO.File]::WriteAllText((Join-Path $designDir 'archive/extra.html'), '<!doctype html>', $utf8)
        $hits = @(Get-DesignIndexViolations $temp) -join "`n"
        if (-not $hits.Contains('archive/extra.html')) { throw "设计稿索引自测失败：多余归档 HTML 未命中（实际：$hits）" }
        Remove-Item -LiteralPath (Join-Path $designDir 'archive/extra.html') -Force

        [IO.File]::WriteAllText($readmePath, $readme.Replace('采用的 2 份', '采用的 3 份'), $utf8)
        $hits = @(Get-DesignIndexViolations $temp) -join "`n"
        if (-not $hits.Contains('声明的定稿数量 3')) { throw "设计稿索引自测失败：数量不一致未命中（实际：$hits）" }
        [IO.File]::WriteAllText($readmePath, $readme, $utf8)

        [IO.File]::WriteAllText($readmePath, $readme.Replace('| 系统设置 Settings | [settings-v1.html](./settings-v1.html) | v1 |', "| 系统设置 Settings | [settings-v1.html](./settings-v1.html) | v1 |`n| Ghost | [ghost.html](./ghost.html) | x |"), $utf8)
        $hits = @(Get-DesignIndexViolations $temp) -join "`n"
        if (-not $hits.Contains('ghost.html')) { throw "设计稿索引自测失败：登记不存在文件未命中（实际：$hits）" }

        Write-Host '设计稿索引与归档一致性自测通过（正例 + 未登记顶层/缺失归档/多余归档/数量声明/不存在链接反例）'
        exit 0
    } finally {
        if (Test-Path -LiteralPath $temp) { Remove-Item -LiteralPath $temp -Recurse -Force }
    }
}

if ([string]::IsNullOrWhiteSpace($Root)) {
    $Root = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..'))
}
$violations = Get-DesignIndexViolations $Root
if ($violations.Count -gt 0) {
    $violations | ForEach-Object { Write-Host $_ }
    throw "检测到 $($violations.Count) 处 docs/design 索引与归档不一致；修复：同步 docs/design/README.md 的定稿/历史归档表与实际 HTML（见 scripts/check-design-index.ps1）"
}
Write-Host '设计稿索引与归档一致性检查通过（顶层定稿/历史归档/数量声明/活跃样板与 docs/design/*.html 一致）'
