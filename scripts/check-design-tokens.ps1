#requires -Version 7.2
<#
.SYNOPSIS
    Keeps DESIGN.md's retained machine-checkable values/names in sync with the
    single-source TS design tokens (ui/design/{tokens,typography,spacing,motion}.ts).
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

function Get-LineNumberAt([string]$text, [int]$index) {
    if ($index -le 0) { return 1 }
    return (($text.Substring(0, $index) -split "`n").Count)
}

function ConvertTo-UpperSnake([string]$name) {
    return ([regex]::Replace($name, '(?<!^)(?=[A-Z])', '_')).ToUpperInvariant()
}

function Get-TsConstants([string]$text) {
    $map = @{}
    if ([string]::IsNullOrEmpty($text)) { return $map }
    foreach ($match in [regex]::Matches($text, '(?m)^\s*export\s+const\s+([A-Z][A-Z0-9_]*)\s*(?::[^=\n]+)?=\s*([^\n;]+);')) {
        $name = $match.Groups[1].Value
        $raw = $match.Groups[2].Value.Trim()
        $number = $null
        if ($raw -match '^([0-9]+(?:\.[0-9]+)?)$') { $number = [double]$Matches[1] }
        $map[$name] = [pscustomobject]@{ Name = $name; Raw = $raw; Number = $number }
    }
    return $map
}

function Get-TokenSource([string]$text) {
    $names = [Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
    $hexes = [Collections.Generic.HashSet[string]]::new([StringComparer]::OrdinalIgnoreCase)
    $light = @{}
    $dark = @{}
    if ([string]::IsNullOrEmpty($text)) {
        return [pscustomobject]@{ Names = $names; Hexes = $hexes; Light = $light; Dark = $dark }
    }
    $iface = [regex]::Match($text, '(?s)export\s+interface\s+Palette\s*\{(.*?)\n\}')
    if ($iface.Success) {
        foreach ($match in [regex]::Matches($iface.Groups[1].Value, '(?m)^\s*([A-Za-z0-9_]+)\s*:')) {
            [void]$names.Add((ConvertTo-UpperSnake $match.Groups[1].Value))
        }
    }
    foreach ($entry in @(
            @{ Name = 'LIGHT'; Map = $light },
            @{ Name = 'DARK'; Map = $dark }
        )) {
        $match = [regex]::Match($text, '(?s)export\s+const\s+' + $entry.Name + '\s*:\s*Palette\s*=\s*\{(.*?)\n\};')
        if (-not $match.Success) { continue }
        $body = $match.Groups[1].Value
        foreach ($prop in [regex]::Matches($body, '([A-Za-z0-9_]+)\s*:\s*"(#[0-9a-fA-F]{3,8})"')) {
            $entry.Map[$prop.Groups[1].Value] = $prop.Groups[2].Value.ToLowerInvariant()
        }
        foreach ($hex in [regex]::Matches($body, '#[0-9a-fA-F]{3,8}')) {
            [void]$hexes.Add($hex.Value.ToLowerInvariant())
        }
    }
    [void]$names.Add('LIGHT')
    [void]$names.Add('DARK')
    return [pscustomobject]@{ Names = $names; Hexes = $hexes; Light = $light; Dark = $dark }
}

function Add-DesignViolation {
    param(
        [System.Collections.Generic.List[string]]$List,
        [int]$Line,
        [string]$Message
    )
    $loc = if ($Line -gt 0) { "DESIGN.md:${Line}" } else { 'DESIGN.md' }
    $List.Add("${loc}: $Message")
}

function Get-DesignTokenViolations([string]$root) {
    $violations = [Collections.Generic.List[string]]::new()
    $design = Read-Utf8Text (Join-Path $root 'DESIGN.md')
    if ($null -eq $design) {
        Add-DesignViolation $violations 0 '缺少 DESIGN.md' '恢复 DESIGN.md 并保持令牌/数值指向 ui/design 单源'
        return $violations
    }
    $tokensText = Read-Utf8Text (Join-Path $root 'ui/design/tokens.ts')
    $typographyText = Read-Utf8Text (Join-Path $root 'ui/design/typography.ts')
    $spacingText = Read-Utf8Text (Join-Path $root 'ui/design/spacing.ts')
    $motionText = Read-Utf8Text (Join-Path $root 'ui/design/motion.ts')
    foreach ($pair in @(
            @{ Path = 'ui/design/tokens.ts'; Text = $tokensText },
            @{ Path = 'ui/design/typography.ts'; Text = $typographyText },
            @{ Path = 'ui/design/spacing.ts'; Text = $spacingText },
            @{ Path = 'ui/design/motion.ts'; Text = $motionText }
        )) {
        if ($null -eq $pair.Text) {
            Add-DesignViolation $violations 0 "缺少设计令牌源 $($pair.Path)" '恢复 ui/design 令牌源文件'
        }
    }
    if ($violations.Count -gt 0) { return $violations }

    $token = Get-TokenSource $tokensText
    $typography = Get-TsConstants $typographyText
    $spacing = Get-TsConstants $spacingText
    $motion = Get-TsConstants $motionText

    $allowedNames = [Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
    foreach ($name in $token.Names) { [void]$allowedNames.Add($name) }
    foreach ($map in @($typography, $spacing, $motion)) {
        foreach ($name in $map.Keys) { [void]$allowedNames.Add($name) }
    }
    foreach ($sourceText in @($tokensText, $typographyText, $spacingText, $motionText)) {
        foreach ($exportMatch in [regex]::Matches($sourceText, '(?m)^\s*export\s+const\s+([A-Z][A-Z0-9_]*)\b')) {
            [void]$allowedNames.Add($exportMatch.Groups[1].Value)
        }
    }
    $docOnlyNames = @(
        'THEME', 'DENSITY', 'GRID', 'ELEVATION', 'RADIUS', 'DPAPI', 'GOOD', 'GUID', 'F5',
        'WCAG', 'DPI', 'NSH', 'TSX', 'UI', 'UX', 'SQLITE', 'SVG', 'GPU', 'CTA', 'API',
        'CSS', 'JSON', 'HTML', 'ID', 'UID', 'OK', 'URL', 'PNG', 'HTTP', 'WINDOWS', 'ADR'
    )

    # 1. Every backticked uppercase identifier retained in DESIGN.md must exist as
    #    a token/typography/spacing/motion constant (no ghost names such as removed tokens).
    foreach ($match in [regex]::Matches($design, '`([A-Z][A-Z0-9_]{1,})`')) {
        $name = $match.Groups[1].Value
        if ($docOnlyNames -contains $name) { continue }
        if (-not $allowedNames.Contains($name)) {
            Add-DesignViolation $violations (Get-LineNumberAt $design $match.Index) "引用的设计常量/令牌 $name 不在 ui/design/{tokens,typography,spacing,motion}.ts 中" '同步令牌源或改为指向权威 TS 文件，禁止保留已不存在的常量名'
        }
    }

    # 2. Any hex color retained in DESIGN.md must exist in tokens.ts, and the
    #    focusRing pair must match LIGHT/DARK focusRing exactly.
    foreach ($match in [regex]::Matches($design, '#[0-9a-fA-F]{6}(?:[0-9a-fA-F]{2})?\b')) {
        $hex = $match.Value.ToLowerInvariant()
        if (-not $token.Hexes.Contains($hex)) {
            Add-DesignViolation $violations (Get-LineNumberAt $design $match.Index) "十六进制颜色 $($match.Value) 与 tokens.ts 调色板不一致" '改为 ui/design/tokens.ts 中的语义令牌或删除手写色值'
        }
    }
    $focusLine = @($design -split "`n" | Where-Object { $_ -match 'focusRing' -and $_ -match '#[0-9a-fA-F]{6}' }) | Select-Object -First 1
    if ($focusLine) {
        $focusHexes = @([regex]::Matches($focusLine, '#[0-9a-fA-F]{6}') | ForEach-Object { $_.Value.ToLowerInvariant() })
        if ($focusHexes.Count -lt 2) {
            Add-DesignViolation $violations 0 'focusRing 浅/深色取值不完整' '同时保留浅色与深色 focusRing 并与 tokens.ts 校验'
        } elseif ($focusHexes[0] -ne $token.Light['focusRing'] -or $focusHexes[1] -ne $token.Dark['focusRing']) {
            Add-DesignViolation $violations 0 "focusRing 浅/深色 ($($focusHexes[0]) / $($focusHexes[1])) 与 tokens.ts LIGHT/DARK focusRing ($($token.Light['focusRing']) / $($token.Dark['focusRing'])) 不一致" '更新 DESIGN.md 或 tokens.ts 使焦点环颜色一致'
        }
    }

    # 3. §01 retained parameter anchors must match spacing.ts.
    $gridRow = [regex]::Match($design, '(?m)^\|\s*`GRID`\s*\|\s*`?([0-9]+)px`?\s*\|')
    if (-not $gridRow.Success) {
        Add-DesignViolation $violations 0 'DESIGN.md §01 缺少可校验的 GRID 行' '保留 `GRID` 行并指向 ui/design/spacing.ts 网格步进'
    } elseif ([double]$gridRow.Groups[1].Value -ne $spacing['SPACE_1'].Number) {
        Add-DesignViolation $violations (Get-LineNumberAt $design $gridRow.Index) "GRID $($gridRow.Groups[1].Value)px 与 spacing.ts SPACE_1=$($spacing['SPACE_1'].Number) 不一致" '更新 DESIGN.md 的 GRID 与 SPACE_1 一致'
    }
    $elevationRow = [regex]::Match($design, '(?m)^\|\s*`ELEVATION`\s*\|([^\n]*)\|')
    if (-not $elevationRow.Success) {
        Add-DesignViolation $violations 0 'DESIGN.md §01 缺少可校验的 ELEVATION 行' '保留 `ELEVATION` 行并校验发丝边厚度'
    } else {
        $elevation = [regex]::Match($elevationRow.Groups[1].Value, '`?([0-9]+)px`?')
        if (-not $elevation.Success -or [double]$elevation.Groups[1].Value -ne $spacing['HAIRLINE'].Number) {
            Add-DesignViolation $violations (Get-LineNumberAt $design $elevationRow.Index) 'ELEVATION 发丝边厚度与 spacing.ts HAIRLINE 不一致' '更新 DESIGN.md 的 ELEVATION 与 HAIRLINE 一致'
        }
    }
    $radiusRow = [regex]::Match($design, '(?m)^\|\s*`RADIUS`\s*\|\s*[^|\n]*?`?([0-9]+)px`?')
    if (-not $radiusRow.Success) {
        Add-DesignViolation $violations 0 'DESIGN.md §01 缺少可校验的 RADIUS 行' '保留 `RADIUS` 行并指向 RADIUS_CONTROL 上限'
    } elseif ([double]$radiusRow.Groups[1].Value -ne $spacing['RADIUS_CONTROL'].Number) {
        Add-DesignViolation $violations (Get-LineNumberAt $design $radiusRow.Index) "RADIUS 上限 $($radiusRow.Groups[1].Value)px 与 spacing.ts RADIUS_CONTROL=$($spacing['RADIUS_CONTROL'].Number) 不一致" '更新 DESIGN.md 的 RADIUS 与 RADIUS_CONTROL 一致'
    }

    # 4. Any explicit constant = value / constant (value) annotation retained in
    #    DESIGN.md must match typography/spacing/motion constants.
    foreach ($map in @($typography, $spacing, $motion)) {
        foreach ($name in $map.Keys) {
            $entry = $map[$name]
            if ($null -eq $entry.Number) { continue }
            $patternEquals = '(?<![A-Za-z0-9_])' + [regex]::Escape($name) + '`?\s*(?:=|:|：)\s*`?([0-9]+(?:\.[0-9]+)?)(?:px|ms)?`?'
            $patternParen = '`?' + [regex]::Escape($name) + '`?\s*[（(]\s*`?([0-9]+(?:\.[0-9]+)?)\s*(?:px|ms)?`?\s*[）)]'
            $patterns = @($patternEquals, $patternParen)
            foreach ($pattern in $patterns) {
                foreach ($match in [regex]::Matches($design, $pattern)) {
                    $documented = [double]$match.Groups[1].Value
                    if ([Math]::Abs($documented - [double]$entry.Number) -gt 1e-9) {
                        Add-DesignViolation $violations (Get-LineNumberAt $design $match.Index) "常量 $name 在 DESIGN.md 写为 $documented，但源码值为 $($entry.Number)" '删除重复数值或同步到 ui/design 常量源'
                    }
                }
            }
        }
    }

    # 5. Motion red-line anchors: scale(0.96) must match MOTION_SCALE_FROM.
    if ($design -match 'scale\(\s*0\.96\s*\)' -and $null -ne $motion['MOTION_SCALE_FROM'] -and $motion['MOTION_SCALE_FROM'].Number -ne 0.96) {
        Add-DesignViolation $violations 0 "DESIGN.md 的 scale(0.96) 与 motion.ts MOTION_SCALE_FROM=$($motion['MOTION_SCALE_FROM'].Number) 不一致" '同步 DESIGN.md 或 motion.ts 的 MOTION_SCALE_FROM'
    }

    # 6. Typography/token/spacing/motion authority pointers and all seven tiers must stay documented.
    foreach ($required in @('ui/design/tokens.ts', 'ui/design/typography.ts', 'ui/design/spacing.ts', 'ui/design/motion.ts')) {
        if (-not $design.Contains($required)) {
            Add-DesignViolation $violations 0 "DESIGN.md 缺少权威指针 $required" '保留指向 ui/design 单源的指针，避免手写同步表'
        }
    }
    foreach ($tier in @('PAGE_TITLE', 'DETAIL_TITLE', 'CARD_HEADING', 'CONTROL', 'BODY', 'META', 'EYEBROW')) {
        if ($design -notmatch ('(?<![A-Za-z0-9_])' + $tier + '(?![A-Za-z0-9_])')) {
            Add-DesignViolation $violations 0 "DESIGN.md 缺少 7 档字号常量 $tier 的说明" "在 §03 保留 typography.ts 的 7 档常量名指针"
        }
    }

    # 7. Frequency gate retained as normative judgment; 0ms rows must match MOTION_NONE_MS.
    $gate = [regex]::Match($design, '(?s)###\s*1\.\s*动效频率闸门(.*?)(?=\n###\s|\n##\s|\z)')
    if (-not $gate.Success) {
        Add-DesignViolation $violations 0 'DESIGN.md 缺少动效频率闸门' '保留 §07.1 动效频率闸门判断性规范'
    } else {
        foreach ($trigger in @('键盘触发', '高频', '功能性数据')) {
            $row = @($gate.Groups[1].Value -split "`n" | Where-Object { $_ -match $trigger -and $_ -match '^\s*\|' }) | Select-Object -First 1
            if (-not $row -or $row -notmatch '(?<!\d)0ms\b') {
                Add-DesignViolation $violations 0 "动效频率闸门 $trigger 行缺少 0ms 判定" '保留键盘/高频/功能数据的 0ms 零动效红线'
            }
        }
        if ($null -ne $motion['MOTION_NONE_MS'] -and $motion['MOTION_NONE_MS'].Number -ne 0) {
            Add-DesignViolation $violations 0 "motion.ts MOTION_NONE_MS=$($motion['MOTION_NONE_MS'].Number) 必须为 0" '保持 MOTION_NONE_MS = 0 与频率闸门 0ms 一致'
        }
    }

    return $violations
}

if ($SelfTest) {
    $repoRoot = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..'))
    $temp = Join-Path ([IO.Path]::GetTempPath()) ('genshin-go-design-tokens-' + [guid]::NewGuid().ToString('N'))
    try {
        New-Item -ItemType Directory -Force -Path (Join-Path $temp 'ui/design') | Out-Null
        foreach ($file in @('tokens.ts', 'typography.ts', 'spacing.ts', 'motion.ts')) {
            Copy-Item -LiteralPath (Join-Path $repoRoot "ui/design/$file") -Destination (Join-Path $temp "ui/design/$file") -Force
        }
        $clean = [IO.File]::ReadAllText((Join-Path $repoRoot 'DESIGN.md'), [Text.Encoding]::UTF8)
        $utf8 = [Text.UTF8Encoding]::new($false)
        [IO.File]::WriteAllText((Join-Path $temp 'DESIGN.md'), $clean, $utf8)
        $cleanHits = @(Get-DesignTokenViolations $temp)
        if ($cleanHits.Count -ne 0) {
            throw "DESIGN 令牌同步自测失败：正确样例被误报（$($cleanHits -join '; ')）"
        }
        function Test-DirtyDesign([string]$name, [string]$old, [string]$new, [string]$needle) {
            if (-not $clean.Contains($old)) { throw "DESIGN 令牌同步自测失败：找不到反例锚点（$name）" }
            $dirty = $clean.Replace($old, $new)
            [IO.File]::WriteAllText((Join-Path $temp 'DESIGN.md'), $dirty, $utf8)
            $hits = @(Get-DesignTokenViolations $temp) -join "`n"
            if (-not $hits.Contains($needle)) {
                throw "DESIGN 令牌同步自测失败：反例未命中 $needle（$name，实际：$hits）"
            }
        }
        Test-DirtyDesign '错误焦点环 hex' '#845e22' '#123456' 'focusRing'
        Test-DirtyDesign '错误 GRID 数值' '| `GRID` | `4px` |' '| `GRID` | `8px` |' 'GRID'
        Test-DirtyDesign '错误 RADIUS 数值' '`RADIUS` | 封顶 `6px`' '`RADIUS` | 封顶 `8px`' 'RADIUS'
        Test-DirtyDesign '错误常量赋值' '`LABEL_SPINE`（配合' '`LABEL_SPINE` = 90px（配合' 'LABEL_SPINE'
        Test-DirtyDesign '不存在的令牌名' '# Genshin-Go' '# Genshin-Go `RARITY_FIVE_SOLID`' 'RARITY_FIVE_SOLID'
        Test-DirtyDesign '动效频率闸门缺失 0ms' '| **键盘触发** | `Tab` / `Shift+Tab` 焦点移动、`Enter` / `Esc`、快捷键 | **0ms（严禁动效）** |' '| **键盘触发** | `Tab` / `Shift+Tab` 焦点移动、`Enter` / `Esc`、快捷键 | **120ms（严禁动效）** |' '键盘触发'
        Write-Host 'DESIGN 令牌/数值同步自测通过（正例 + hex/GRID/RADIUS/常量/未知令牌/动效频率闸门反例）'
        exit 0
    } finally {
        if (Test-Path -LiteralPath $temp) { Remove-Item -LiteralPath $temp -Recurse -Force }
    }
}

if ([string]::IsNullOrWhiteSpace($Root)) {
    $Root = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..'))
}
$violations = Get-DesignTokenViolations $Root
if ($violations.Count -gt 0) {
    $violations | ForEach-Object { Write-Host $_ }
    throw "检测到 $($violations.Count) 处 DESIGN.md 与 ui/design 令牌/数值不同步；修复：同步 DESIGN.md 与 ui/design/{tokens,typography,spacing,motion}.ts，脚本位于 scripts/check-design-tokens.ps1（-SelfTest 可离线验证）"
}
Write-Host 'DESIGN 令牌/数值同步检查通过（hex/字号档位/间距/圆角/动效频率闸门/常量名与 ui/design 单源一致）'
