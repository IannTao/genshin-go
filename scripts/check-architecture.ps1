#requires -Version 7.2
<#
.SYNOPSIS
    Architecture fitness functions for Genshin-Go (issue #346, C1-C8).

.DESCRIPTION
    Deterministic static scans that turn the C1-C8 architecture review rules into
    zero-allowlist gates. Each violation names the owning architecture document
    and the fix direction. Also validates that docs/architecture/README.md links
    every required authority document via reachable relative links, keeps the
    C1-C9 matrix and script fix pointers, that AGENTS.md keeps minimal
    navigation pointers within line/byte caps, and that DESIGN.md is the single
    UI/UX authority-order definition with one design-flow entry skill. Called from
    scripts/check-static.ps1 and therefore from scripts/check-windows.ps1.

    C1 icon pipeline       docs/architecture/icon-pipeline.md
    C2 reactive bridge     docs/architecture/reactive-bridge.md
    C3 profile domain      docs/architecture/profile-domain.md
    C4 typed bridge        docs/architecture/native-bridge-typing.md
    C5 dead code           docs/architecture/inventory-workspace.md
    C6 artifact/local_db   docs/architecture/artifact-model.md
    C7 production isolation docs/adr/ADR-0005-production-test-isolation.md
    C8 miyoushe client     docs/architecture/miyoushe-record-client.md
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

function Get-LineCount([string]$text) {
    if ([string]::IsNullOrEmpty($text)) { return 0 }
    $trimmed = $text.TrimEnd("`n")
    if ($trimmed.Length -eq 0) { return 0 }
    return ($trimmed -split "`n").Count
}

function Get-ImplMethodCount([string]$source, [string]$header) {
    $depth = 0
    $seen = $false
    $count = 0
    foreach ($line in ($source -split "`n")) {
        if (-not $seen) {
            if ($line.TrimStart().StartsWith($header)) {
                $seen = $true
                $depth += [regex]::Matches($line, '\{').Count
                $depth -= [regex]::Matches($line, '\}').Count
            }
            continue
        }
        $trimmed = $line.TrimStart()
        if ($depth -eq 1 -and ($trimmed.StartsWith('pub(crate) fn ') -or $trimmed.StartsWith('pub fn '))) {
            $count++
        }
        $depth += [regex]::Matches($line, '\{').Count
        $depth -= [regex]::Matches($line, '\}').Count
        if ($depth -le 0) { break }
    }
    return $count
}

function Get-ProductionPart([string]$text) {
    if ($null -eq $text) { return '' }
    $lines = $text -split "`n"
    for ($i = 0; $i -lt $lines.Count; $i++) {
        $trimmed = $lines[$i].Trim()
        if ($trimmed -notmatch '^#\[cfg\(.*\btest\b.*\)\]$') { continue }
        $next = $i + 1
        while ($next -lt $lines.Count) {
            $nextTrimmed = $lines[$next].Trim()
            if ($nextTrimmed.Length -eq 0 -or $nextTrimmed.StartsWith('//')) {
                $next++
                continue
            }
            if ($nextTrimmed.StartsWith('#[')) {
                $attribute = $nextTrimmed
                $next++
                while (-not $attribute.Contains(']') -and $next -lt $lines.Count) {
                    $attribute += ' ' + $lines[$next].Trim()
                    $next++
                }
                continue
            }
            break
        }
        if ($next -lt $lines.Count -and $lines[$next].Trim() -match '^(?:pub\s+)?mod\s+') {
            return (($lines[0..($i - 1)]) -join "`n")
        }
    }
    return $text
}

function Get-RepoFileMap([string]$root) {
    $map = @{}
    $skipDirs = @('.git', 'target', '.nsh', 'node_modules', '.scratch', 'dist', 'vendor', '.orca')
    $stack = [Collections.Generic.Stack[string]]::new()
    $stack.Push($root)
    while ($stack.Count -gt 0) {
        $dir = $stack.Pop()
        $subDirs = @()
        try { $subDirs = [IO.Directory]::GetDirectories($dir) } catch { continue }
        foreach ($sub in $subDirs) {
            $name = [IO.Path]::GetFileName($sub)
            if ($skipDirs -contains $name) { continue }
            $stack.Push($sub)
        }
        foreach ($file in [IO.Directory]::GetFiles($dir)) {
            $ext = [IO.Path]::GetExtension($file).ToLowerInvariant()
            if ($ext -ne '.rs' -and $ext -ne '.ts' -and $ext -ne '.tsx') { continue }
            $rel = [IO.Path]::GetRelativePath($root, $file).Replace('\', '/')
            $map[$rel] = $file
        }
    }
    return $map
}

function Add-Violation {
    param(
        [System.Collections.Generic.List[string]]$List,
        [string]$Category,
        [string]$Rel,
        [int]$Line,
        [string]$Message,
        [string]$Fix
    )
    $loc = if ($Line -gt 0) { "${Rel}:${Line}" } else { $Rel }
    $List.Add("[$Category] ${loc}: $Message；修复：$Fix")
}

function Add-NeedleViolations {
    param(
        [System.Collections.Generic.List[string]]$List,
        [string]$Category,
        [string]$Rel,
        [string]$Text,
        [string[]]$Needles,
        [string]$Message,
        [string]$Fix
    )
    if ([string]::IsNullOrEmpty($Text)) { return }
    $lines = $Text -split "`n"
    for ($i = 0; $i -lt $lines.Count; $i++) {
        foreach ($needle in $Needles) {
            if ($lines[$i].Contains($needle)) {
                Add-Violation $List $Category $Rel ($i + 1) "$Message（命中 ``$needle``）" $Fix
            }
        }
    }
}

function Get-MarkdownRelativeLinkTargets {
    param([string]$Text)
    $targets = [Collections.Generic.List[string]]::new()
    if ([string]::IsNullOrEmpty($Text)) { return $targets }
    $stripped = [regex]::Replace($Text, '(?ms)^```.*?^```', '')
    $stripped = [regex]::Replace($stripped, '`[^`\r\n]*`', '')
    foreach ($match in [regex]::Matches($stripped, '\]\(\s*<?([^)\s>]+)>?(?:\s+"[^"]*")?\s*\)')) {
        $rel = $match.Groups[1].Value.Trim()
        if ([string]::IsNullOrWhiteSpace($rel)) { continue }
        if ($rel -match '^(?:https?://|mailto:|conversation://|file://|#)') { continue }
        $targets.Add($rel)
    }
    return $targets
}

function Get-ArchitectureIndexViolations {
    param([string]$Root)
    $violations = [Collections.Generic.List[string]]::new()
    $indexRel = 'docs/architecture/README.md'
    $indexPath = Join-Path $Root $indexRel
    $indexText = Read-Utf8Text $indexPath
    $requiredDocs = @(
        'docs/architecture/icon-pipeline.md', 'docs/architecture/reactive-bridge.md',
        'docs/architecture/profile-domain.md', 'docs/architecture/native-bridge-typing.md',
        'docs/architecture/artifact-model.md', 'docs/architecture/miyoushe-record-client.md',
        'docs/architecture/inventory-workspace.md', 'docs/architecture/seams.md',
        'docs/adr/ADR-0005-production-test-isolation.md', 'docs/adr/0008-role-data-notifications.md',
        'docs/agents/testing-seams.md', 'docs/agents/seam-review-checklist.md')
    foreach ($requiredDoc in $requiredDocs) {
        if (-not (Test-Path -LiteralPath (Join-Path $Root $requiredDoc) -PathType Leaf)) {
            Add-Violation $violations '总览' $requiredDoc 0 '缺少架构/协作权威文档' '恢复该文档并保持 docs/architecture/README.md 的索引有效'
        }
    }
    if ($null -eq $indexText) {
        Add-Violation $violations '总览' $indexRel 0 '缺少架构总览与护栏索引' '创建 docs/architecture/README.md，保留触发词导航、C1-C9 索引与修复指引'
        return $violations
    }
    $indexDir = Split-Path -Parent $indexPath
    $resolvedLinks = [Collections.Generic.HashSet[string]]::new([StringComparer]::OrdinalIgnoreCase)
    foreach ($rel in @(Get-MarkdownRelativeLinkTargets $indexText)) {
        $resolved = [IO.Path]::GetFullPath((Join-Path $indexDir $rel))
        $resolvedLinks.Add($resolved) | Out-Null
        if (-not (Test-Path -LiteralPath $resolved)) {
            Add-Violation $violations '总览' $indexRel 0 "索引链接不可达：$rel" '修复 docs/architecture/README.md 的相对链接使其指向存在的权威文档'
        }
    }
    foreach ($requiredDoc in $requiredDocs) {
        if (-not (Test-Path -LiteralPath (Join-Path $Root $requiredDoc) -PathType Leaf)) { continue }
        $resolvedRequired = [IO.Path]::GetFullPath((Join-Path $Root $requiredDoc))
        if (-not $resolvedLinks.Contains($resolvedRequired)) {
            Add-Violation $violations '总览' $indexRel 0 "索引缺少权威文档链接：$requiredDoc" '在 docs/architecture/README.md 的触发词导航或审阅指针中链接该文档'
        }
    }
    for ($c = 1; $c -le 9; $c++) {
        if ($indexText -notmatch "(?m)^\|\s*C$c\s*\|") {
            Add-Violation $violations '总览' $indexRel 0 "索引缺少 C$c 收口行" '保持 docs/architecture/README.md 的 C1-C9 收口矩阵完整'
        }
    }
    foreach ($needle in @('check-architecture.ps1', 'check-seams.ps1', 'check-dead-code.ps1', 'check-native-types.ps1')) {
        if (-not $indexText.Contains($needle)) {
            Add-Violation $violations '总览' $indexRel 0 "索引缺少脚本/修复指引指针：$needle" '在 docs/architecture/README.md 保留脚本报错与生成命令的修复指引'
        }
    }
    return $violations
}

function Get-AgentGuideViolations {
    param([string]$Root)
    $violations = [Collections.Generic.List[string]]::new()
    $agentsPath = Join-Path $Root 'AGENTS.md'
    $agents = Read-Utf8Text $agentsPath
    if ($null -eq $agents) {
        Add-Violation $violations '总览' 'AGENTS.md' 0 '缺少仓库协作指引' '恢复 AGENTS.md 并指向 docs/architecture/README.md'
    } else {
        foreach ($keyword in @(
                'docs/architecture/README.md', 'CODING_STANDARDS.md', 'DESIGN.md', 'GLOSSARY.md', 'docs/adr/',
                'docs/dev-isolation.md', 'docs/agents/issue-tracker.md', 'docs/agents/testing-seams.md',
                '.agents/skills/'
            )) {
            if (-not $agents.Contains($keyword)) {
                Add-Violation $violations '总览' 'AGENTS.md' 0 "AGENTS.md 缺少关键指针：$keyword" '保持 AGENTS.md 稀疏并保留安全/操作/术语/导航/技能关键指针'
            }
        }
        foreach ($rel in @(Get-MarkdownRelativeLinkTargets $agents)) {
            $resolved = [IO.Path]::GetFullPath((Join-Path $Root $rel))
            if (-not (Test-Path -LiteralPath $resolved)) {
                Add-Violation $violations '总览' 'AGENTS.md' 0 "AGENTS.md 链接不可达：$rel" '修复 AGENTS.md 的相对链接或改为权威文档中的有效指针'
            }
        }
        $lineCount = Get-LineCount $agents
        if ($lineCount -gt 80) {
            Add-Violation $violations '总览' 'AGENTS.md' $lineCount 'AGENTS.md 超过 80 行（应保持稀疏指针）' '将细节留在 docs/architecture 与 docs/agents，只保留关键指针'
        }
        $byteCount = [Text.Encoding]::UTF8.GetByteCount($agents)
        if ($byteCount -gt 4096) {
            Add-Violation $violations '总览' 'AGENTS.md' 0 "AGENTS.md 为 $byteCount 字节，超过 4096 字节上限" '保持根指引稀疏，把细节放到按需文档与技能'
        }
    }
    $skillsReadme = Read-Utf8Text (Join-Path $Root '.agents/skills/README.md')
    if ($null -eq $skillsReadme) {
        Add-Violation $violations '总览' '.agents/skills/README.md' 0 '缺少项目技能索引' '恢复 .agents/skills/README.md 并补充 docs/architecture/README.md 指针'
    } elseif (-not $skillsReadme.Contains('docs/architecture/README.md')) {
        Add-Violation $violations '总览' '.agents/skills/README.md' 0 '技能索引缺少架构总览指针' '在 .agents/skills/README.md 链接 docs/architecture/README.md 与 seam-review-checklist.md'
    }
    foreach ($removedProcess in @(
            'docs/agents/parallel-development-playbook.md',
            'docs/agents/worker-spec-template.md',
            'docs/agents/reviewer-checklist.md',
            'docs/agents/workflows/new-feature.md'
        )) {
        if (Test-Path -LiteralPath (Join-Path $Root $removedProcess)) {
            Add-Violation $violations '总览' $removedProcess 0 "已按 #354 盲测删除的过程 prose 不应恢复：$removedProcess" '过程 prose 未通过 #354 盲测门槛；如确需恢复先重跑评估并更新 docs/validation/no-prose-354-surviving-prose.md'
        }
    }
    return $violations
}

function Get-LineNumberAt([string]$Text, [int]$Index) {
    if ($Index -le 0) { return 1 }
    return (($Text.Substring(0, $Index) -split "`n").Count)
}

function Get-UiAuthorityViolations {
    param([string]$Root)
    $violations = [Collections.Generic.List[string]]::new()
    $canonicalRel = 'DESIGN.md'
    $canonical = Read-Utf8Text (Join-Path $Root $canonicalRel)
    if ($null -eq $canonical) {
        Add-Violation $violations 'UI 权威' $canonicalRel 0 '缺少单一 UI/UX 权威顺序定义所在文档' '保持 DESIGN.md「权威来源与冲突仲裁」为全仓唯一权威顺序定义，其他文档/技能只引用该节'
    } else {
        foreach ($needle in @(
                '本仓库 UI/UX 权威顺序只在本节定义', 'owner 最新拍板', 'ui/design/tokens.ts', 'GLOSSARY.md',
                'nsh-design-guides', 'references/motion-gate.md'
            )) {
            if (-not $canonical.Contains($needle)) {
                Add-Violation $violations 'UI 权威' $canonicalRel 0 "DESIGN.md 缺少单一权威顺序要素：$needle" '在 DESIGN.md「权威来源与冲突仲裁」保留 owner 决策 → DESIGN.md/tokens.ts/GLOSSARY.md → nsh-design-guides（含 motion-gate）的唯一顺序定义'
            }
        }
    }

    $requiredDocs = @(
        '.agents/skills/README.md',
        '.agents/skills/genshin-go-ui-rules/SKILL.md',
        '.agents/skills/nsh-design-guides/SKILL.md',
        '.agents/skills/nsh-design-guides/references/motion-gate.md',
        '.agents/skills/nsh-design-guides/references/checklists.md',
        'docs/design/README.md'
    )
    foreach ($doc in $requiredDocs) {
        if (-not (Test-Path -LiteralPath (Join-Path $Root $doc) -PathType Leaf)) {
            Add-Violation $violations 'UI 权威' $doc 0 '缺少必需的 UI 规范/流程/归档文档' '恢复该文档并保持 .agents/skills/README.md 与 docs/design/README.md 的索引有效'
        }
    }
    foreach ($oldSkill in @('uiux-design-method', 'uiux-page-audit', 'uiux-html-preview', 'uiux-handoff-acceptance')) {
        $oldPath = ".agents/skills/$oldSkill/SKILL.md"
        if (Test-Path -LiteralPath (Join-Path $Root $oldPath) -PathType Leaf) {
            Add-Violation $violations 'UI 权威' $oldPath 0 "旧设计 skill 目录不应恢复：$oldSkill" '不恢复旧设计 skill 目录；规范与清单以 DESIGN.md 与 nsh-design-guides 的现有引用为准'
        }
    }
    foreach ($removedVendored in @(
            '.agents/skills/rust-skills',
            '.agents/skills/nsh/references',
            '.agents/skills/nsh-design-guides/references/design-guides.md'
        )) {
        if (Test-Path -LiteralPath (Join-Path $Root $removedVendored)) {
            Add-Violation $violations 'UI 权威' $removedVendored 0 "已按 #352 删除的上游 vendored 文本块不应恢复：$removedVendored" '上游通用文本已由 #352 盲测判定删除；保留项目覆盖、motion-gate、验收清单与 nsh MCP/在线指针，重新引入前重跑评估并更新 docs/validation/no-prose-352-vendored-skills.md'
        }
    }
    if (Test-Path -LiteralPath (Join-Path $Root '.agents/skills/ui-design-workflow')) {
        Add-Violation $violations 'UI 权威' '.agents/skills/ui-design-workflow' 0 '已按 #354 盲测删除的 UI 流程 skill 不应恢复：.agents/skills/ui-design-workflow' 'UI 流程 skill 未通过 #354 盲测门槛；如确需恢复先重跑评估并更新 docs/validation/no-prose-354-surviving-prose.md'
    }

    $scoped = [Collections.Generic.HashSet[string]]::new([StringComparer]::OrdinalIgnoreCase)
    foreach ($single in @('AGENTS.md', 'README.md', '.agents/skills/README.md', 'docs/architecture/README.md', 'docs/design/README.md')) {
        $full = Join-Path $Root $single
        if (Test-Path -LiteralPath $full -PathType Leaf) { $scoped.Add($full) | Out-Null }
    }
    $agentsSkills = Join-Path $Root '.agents/skills'
    if (Test-Path -LiteralPath $agentsSkills -PathType Container) {
        foreach ($skillDir in @(Get-ChildItem -LiteralPath $agentsSkills -Directory)) {
            $skillMd = Join-Path $skillDir.FullName 'SKILL.md'
            if (Test-Path -LiteralPath $skillMd -PathType Leaf) { $scoped.Add($skillMd) | Out-Null }
        }
        $workflowRefs = Join-Path $agentsSkills 'ui-design-workflow/references'
        if (Test-Path -LiteralPath $workflowRefs -PathType Container) {
            foreach ($file in @(Get-ChildItem -LiteralPath $workflowRefs -File -Filter '*.md')) { $scoped.Add($file.FullName) | Out-Null }
        }
    }
    $agentsDocs = Join-Path $Root 'docs/agents'
    if (Test-Path -LiteralPath $agentsDocs -PathType Container) {
        foreach ($file in @(Get-ChildItem -LiteralPath $agentsDocs -Recurse -File -Filter '*.md')) { $scoped.Add($file.FullName) | Out-Null }
    }

    $forbiddenLiterals = @(
        'uiux-design-method', 'uiux-page-audit', 'uiux-html-preview', 'uiux-handoff-acceptance',
        'sole UI/UX', 'Sole UI', 'sole normative UI',
        '唯一 UI 规范', '唯一权威', '唯一权威仍是', '唯一权威的跨页',
        '设计方法总入口', 'UI/UX 设计方法总入口', '**总入口**',
        'owner 最新拍板', '## 轻量公共底座与页内审阅工具'
    )
    $canonicalFull = [IO.Path]::GetFullPath((Join-Path $Root $canonicalRel))
    foreach ($file in $scoped) {
        $full = [IO.Path]::GetFullPath($file)
        if ($full.Equals($canonicalFull, [StringComparison]::OrdinalIgnoreCase)) { continue }
        if (-not (Test-Path -LiteralPath $full -PathType Leaf)) { continue }
        $text = Read-Utf8Text $full
        if ($null -eq $text) { continue }
        $rel = [IO.Path]::GetRelativePath($Root, $full).Replace('\', '/')
        foreach ($needle in $forbiddenLiterals) {
            $index = $text.IndexOf($needle, [StringComparison]::OrdinalIgnoreCase)
            if ($index -ge 0) {
                Add-Violation $violations 'UI 权威' $rel (Get-LineNumberAt $text $index) "出现与单一权威/单一流程入口冲突的声明或旧入口：$needle" '删除第二套权威顺序/总入口/旧 skill 引用，改为指向 DESIGN.md「权威来源与冲突仲裁」'
            }
        }
        foreach ($match in [regex]::Matches($text, '(?im)^#{1,4}\s*(?:权威与优先级|权威与分工|权威顺序|Authority\s*&\s*Precedence)\s*$')) {
            Add-Violation $violations 'UI 权威' $rel (Get-LineNumberAt $text $match.Index) "出现第二处权威顺序/分工定义标题：$($match.Value.Trim())" '删除该节，改为引用 DESIGN.md「权威来源与冲突仲裁」'
        }
    }
    return $violations
}

function Get-NativeContractValueViolations {
    param([string]$Rel, [string]$Source)
    $found = [Collections.Generic.List[string]]::new()
    $lines = $Source -split "`n"
    $index = 0
    while ($index -lt $lines.Count) {
        if ($lines[$index].Trim() -ne '#[module]') { $index++; continue }
        $cursor = $index + 1
        $implLine = -1
        while ($cursor -lt $lines.Count -and $cursor -lt ($index + 40)) {
            $trimmed = $lines[$cursor].Trim()
            if ($trimmed.StartsWith('impl ') -and $trimmed.EndsWith('{')) { $implLine = $cursor; break }
            if ($trimmed -eq '#[module]' -or $trimmed.StartsWith('pub struct ')) { break }
            $cursor++
        }
        if ($implLine -ge 0) {
            $methodLine = $implLine + 1
            while ($methodLine -lt $lines.Count -and $lines[$methodLine] -ne '}') {
                $line = $lines[$methodLine]
                $indent = $line.Length - $line.TrimStart().Length
                $trimmed = $line.TrimStart()
                if ($indent -le 4 -and (
                        $trimmed.StartsWith('pub fn ') -or
                        $trimmed.StartsWith('pub(crate) fn ') -or
                        $trimmed.StartsWith('pub async fn ') -or
                        $trimmed.StartsWith('pub(crate) async fn '))) {
                    $signature = $line.Trim()
                    $end = $methodLine
                    while (-not $signature.Contains('{') -and ($end + 1) -lt $lines.Count) {
                        $end++
                        $signature += ' ' + $lines[$end].Trim()
                    }
                    if ($signature -match '(?<![A-Za-z0-9_])Value(?![A-Za-z0-9_])') {
                        $name = if ($signature -match 'fn\s+([A-Za-z0-9_]+)\s*\(') { $Matches[1] } else { '<unknown>' }
                        $found.Add("${Rel}:$($methodLine + 1):$name")
                    }
                    $methodLine = $end
                }
                $methodLine++
            }
            $index = $implLine
        }
        $index++
    }
    return $found
}

function Get-DuplicateAdrNumbers([string[]]$FileNames) {
    $groups = @{}
    foreach ($name in $FileNames) {
        if ($name -notmatch '^(?:ADR-)?(\d{4})-[^.]+\.md$') { continue }
        $number = [int]$Matches[1]
        if (-not $groups.ContainsKey($number)) { $groups[$number] = [Collections.Generic.List[string]]::new() }
        $groups[$number].Add($name)
    }
    $duplicates = [Collections.Generic.List[string]]::new()
    foreach ($number in ($groups.Keys | Sort-Object)) {
        if ($groups[$number].Count -gt 1) {
            $duplicates.Add(('{0:D4}: {1}' -f $number, (($groups[$number] | Sort-Object) -join ', ')))
        }
    }
    return $duplicates
}

function Get-ArchitectureViolations([string]$root) {
    $violations = [Collections.Generic.List[string]]::new()
    $fileMap = Get-RepoFileMap $root
    $readCache = @{}
    function Get-Text([string]$rel) {
        if ($readCache.ContainsKey($rel)) { return $readCache[$rel] }
        $text = $null
        if ($fileMap.ContainsKey($rel)) {
            $text = Read-Utf8Text $fileMap[$rel]
        } else {
            $text = Read-Utf8Text (Join-Path $root $rel)
        }
        $readCache[$rel] = $text
        return $text
    }

    $workbenchRust = @($fileMap.Keys | Where-Object { $_ -match '^crates/workbench/src/.*\.rs$' } | Sort-Object)
    $coreRust = @($fileMap.Keys | Where-Object { $_ -match '^crates/core/src/.*\.rs$' } | Sort-Object)
    $uiFiles = @($fileMap.Keys | Where-Object { $_ -match '^ui/.*\.(ts|tsx)$' } | Sort-Object)
    $isTestSource = { param([string]$rel) $rel -match '(^|/)tests\.rs$|_tests\.rs$|(^|/)tests/' }
    $isWorkbenchBridge = { param([string]$rel) $rel -eq 'crates/workbench/src/profile_bridge.rs' -or $rel -match '^crates/workbench/src/.*bridge\.rs$' }

    # ------------------------------------------------------------------
    # C1: 官方图标解析与缓存管线
    # ------------------------------------------------------------------
    $iconDoc = 'docs/architecture/icon-pipeline.md'
    $iconDocText = Get-Text $iconDoc
    if ($null -eq $iconDocText) {
        Add-Violation $violations 'C1 图标' $iconDoc 0 '缺少图标管线权威文档' '先读 docs/architecture/icon-pipeline.md 并保留该文档'
    } elseif (-not ($iconDocText.Contains('NativeIcons') -and $iconDocText.Contains('ui/iconLoader.ts') -and $iconDocText.Contains('禁止事项'))) {
        Add-Violation $violations 'C1 图标' $iconDoc 0 '文档缺少 NativeIcons / ui/iconLoader.ts / 禁止事项 指针' '保持 docs/architecture/icon-pipeline.md 为图标管线唯一权威文档并指向共享模块'
    }
    $iconBridge = Get-Text 'crates/workbench/src/icon_bridge.rs'
    if ($null -eq $iconBridge) {
        Add-Violation $violations 'C1 图标' 'crates/workbench/src/icon_bridge.rs' 0 '缺少唯一图标桥接入口' '恢复 crates/workbench/src/icon_bridge.rs 的 NativeIcons.icon 入口（见 docs/architecture/icon-pipeline.md）'
    } elseif (-not ($iconBridge.Contains('parse_icon_ref') -and $iconBridge.Contains('resolve_icon_ref'))) {
        Add-Violation $violations 'C1 图标' 'crates/workbench/src/icon_bridge.rs' 0 '图标解析未走 parse_icon_ref / resolve_icon_ref 唯一入口' '复用 icon_bridge.rs 的 IconRef 解析与解析规则（见 docs/architecture/icon-pipeline.md）'
    }
    $iconLoader = Get-Text 'ui/iconLoader.ts'
    if ($null -eq $iconLoader) {
        Add-Violation $violations 'C1 图标' 'ui/iconLoader.ts' 0 '缺少唯一 TSX 图标加载器' '恢复 ui/iconLoader.ts 的 IconRef/loadIcon/useIconPath 共享缓存（见 docs/architecture/icon-pipeline.md）'
    } elseif (-not ($iconLoader.Contains('NativeIcons.icon') -and $iconLoader.Contains('IconRef') -and $iconLoader.Contains('loadIcon'))) {
        Add-Violation $violations 'C1 图标' 'ui/iconLoader.ts' 0 '图标加载器未声明 NativeIcons.icon / IconRef / loadIcon 契约' '所有页面图标槽位只消费 ui/iconLoader.ts 与 NativeIcons.icon（见 docs/architecture/icon-pipeline.md）'
    }
    if ($fileMap.ContainsKey('ui/profile/icon_cache.ts')) {
        Add-Violation $violations 'C1 图标' 'ui/profile/icon_cache.ts' 0 '已删除的页面图标缓存文件被重新引入' '删除该文件并改用 ui/iconLoader.ts（见 docs/architecture/icon-pipeline.md）'
    }
    $iconFix = '改用 NativeIcons/icon_bridge 与 ui/iconLoader.ts（见 docs/architecture/icon-pipeline.md）'
    foreach ($rel in $workbenchRust) {
        if ($rel -match '^crates/workbench/src/icon_bridge(\.rs|/)') { continue }
        if (& $isTestSource $rel) { continue }
        $production = Get-ProductionPart (Get-Text $rel)
        Add-NeedleViolations $violations 'C1 图标' $rel $production @('async fn icon(', 'daily_note_icon') '在 icon_bridge 之外重复定义图标端点' $iconFix
    }
    $iconBridgeForbidden = @('ImageCache::open', 'Placeholder::new', 'ImageCategory', 'ImageOutcome::Placeholder', 'async fn icon(', 'daily_note_icon')
    foreach ($rel in $workbenchRust) {
        if ($rel -eq 'crates/workbench/src/icon_bridge.rs' -or $rel -match '^crates/workbench/src/icon_bridge/') { continue }
        if (-not (& $isWorkbenchBridge $rel)) { continue }
        $production = Get-ProductionPart (Get-Text $rel)
        Add-NeedleViolations $violations 'C1 图标' $rel $production $iconBridgeForbidden '业务桥接自建图标端点或第二份 ImageCache' $iconFix
    }
    $uiIconForbidden = @(
        'iconPathCache', 'Map<string, string | null>',
        'NativeProfile.icon', 'InventoryBridge.icon', 'AchievementsBridge.icon', 'EncyclopediaBridge.icon',
        'NativeWishes.icon', 'NativeHomeGame.dailyNoteIcon',
        'loadProfileIcon', 'loadInventoryIcon', 'loadAchievementIcon', 'loadEncyclopediaIcon', 'loadWishIcon'
    )
    $uiIconMapFiles = @(
        'ui/profile/parts.tsx', 'ui/inventory/parts.tsx', 'ui/home/daily-note.tsx',
        'ui/achievements/parts.tsx', 'ui/encyclopedia/parts.tsx', 'ui/wishes/WishesPage.tsx'
    )
    foreach ($rel in $uiFiles) {
        $text = Get-Text $rel
        Add-NeedleViolations $violations 'C1 图标' $rel $text $uiIconForbidden 'UI 页面自建图标缓存或绕过共享图标加载器' '改用 ui/iconLoader.ts 的 IconRef/loadIcon/useIconPath（见 docs/architecture/icon-pipeline.md）'
        if ($uiIconMapFiles -contains $rel) {
            Add-NeedleViolations $violations 'C1 图标' $rel $text @('new Map<string, string>') '图标消费页面自建 Map 缓存' '删除页面 Map，统一走 ui/iconLoader.ts 有界 LRU（见 docs/architecture/icon-pipeline.md）'
        }
    }

    # ------------------------------------------------------------------
    # C2: 原生响应式发布与 TSX 订阅生命周期
    # ------------------------------------------------------------------
    $reactiveFix = '复用 crates/workbench/src/reactive_bridge.rs 与 ui/shell/native-store.ts/native-stores.ts（见 docs/architecture/reactive-bridge.md）'
    foreach ($rel in $workbenchRust) {
        $text = Get-Text $rel
        if ($rel -ne 'crates/workbench/src/reactive_bridge.rs') {
            Add-NeedleViolations $violations 'C2 响应式' $rel $text @('struct ListenerSlot', 'struct BridgeSlot', 'revision.fetch_add', 'next_snapshot_revision') '手写响应式槽位或 revision 递增' $reactiveFix
        }
        if ($rel -ne 'crates/workbench/src/reactive_bridge.rs' -and $rel -match '^crates/workbench/src/(accounts/bridge|launcher/home_game_bridge|launcher/settings/bridge|plugins/bridge|profile_bridge|wishes/bridge)\.rs$') {
            Add-NeedleViolations $violations 'C2 响应式' $rel $text @('fetch_add') '桥接快照内手写 revision 递增' $reactiveFix
        }
        if ($rel -ne 'crates/workbench/src/tone.rs' -and $rel -ne 'crates/workbench/src/reactive_bridge.rs') {
            Add-NeedleViolations $violations 'C2 响应式' $rel $text @('const fn tone_key', 'pub(crate) fn tone_key', 'Tone::Neutral => "neutral"') '重复实现 tone 映射' '改用 crates/workbench/src/tone.rs 的 tone_key（见 docs/architecture/reactive-bridge.md）'
        }
    }
    if ($fileMap.ContainsKey('ui/shell/uid.ts')) {
        Add-Violation $violations 'C2 响应式' 'ui/shell/uid.ts' 0 '已删除的客户端 UID 竞态模块被重新引入' '删除 ui/shell/uid.ts，复用 ui/shell/native-store.ts（见 docs/architecture/reactive-bridge.md）'
    }
    foreach ($requiredUi in @('ui/shell/native-store.ts', 'ui/shell/native-stores.ts', 'ui/design/tone.ts', 'ui/shell/notifications.tsx')) {
        if (-not $fileMap.ContainsKey($requiredUi)) {
            Add-Violation $violations 'C2 响应式' $requiredUi 0 '缺少共享响应式/通知 seam 文件' '恢复共享 seam 并只通过 native-store/native-stores/tone.ts 接入（见 docs/architecture/reactive-bridge.md）'
        }
    }
    $uiToneForbidden = @('function receiptTone', 'function asTone', 'function snapshotTone', 'function toBadgeTone', 'function notificationToneFromNotice', 'function badgeTone(', 'function noticeTone(')
    $uiSubscribeForbidden = @(
        'NativeAccount.subscribe', 'NativeSettings.subscribe', 'NativeHomeGame.subscribe',
        'NativePlugins.subscribe', 'NativeProfile.subscribe', 'NativeWishes.subscribe',
        'subscribeWishes(', 'subscribeProfile('
    )
    $uiReactiveFix = '复用 ui/shell/native-store.ts / native-stores.ts 与 ui/design/tone.ts（见 docs/architecture/reactive-bridge.md）'
    foreach ($rel in $uiFiles) {
        $text = Get-Text $rel
        if ($rel -ne 'ui/design/tone.ts') {
            Add-NeedleViolations $violations 'C2 响应式' $rel $text $uiToneForbidden '重复实现 tone 映射' '改用 ui/design/tone.ts 的 Tone/asTone/isAlertTone（见 docs/architecture/reactive-bridge.md）'
        }
        if ($rel -ne 'ui/shell/native-store.ts' -and $rel -ne 'ui/design/tone.ts') {
            Add-NeedleViolations $violations 'C2 响应式' $rel $text @('let delivered = false') '手写订阅竞态守卫' '改用 ui/shell/native-store.ts 的 createSubscriptionMachine（见 docs/architecture/reactive-bridge.md）'
        }
        if ($rel -ne 'ui/shell/native-stores.ts') {
            Add-NeedleViolations $violations 'C2 响应式' $rel $text $uiSubscribeForbidden '绕过共享 store 直接订阅原生桥接' $uiReactiveFix
        }
        if ($rel -eq 'ui/shell/notifications.tsx') {
            Add-NeedleViolations $violations 'C2 响应式' $rel $text @('ShellNotice', 'GlobalNotificationBar', 'NotificationCount') '重新引入已删除的死通知栏段' '保持 ui/shell/notifications.tsx 只保留通知中心转发导出（见 docs/architecture/reactive-bridge.md）'
        }
    }

    # ------------------------------------------------------------------
    # C3: Profile 领域、修订 seam 与缓存所有权
    # ------------------------------------------------------------------
    $profileDoc = Get-Text 'docs/architecture/profile-domain.md'
    if ($null -eq $profileDoc) {
        Add-Violation $violations 'C3 Profile' 'docs/architecture/profile-domain.md' 0 '缺少 profile 领域权威文档' '保留 docs/architecture/profile-domain.md（修订表/缓存键/门面边界）'
    }
    $profileFix = '见 docs/architecture/profile-domain.md；planner/growth 动作放独立 NativePlanner/NativeGrowth 桥接'
    $profileFiles = @(
        @{ Rel = 'crates/workbench/src/profile_bridge.rs'; MaxLines = 1900; Header = 'impl NativeProfile {'; MaxMethods = 32 },
        @{ Rel = 'crates/workbench/src/planner/bridge.rs'; MaxLines = 600; Header = 'impl NativePlanner {'; MaxMethods = 20 },
        @{ Rel = 'crates/workbench/src/growth/bridge.rs'; MaxLines = 1500; Header = 'impl NativeGrowth {'; MaxMethods = 8 }
    )
    foreach ($spec in $profileFiles) {
        $text = Get-Text $spec.Rel
        if ($null -eq $text) {
            Add-Violation $violations 'C3 Profile' $spec.Rel 0 '缺少领域桥接文件' $profileFix
            continue
        }
        $lines = Get-LineCount $text
        if ($lines -gt $spec.MaxLines) {
            Add-Violation $violations 'C3 Profile' $spec.Rel $lines "行数 $lines 超过阈值 $($spec.MaxLines)" "拆分领域模块并保持桥接为窄门面；$profileFix"
        }
        $methods = Get-ImplMethodCount $text $spec.Header
        if ($methods -gt $spec.MaxMethods) {
            Add-Violation $violations 'C3 Profile' $spec.Rel 0 "$($spec.Header) 方法数 $methods 超过阈值 $($spec.MaxMethods)" "移出新领域动作，保持窄接口预算；$profileFix"
        }
    }
    $profileBridgeText = Get-Text 'crates/workbench/src/profile_bridge.rs'
    if ($null -ne $profileBridgeText) {
        Add-NeedleViolations $violations 'C3 Profile' 'crates/workbench/src/profile_bridge.rs' $profileBridgeText @(
            'pub(crate) fn planner_', 'pub(crate) fn growth_', 'data_present', 'data_available',
            'character_growth_plans', 'weapon_growth_plans', 'artifact_presets'
        ) '桥接回堆 planner/growth 方法、bool 数据能力标记或领域表名' $profileFix
    }
    $forbiddenTables = @(
        'uid_spaces', 'uid_history', 'active_uid', 'account_authorization', 'passport_device',
        'wish_records', 'achievement_records', 'owned_characters', 'inventory_snapshots',
        'material_catalog', 'inventory_materials', 'character_growth_plans', 'weapon_growth_plans',
        'game_sign_in_settings', 'game_sign_in_records', 'playtime_sessions', 'artifact_presets',
        'artifact_preset_slots', 'artifact_preset_automation', 'artifact_preset_results',
        'artifact_auto_wear', 'artifact_auto_wear_global', 'account_profile_cache', 'daily_note_cache',
        'artifact_build_targets', 'artifact_scenarios', 'artifact_triage_settings', 'artifact_resource_state'
    )
    $bridgeSqlForbidden = @('SELECT ', 'INSERT INTO', 'UPDATE ', 'DELETE FROM', 'CREATE TABLE', 'ALTER TABLE', 'json_each', 'json_extract')
    foreach ($rel in $workbenchRust) {
        if (-not (& $isWorkbenchBridge $rel)) { continue }
        if ($rel -eq 'crates/workbench/src/icon_bridge.rs' -or $rel -match '^crates/workbench/src/icon_bridge/') { continue }
        $production = Get-ProductionPart (Get-Text $rel)
        Add-NeedleViolations $violations 'C3 Profile' $rel $production $bridgeSqlForbidden '桥接内出现 SQL 或领域表名' "把 SQL 归还到领域 store（ReadTx）；$profileFix"
    }
    foreach ($rel in $workbenchRust) {
        if ($rel -match 'architecture_tests\.rs$') { continue }
        $production = Get-ProductionPart (Get-Text $rel)
        Add-NeedleViolations $violations 'C3 Profile' $rel $production @('data_present', 'data_available') '使用 bool 作为数据版本能力标记' '改用 crates/workbench/src/role_data.rs 的 DataRevision（见 docs/architecture/profile-domain.md）'
        $wholeText = Get-Text $rel
        Add-NeedleViolations $violations 'C3 Profile' $rel $wholeText @('perf_metrics') '恢复已退役的桥接内性能计数钩子' '缓存命中改用 test_metrics 或 BridgeObservers；见 docs/architecture/profile-domain.md'
    }
    $profileCache = Get-Text 'crates/workbench/src/profile/cache.rs'
    if ($null -ne $profileCache) {
        if (-not $profileCache.Contains('RoleSnapshotCache')) {
            Add-Violation $violations 'C3 Profile' 'crates/workbench/src/profile/cache.rs' 0 '缺少共享 RoleSnapshotCache seam' '保留唯一 RoleSnapshotCache 缓存所有者（见 docs/architecture/profile-domain.md）'
        }
        if ($profileCache.Contains(': bool')) {
            Add-Violation $violations 'C3 Profile' 'crates/workbench/src/profile/cache.rs' 0 '缓存键使用 bool 能力标记' '改用 DataRevision（见 docs/architecture/profile-domain.md）'
        }
        $revisionCount = ([regex]::Matches($profileCache, 'DataRevision')).Count
        if ($revisionCount -lt 4) {
            Add-Violation $violations 'C3 Profile' 'crates/workbench/src/profile/cache.rs' 0 "缓存键 DataRevision 引用仅 $revisionCount 处（至少 4 处）" '所有 data 依赖缓存键显式携带资料包修订；见 docs/architecture/profile-domain.md'
        }
    }
    $analysis = Get-Text 'crates/workbench/src/inventory/analysis.rs'
    if ($null -ne $analysis) {
        if (-not $analysis.Contains('pub(crate) struct ArtifactAnalysis')) {
            Add-Violation $violations 'C3 Profile' 'crates/workbench/src/inventory/analysis.rs' 0 '缺少 ArtifactAnalysis deep module' '保留 ArtifactAnalysis 并显式声明修订依赖（见 docs/architecture/profile-domain.md）'
        }
        if (-not ($analysis.Contains('build_target_revision') -and $analysis.Contains('data_revision') -and $analysis.Contains('DataRevision'))) {
            Add-Violation $violations 'C3 Profile' 'crates/workbench/src/inventory/analysis.rs' 0 'ArtifactAnalysis 缓存键缺少 build_target_revision / data_revision / DataRevision' '补齐 planner 与 data 修订键并添加 miss 断言（见 docs/architecture/profile-domain.md）'
        }
    }
    $roleData = Get-Text 'crates/workbench/src/role_data.rs'
    if ($null -ne $roleData) {
        foreach ($required in @(
                'pub(crate) growth: Signal<u64>', 'pub(crate) planner: Signal<u64>',
                'pub(crate) presets: Signal<u64>', 'pub(crate) data: Signal<DataRevision>',
                'pub(crate) enum DataRevision')) {
            if (-not $roleData.Contains($required)) {
                Add-Violation $violations 'C3 Profile' 'crates/workbench/src/role_data.rs' 0 "RoleDataRevisions 缺少必需声明：$required" '保持 RoleDataRevisions/DataRevision 为唯一修订来源（见 docs/architecture/profile-domain.md）'
            }
        }
    }

    # ------------------------------------------------------------------
    # C4: 原生桥接强类型契约与生成类型
    # ------------------------------------------------------------------
    $typingFix = '把契约改为 #[derive(JsObject)] 类型并经 nsh check 生成；运行 ./scripts/check-native-types.ps1 -Sync；见 docs/architecture/native-bridge-typing.md'
    foreach ($rel in $workbenchRust) {
        if (& $isTestSource $rel) { continue }
        $production = Get-ProductionPart (Get-Text $rel)
        foreach ($hit in @(Get-NativeContractValueViolations $rel $production)) {
            Add-Violation $violations 'C4 强类型' ($hit -split ':', 2)[0] ([int](($hit -split ':', 3)[1])) "原生模块契约方法使用无类型 Value：$((($hit -split ':', 3)[2]))" $typingFix
        }
    }
    foreach ($rel in @(
            'crates/workbench/src/achievements/bridge.rs',
            'crates/workbench/src/encyclopedia/bridge.rs',
            'crates/workbench/src/inventory/bridge.rs',
            'crates/workbench/src/wishes/bridge.rs',
            'crates/workbench/src/profile_bridge.rs',
            'crates/workbench/src/planner/bridge.rs',
            'crates/workbench/src/growth/bridge.rs')) {
        $text = Get-Text $rel
        if ($null -eq $text) { continue }
        $production = Get-ProductionPart $text
        Add-NeedleViolations $violations 'C4 强类型' $rel $production @('serde_json::Value') '已迁移强类型契约的生产桥接重新出现 serde_json::Value' $typingFix
    }
    foreach ($rel in $uiFiles) {
        $name = [IO.Path]::GetFileName($rel)
        if ($name -eq 'bridge.ts') {
            Add-Violation $violations 'C4 强类型' $rel 0 '重新引入浅层 bridge.ts 包装' '删除 ui/**/bridge.ts，直接从 genshin-go/native 导入生成类型与 Native* 模块；见 docs/architecture/native-bridge-typing.md'
        }
    }
    $contractTypes = @(
        'AchievementBrowseResponse', 'AchievementGroupProjection', 'AchievementRowProjection',
        'EncyclopediaDetailResponse', 'EncyclopediaBrowseResponse', 'EncyclopediaStatusResponse',
        'InventoryBrowseResponse', 'InventoryDiffResponse', 'InventoryEnhanceResponse',
        'InventoryArtifactAnalysisResponse', 'WishesSnapshot', 'WishesOverview', 'PoolCard',
        'DetailResponse', 'ProfileSnapshot', 'CharacterDetail', 'RosterCard', 'PresetsSnapshot',
        'PlannerSnapshot', 'PlannerTarget', 'GrowthDashboardResponse', 'GrowthPlansResponse',
        'GrowthPreviewResponse', 'MaterialRow', 'ProfileIconRef'
    )
    foreach ($rel in $uiFiles) {
        if (-not $rel.EndsWith('/types.ts')) { continue }
        $text = Get-Text $rel
        $lines = $text -split "`n"
        for ($i = 0; $i -lt $lines.Count; $i++) {
            foreach ($ty in $contractTypes) {
                if ($lines[$i].Contains("export interface $ty") -or $lines[$i].Contains("export type $ty ")) {
                    Add-Violation $violations 'C4 强类型' $rel ($i + 1) "types.ts 重复声明生成契约类型 $ty" 'import 该类型自 genshin-go/native；见 docs/architecture/native-bridge-typing.md'
                }
            }
        }
    }
    $nativeSnapshot = Read-Utf8Text (Join-Path $root 'types/genshin-go-native.d.ts')
    if ($null -eq $nativeSnapshot) {
        Add-Violation $violations 'C4 强类型' 'types/genshin-go-native.d.ts' 0 '缺少受控生成类型快照' '运行 nsh check 后执行 ./scripts/check-native-types.ps1 -Sync 并提交快照；见 docs/architecture/native-bridge-typing.md'
    } else {
        if (-not $nativeSnapshot.StartsWith('// Generated by nsh from its Rust sources: do not edit.')) {
            Add-Violation $violations 'C4 强类型' 'types/genshin-go-native.d.ts' 0 '受控快照缺少 NSH 生成头' '不要手改快照；运行 nsh check 与 ./scripts/check-native-types.ps1 -Sync；见 docs/architecture/native-bridge-typing.md'
        }
        foreach ($decl in @(
                'export interface NativeProfileModule', 'export interface NativePlannerModule',
                'export interface NativeGrowthModule', 'export interface NativeIconsModule',
                'export interface ProfileSnapshot', 'export interface PlannerSnapshot',
                'export interface GrowthDashboardResponse', 'export type ProfileIconRef')) {
            if (-not $nativeSnapshot.Contains($decl)) {
                Add-Violation $violations 'C4 强类型' 'types/genshin-go-native.d.ts' 0 "受控快照缺少 $decl" '运行 nsh check 刷新 .nsh/types 后执行 ./scripts/check-native-types.ps1 -Sync；见 docs/architecture/native-bridge-typing.md'
            }
        }
    }

    # ------------------------------------------------------------------
    # C5: 死代码与 Inventory 工作区（由 check-dead-code.ps1 执行详细规则）
    # ------------------------------------------------------------------
    if (-not (Test-Path -LiteralPath (Join-Path $root 'scripts/check-dead-code.ps1') -PathType Leaf)) {
        Add-Violation $violations 'C5 死代码' 'scripts/check-dead-code.ps1' 0 '缺少死代码/规模守卫脚本' '恢复 scripts/check-dead-code.ps1 并由 check-static.ps1 调用；见 docs/architecture/inventory-workspace.md'
    }
    $inventoryDoc = Read-Utf8Text (Join-Path $root 'docs/architecture/inventory-workspace.md')
    if ($null -eq $inventoryDoc) {
        Add-Violation $violations 'C5 死代码' 'docs/architecture/inventory-workspace.md' 0 '缺少 Inventory 工作区架构文档' '保留 docs/architecture/inventory-workspace.md 作为 Inventory seam 指针'
    }

    # ------------------------------------------------------------------
    # C6: 圣遗物快照模型与 local_db 分层
    # ------------------------------------------------------------------
    $artifactFix = '见 docs/architecture/artifact-model.md；快照解码只留 inventory/snapshot.rs，SQL 仅在各领域 store 的 ReadTx'
    $localDb = Get-Text 'crates/core/src/local_db.rs'
    if ($null -eq $localDb) {
        Add-Violation $violations 'C6 圣遗物/local_db' 'crates/core/src/local_db.rs' 0 '缺少 local_db 通用存储 module' $artifactFix
    } else {
        Add-NeedleViolations $violations 'C6 圣遗物/local_db' 'crates/core/src/local_db.rs' $localDb ($bridgeSqlForbidden + $forbiddenTables + @('serde_json')) 'local_db.rs 出现业务 SQL、JSON 解析或领域表名' $artifactFix
    }
    $crateSources = [Collections.Generic.List[string]]::new()
    foreach ($rel in $fileMap.Keys) {
        if ($rel -notmatch '^crates/(core|workbench|artifact-engine|genshin-data|proxy-protocol)/src/.*\.rs$') { continue }
        if ($rel -match '(^|/)architecture_tests\.rs$') { continue }
        $crateSources.Add($rel)
    }
    $snapshotRel = 'crates/core/src/inventory/snapshot.rs'
    $snapshotOwners = [Collections.Generic.List[string]]::new()
    $legacyArtifactSeams = @(
        'json_each(artifacts_json)', 'json_extract(value', 'fn decode_snapshot_artifacts',
        'fn decode_inventory_artifacts', 'fn artifact_initial_substats', 'fn equipped_artifacts',
        'fn equipped_weapons', 'artifact_levels'
    )
    foreach ($rel in $crateSources) {
        $text = Get-Text $rel
        if ($text.Contains('无法读取已保存的圣遗物快照')) { $snapshotOwners.Add($rel) }
        Add-NeedleViolations $violations 'C6 圣遗物/local_db' $rel $text $legacyArtifactSeams '残留旧圣遗物 seam 或影子字段' $artifactFix
        if ($rel -eq 'crates/core/src/inventory.rs') {
            Add-NeedleViolations $violations 'C6 圣遗物/local_db' $rel $text @(
                'pub struct ArtifactEntry', 'pub struct EquippedArtifact',
                'pub struct ArtifactSubstat', 'pub struct EquippedArtifacts'
            ) 'inventory.rs 重新定义影子圣遗物模型' '统一使用 inventory::snapshot::ArtifactSnapshotEntry；见 docs/architecture/artifact-model.md'
        }
    }
    if ($snapshotOwners.Count -ne 1 -or $snapshotOwners[0] -ne $snapshotRel) {
        Add-Violation $violations 'C6 圣遗物/local_db' $snapshotRel 0 "artifacts_json 错误文案必须只存在于 $snapshotRel（实际：$($snapshotOwners -join ', ')）" $artifactFix
    }
    $snapshot = Get-Text $snapshotRel
    if ($null -eq $snapshot) {
        Add-Violation $violations 'C6 圣遗物/local_db' $snapshotRel 0 '缺少唯一圣遗物快照 seam' $artifactFix
    } else {
        $parseCount = ([regex]::Matches($snapshot, 'serde_json::from_str')).Count
        if ($parseCount -ne 1) {
            Add-Violation $violations 'C6 圣遗物/local_db' $snapshotRel 0 "references/from_str 数量 $parseCount 应恰好为 1" $artifactFix
        }
        foreach ($required in @('pub struct ArtifactSnapshotEntry', 'pub fn decode_artifacts_json')) {
            if (-not $snapshot.Contains($required)) {
                Add-Violation $violations 'C6 圣遗物/local_db' $snapshotRel 0 "快照 seam 缺少 $required" $artifactFix
            }
        }
    }
    $projection = Get-Text 'crates/workbench/src/profile/projection.rs'
    if ($null -ne $projection) {
        $statsStart = $projection.IndexOf('fn static_stats_json(')
        if ($statsStart -lt 0) {
            Add-Violation $violations 'C6 圣遗物/local_db' 'crates/workbench/src/profile/projection.rs' 0 '缺少 static_stats_json 投影函数' $artifactFix
        } else {
            $end = [Math]::Min($statsStart + 180, $projection.Length)
            $signature = $projection.Substring($statsStart, $end - $statsStart)
            if (-not $signature.Contains('artifacts: &[ArtifactSnapshotEntry]')) {
                Add-Violation $violations 'C6 圣遗物/local_db' 'crates/workbench/src/profile/projection.rs' 0 'static_stats_json 必须消费类型化 ArtifactSnapshotEntry 切片' $artifactFix
            }
        }
        Add-NeedleViolations $violations 'C6 圣遗物/local_db' 'crates/workbench/src/profile/projection.rs' $projection @('artifacts.get("slots")') '投影层重新反解 artifacts_json' $artifactFix
    }
    $profileProjectionBridge = Get-Text 'crates/workbench/src/profile_bridge.rs'
    if ($null -ne $profileProjectionBridge) {
        Add-NeedleViolations $violations 'C6 圣遗物/local_db' 'crates/workbench/src/profile_bridge.rs' $profileProjectionBridge @('artifacts.get("slots")') '桥接层重新反解 artifacts_json' $artifactFix
    }
    $evaluation = Get-Text 'crates/artifact-engine/src/evaluation.rs'
    if ($null -ne $evaluation) {
        foreach ($required in @('pub rarity: Option<u8>', 'pub level: Option<u8>')) {
            if (-not $evaluation.Contains($required)) {
                Add-Violation $violations 'C6 圣遗物/local_db' 'crates/artifact-engine/src/evaluation.rs' 0 "SlotCompletion 缺少 $required" $artifactFix
            }
        }
    }
    $labelSourceRel = 'crates/genshin-data/src/keys.rs'
    $labelSource = Get-Text $labelSourceRel
    $labels = @(
        '生之花', '死之羽', '时之沙', '空之杯', '理之冠',
        '生命值', '生命值百分比', '攻击力', '攻击力百分比', '防御力', '防御力百分比',
        '元素精通', '元素充能效率', '暴击率', '暴击伤害', '治疗加成', '物理伤害加成',
        '风元素伤害加成', '岩元素伤害加成', '雷元素伤害加成', '水元素伤害加成',
        '火元素伤害加成', '冰元素伤害加成', '草元素伤害加成'
    )
    foreach ($rel in $crateSources) {
        if ($rel -eq $labelSourceRel) { continue }
        $text = Get-Text $rel
        foreach ($label in $labels) {
            $arm = "=> `"$label`""
            if ($text.Contains($arm)) {
                Add-Violation $violations 'C6 圣遗物/local_db' $rel 0 "重复中文部位/词条标签映射 $arm" '只在 crates/genshin-data/src/keys.rs 维护唯一标签来源；见 docs/architecture/artifact-model.md'
            }
        }
    }
    if ($null -eq $labelSource) {
        Add-Violation $violations 'C6 圣遗物/local_db' $labelSourceRel 0 '缺少唯一中文标签来源' $artifactFix
    } else {
        foreach ($label in $labels) {
            if (-not $labelSource.Contains("`"$label`"")) {
                Add-Violation $violations 'C6 圣遗物/local_db' $labelSourceRel 0 "标签来源缺少 $label" $artifactFix
            }
        }
    }

    # ------------------------------------------------------------------
    # C7: 生产/测试隔离（ADR-0005）
    # ------------------------------------------------------------------
    $isolationFix = '见 docs/adr/ADR-0005-production-test-isolation.md 与 docs/agents/testing-seams.md；夹具只留在 tests/.fixture 与 feature = "fixture" 后'
    $adr0005 = Read-Utf8Text (Join-Path $root 'docs/adr/ADR-0005-production-test-isolation.md')
    if ($null -eq $adr0005) {
        Add-Violation $violations 'C7 隔离' 'docs/adr/ADR-0005-production-test-isolation.md' 0 '缺少生产测试隔离 ADR' $isolationFix
    } elseif (-not ($adr0005.Contains('daily_note_fixture_images') -and $adr0005.Contains('BridgeObservers'))) {
        Add-Violation $violations 'C7 隔离' 'docs/adr/ADR-0005-production-test-isolation.md' 0 'ADR-0005 缺少夹具资源或观察者 seam 指针' $isolationFix
    }
    $testingSeams = Read-Utf8Text (Join-Path $root 'docs/agents/testing-seams.md')
    if ($null -eq $testingSeams) {
        Add-Violation $violations 'C7 隔离' 'docs/agents/testing-seams.md' 0 '缺少测试分层文档' $isolationFix
    } elseif (-not ($testingSeams.Contains('ADR-0005') -and $testingSeams.Contains('WorkbenchDriver') -and $testingSeams.Contains('.windows'))) {
        Add-Violation $violations 'C7 隔离' 'docs/agents/testing-seams.md' 0 'testing-seams.md 缺少 ADR-0005 / WorkbenchDriver / .windows 指针' $isolationFix
    }
    $libRs = Get-Text 'crates/workbench/src/lib.rs'
    if ($null -eq $libRs) {
        Add-Violation $violations 'C7 隔离' 'crates/workbench/src/lib.rs' 0 '缺少 workbench lib 入口' $isolationFix
    } else {
        if (-not $libRs.Contains("#[cfg(any(test, feature = `"fixture`"))]`npub mod daily_note_fixture_images;")) {
            Add-Violation $violations 'C7 隔离' 'crates/workbench/src/lib.rs' 0 'daily_note_fixture_images 必须位于 cfg(any(test, feature = "fixture")) 之后' $isolationFix
        }
        if (-not $libRs.Contains("#[cfg(feature = `"fixture`")]`nmod bridge_observers;")) {
            Add-Violation $violations 'C7 隔离' 'crates/workbench/src/lib.rs' 0 'bridge_observers 必须只在 feature = "fixture" 下编译' $isolationFix
        }
        if (-not $libRs.Contains("#[cfg(all(any(test, feature = `"fixture`"), target_os = `"windows`"))]`npub mod profile_fixture_seed;")) {
            Add-Violation $violations 'C7 隔离' 'crates/workbench/src/lib.rs' 0 'profile_fixture_seed 必须只在 test/fixture + Windows 下编译' $isolationFix
        }
    }
    foreach ($rel in $crateSources) {
        if ($rel -match '^crates/workbench/src/fixture/' -or
            $rel -match '^crates/workbench/src/(daily_note_fixture_images|profile_fixture_seed|bridge_observers)\.rs$' -or
            (& $isTestSource $rel)) { continue }
        $production = Get-ProductionPart (Get-Text $rel)
        Add-NeedleViolations $violations 'C7 隔离' $rel $production @(
            'crate::fixture::', 'crate::daily_note_fixture_images', 'iVBORw0KGgo', 'data:image/png;base64,'
        ) '生产路径回渗 fixture 引用或夹具 Base64 资源' $isolationFix
    }
    $workbenchManifest = Read-Utf8Text (Join-Path $root 'crates/workbench/Cargo.toml')
    if ($null -eq $workbenchManifest) {
        Add-Violation $violations 'C7 隔离' 'crates/workbench/Cargo.toml' 0 '缺少 workbench 清单' $isolationFix
    } else {
        if (-not $workbenchManifest.Contains("name = `"seed_ui_fixture`"`nrequired-features = [`"fixture`"]")) {
            Add-Violation $violations 'C7 隔离' 'crates/workbench/Cargo.toml' 0 'seed_ui_fixture 示例必须 required-features = ["fixture"]' $isolationFix
        }
        if ($workbenchManifest -match '(?m)^\s*default\s*=\s*\[[^\]]*fixture') {
            Add-Violation $violations 'C7 隔离' 'crates/workbench/Cargo.toml' 0 '默认 feature 不得启用 fixture' $isolationFix
        }
    }
    $desktopManifest = Read-Utf8Text (Join-Path $root 'apps/desktop/Cargo.toml')
    if ($null -ne $desktopManifest -and ($desktopManifest -match 'genshin-go-workbench[^\r\n]*fixture' -or $desktopManifest -match '(?m)^\s*default\s*=\s*\[[^\]]*fixture')) {
        Add-Violation $violations 'C7 隔离' 'apps/desktop/Cargo.toml' 0 '桌面生产清单不得启用 fixture feature' $isolationFix
    }
    $coreManifest = Read-Utf8Text (Join-Path $root 'crates/core/Cargo.toml')
    if ($null -ne $coreManifest -and $coreManifest -match '(?m)^\s*default\s*=\s*\[[^\]]*fixture') {
        Add-Violation $violations 'C7 隔离' 'crates/core/Cargo.toml' 0 'crates/core 默认 feature 不得启用 fixture' $isolationFix
    }
    $fixtureManifest = Read-Utf8Text (Join-Path $root 'tests/.fixture/Cargo.toml')
    if ($null -eq $fixtureManifest -or $fixtureManifest -notmatch 'genshin-go-workbench[^\r\n]*features\s*=\s*\[[^\]]*"fixture"') {
        Add-Violation $violations 'C7 隔离' 'tests/.fixture/Cargo.toml' 0 '隔离夹具必须显式启用 genshin-go-workbench 的 fixture feature' $isolationFix
    }
    $rootManifest = Read-Utf8Text (Join-Path $root 'Cargo.toml')
    if ($null -ne $rootManifest -and $rootManifest -notmatch 'exclude\s*=\s*\[[^\]]*"tests/\.fixture"') {
        Add-Violation $violations 'C7 隔离' 'Cargo.toml' 0 '根 workspace 必须 exclude tests/.fixture' $isolationFix
    }
    $fixtureModule = Get-Text 'crates/workbench/src/fixture/mod.rs'
    if ($null -ne $fixtureModule) {
        Add-NeedleViolations $violations 'C7 隔离' 'crates/workbench/src/fixture/mod.rs' $fixtureModule @('cache_dir.join("index.json")') '夹具手写 ImageCache 私有索引' '改用 ImageCache::seed_fixture_images / preload_for_fixture；见 ADR-0005'
    }
    $seedExample = Read-Utf8Text (Join-Path $root 'crates/workbench/examples/seed_ui_fixture.rs')
    if ($null -ne $seedExample -and $seedExample.Contains('index.json')) {
        Add-Violation $violations 'C7 隔离' 'crates/workbench/examples/seed_ui_fixture.rs' 0 '示例手写 ImageCache index.json' '改用 ImageCache::seed_fixture_images / preload_for_fixture；见 docs/adr/ADR-0005-production-test-isolation.md'
    }

    # ------------------------------------------------------------------
    # C8: 米游社 game_record 共享 RecordClient
    # ------------------------------------------------------------------
    $miyousheFix = '复用 crates/core/src/miyoushe/record_client.rs 的 RecordClient 与实例级指纹缓存；见 docs/architecture/miyoushe-record-client.md'
    $miyousheModules = @($coreRust | Where-Object { $_ -match '^crates/core/src/miyoushe/[^/]+\.rs$' })
    $recordEndpoints = 0
    foreach ($rel in $miyousheModules) {
        $file = [IO.Path]::GetFileName($rel)
        if ($file -eq 'record_client.rs' -or $file -eq 'mod.rs' -or $file -eq 'test_transport.rs') { continue }
        $text = Get-Text $rel
        Add-NeedleViolations $violations 'C8 米游社' $rel $text @('OnceLock') 'game_record 子模块新增进程级 OnceLock 缓存' '改用注入的 RecordClient 实例级 Arc<Mutex<HashMap<..>>> 缓存；见 docs/architecture/miyoushe-record-client.md'
        $isRecordEndpoint = $file -eq 'daily_note.rs' -or $file -eq 'game_record.rs' -or $file -eq 'community_sign_in.rs' -or $text.Contains('/game_record/')
        if (-not $isRecordEndpoint) { continue }
        $recordEndpoints++
        Add-NeedleViolations $violations 'C8 米游社' $rel $text @(
            'APP_VERSION', 'USER_AGENT', 'x-rpc-app_version', 'x-rpc-tool_verison',
            'x-rpc-client_type', 'x-rpc-verify_key', 'miHoYoBBS', '2.102.1', '2.106.2',
            '2.71.1', 'okhttp/4.9.3', 'HOST'
        ) 'game_record/社区签到端点重复定义版本/请求头常量' $miyousheFix
    }
    if ($recordEndpoints -lt 3) {
        Add-Violation $violations 'C8 米游社' 'crates/core/src/miyoushe' 0 "仅发现 $recordEndpoints 个共享指纹端点（应至少含 daily_note.rs、game_record.rs 与 community_sign_in.rs）" $miyousheFix
    }

    # ------------------------------------------------------------------
    # 架构总览 / AI agent 导航指针（链接可达 + 最小关键指针 + ADR 编号唯一）
    # ------------------------------------------------------------------
    foreach ($indexViolation in @(Get-ArchitectureIndexViolations -Root $root)) {
        $violations.Add($indexViolation)
    }
    foreach ($guideViolation in @(Get-AgentGuideViolations -Root $root)) {
        $violations.Add($guideViolation)
    }
    foreach ($authorityViolation in @(Get-UiAuthorityViolations -Root $root)) {
        $violations.Add($authorityViolation)
    }
    $adrDir = Join-Path $root 'docs/adr'
    if (Test-Path -LiteralPath $adrDir -PathType Container) {
        $adrNames = @(Get-ChildItem -LiteralPath $adrDir -File -Filter '*.md' | ForEach-Object { $_.Name })
        foreach ($duplicate in @(Get-DuplicateAdrNumbers -FileNames $adrNames)) {
            Add-Violation $violations '总览' 'docs/adr' 0 "ADR 编号重复（$duplicate）" '保持每个 ADR 编号全局唯一；新 ADR 取下一个未占用四位数并沿用 0016-... 或 ADR-XXXX-... 命名'
        }
    }

    return $violations
}

if ($SelfTest) {
    $temp = Join-Path ([IO.Path]::GetTempPath()) ('genshin-go-arch-selftest-' + [guid]::NewGuid().ToString('N'))
    try {
        $dirs = @(
            'crates/workbench/src/profile',
            'crates/workbench/src/inventory',
            'crates/workbench/src/planner',
            'crates/workbench/src/growth',
            'crates/core/src/miyoushe',
            'crates/core/src/inventory',
            'crates/genshin-data/src',
            'crates/artifact-engine/src',
            'ui/profile',
            'ui/shell'
        )
        foreach ($dir in $dirs) { New-Item -ItemType Directory -Force -Path (Join-Path $temp $dir) | Out-Null }
        Set-Content -LiteralPath (Join-Path $temp 'crates/workbench/src/profile_bridge.rs') -Encoding UTF8 -Value @'
// dirty selftest fixture: >1900 lines and forbidden profile rules
impl NativeProfile {
    pub(crate) fn planner_bad() {}
    pub(crate) fn growth_bad() {}
}
const DATA_PRESENT: &str = "data_present";
const SQL: &str = "SELECT * FROM artifact_presets";
'@
        $pad = ("// pad`n" * 1900)
        Add-Content -LiteralPath (Join-Path $temp 'crates/workbench/src/profile_bridge.rs') -Encoding UTF8 -Value $pad
        Set-Content -LiteralPath (Join-Path $temp 'crates/core/src/miyoushe/daily_note.rs') -Encoding UTF8 -Value @'
const APP_VERSION: &str = "2.102.1";
static CACHE: OnceLock<String> = OnceLock::new();
'@
        Set-Content -LiteralPath (Join-Path $temp 'crates/core/src/miyoushe/game_record.rs') -Encoding UTF8 -Value 'const PATH: &str = "/game_record/";'
        Set-Content -LiteralPath (Join-Path $temp 'crates/core/src/miyoushe/community_sign_in.rs') -Encoding UTF8 -Value @'
const DUPLICATE_HEADER: &str = "x-rpc-app_version";
const OLD_UA: &str = "okhttp/4.9.3";
'@
        Set-Content -LiteralPath (Join-Path $temp 'crates/core/src/local_db.rs') -Encoding UTF8 -Value 'const SQL: &str = "SELECT * FROM uid_spaces";'
        Set-Content -LiteralPath (Join-Path $temp 'ui/profile/parts.tsx') -Encoding UTF8 -Value 'const iconPathCache = new Map<string, string | null>(); const x = NativeProfile.icon();'
        Set-Content -LiteralPath (Join-Path $temp 'ui/shell/uid.ts') -Encoding UTF8 -Value 'export {};'
        Set-Content -LiteralPath (Join-Path $temp 'crates/workbench/src/reactive_guard.rs') -Encoding UTF8 -Value 'struct ListenerSlot; fn bump() { rev.fetch_add(1); }'
        $hits = @(Get-ArchitectureViolations $temp)
        $joined = ($hits -join "`n")
        $expected = @(
            'profile_bridge.rs', '行数', 'data_present', 'SELECT', 'APP_VERSION', 'OnceLock',
            'community_sign_in.rs', 'x-rpc-app_version', 'okhttp/4.9.3',
            'local_db.rs', 'iconPathCache', 'uid.ts', 'ListenerSlot'
        )
        foreach ($needle in $expected) {
            if (-not $joined.Contains($needle)) {
                throw "架构护栏自测失败：脏样例未命中 $needle"
            }
        }
        $nativeDirty = @(Get-NativeContractValueViolations 'x.rs' "#[module]`nimpl Bad {`n    pub fn project(&self) -> Value {`n    }`n}`n")
        if ($nativeDirty.Count -ne 1) { throw "架构护栏自测失败：Value 契约方法未命中（实际 $($nativeDirty.Count)）" }
        $nativeClean = @(Get-NativeContractValueViolations 'x.rs' "#[module]`nimpl Good {`n    pub fn project(&self) -> String { String::new() }`n}`n")
        if ($nativeClean.Count -ne 0) { throw '架构护栏自测失败：干净契约方法被误报' }
        if ((Get-ImplMethodCount "impl NativeProfile {`n    pub(crate) fn a() {}`n    pub fn b() {}`n}`n" 'impl NativeProfile {') -ne 2) {
            throw '架构护栏自测失败：impl 方法计数错误'
        }
        $docRoot = Join-Path $temp 'doc-guide'
        $requiredDocs = @(
            'docs/architecture/icon-pipeline.md', 'docs/architecture/reactive-bridge.md',
            'docs/architecture/profile-domain.md', 'docs/architecture/native-bridge-typing.md',
            'docs/architecture/artifact-model.md', 'docs/architecture/miyoushe-record-client.md',
            'docs/architecture/inventory-workspace.md', 'docs/architecture/seams.md',
            'docs/adr/ADR-0005-production-test-isolation.md', 'docs/adr/0008-role-data-notifications.md',
            'docs/agents/testing-seams.md', 'docs/agents/seam-review-checklist.md')
        foreach ($doc in $requiredDocs) {
            $full = Join-Path $docRoot $doc
            New-Item -ItemType Directory -Force -Path (Split-Path -Parent $full) | Out-Null
            Set-Content -LiteralPath $full -Encoding UTF8 -Value '# stub'
        }
        $indexDir = Join-Path $docRoot 'docs/architecture'
        $indexLines = @('# 架构索引', '', '## 按触发关键词进入', '')
        foreach ($doc in $requiredDocs) {
            $rel = [IO.Path]::GetRelativePath($indexDir, (Join-Path $docRoot $doc)).Replace('\', '/')
            $indexLines += "- [$doc]($rel)"
        }
        $indexLines += @('', '## C1–C9 收口矩阵', '')
        for ($c = 1; $c -le 9; $c++) {
            $indexLines += "| C$c | #$c | 主题 | 文档 | 护栏 |"
        }
        $indexLines += @('', '脚本：`check-architecture.ps1` `check-seams.ps1` `check-dead-code.ps1` `check-native-types.ps1`')
        $indexPath = Join-Path $indexDir 'README.md'
        Set-Content -LiteralPath $indexPath -Encoding UTF8 -Value ($indexLines -join "`n")
        $agentsClean = @(
            '# 协作指引',
            'docs/architecture/README.md CODING_STANDARDS.md DESIGN.md GLOSSARY.md docs/adr/ docs/dev-isolation.md docs/agents/issue-tracker.md docs/agents/testing-seams.md .agents/skills/',
            '[指南](docs/architecture/README.md)'
        ) -join "`n"
        Set-Content -LiteralPath (Join-Path $docRoot 'AGENTS.md') -Encoding UTF8 -Value $agentsClean
        New-Item -ItemType Directory -Force -Path (Join-Path $docRoot '.agents/skills') | Out-Null
        Set-Content -LiteralPath (Join-Path $docRoot '.agents/skills/README.md') -Encoding UTF8 -Value 'docs/architecture/README.md'
        $docClean = @(Get-ArchitectureIndexViolations -Root $docRoot) + @(Get-AgentGuideViolations -Root $docRoot)
        if ($docClean.Count -ne 0) {
            throw "架构护栏自测失败：索引/AGENTS 合规样例被误报（$($docClean -join '; ')）"
        }

        $missingLinkIndex = @($indexLines | Where-Object { $_ -notmatch 'icon-pipeline\.md' }) -join "`n"
        Set-Content -LiteralPath $indexPath -Encoding UTF8 -Value $missingLinkIndex
        $missingLinkHits = @(Get-ArchitectureIndexViolations -Root $docRoot) -join "`n"
        if (-not $missingLinkHits.Contains('索引缺少权威文档链接：docs/architecture/icon-pipeline.md')) {
            throw '架构护栏自测失败：缺索引链接未命中'
        }
        Set-Content -LiteralPath $indexPath -Encoding UTF8 -Value (($indexLines -join "`n") + "`n[坏链](missing-doc.md)`n")
        $brokenLinkHits = @(Get-ArchitectureIndexViolations -Root $docRoot) -join "`n"
        if (-not $brokenLinkHits.Contains('索引链接不可达：missing-doc.md')) {
            throw '架构护栏自测失败：索引断链未命中'
        }
        $missingC9Index = @($indexLines | Where-Object { $_ -notmatch '^\| C9 \|' }) -join "`n"
        Set-Content -LiteralPath $indexPath -Encoding UTF8 -Value $missingC9Index
        $missingC9Hits = @(Get-ArchitectureIndexViolations -Root $docRoot) -join "`n"
        if (-not $missingC9Hits.Contains('索引缺少 C9 收口行')) {
            throw '架构护栏自测失败：缺 C9 索引行未命中'
        }
        Set-Content -LiteralPath $indexPath -Encoding UTF8 -Value ($indexLines -join "`n")
        $removedDoc = Join-Path $docRoot 'docs/architecture/seams.md'
        Remove-Item -LiteralPath $removedDoc -Force
        $missingDocHits = @(Get-ArchitectureIndexViolations -Root $docRoot) -join "`n"
        if (-not $missingDocHits.Contains('缺少架构/协作权威文档')) {
            throw '架构护栏自测失败：缺权威文档未命中'
        }
        Set-Content -LiteralPath $removedDoc -Encoding UTF8 -Value '# stub'

        $agentsPath = Join-Path $docRoot 'AGENTS.md'
        Set-Content -LiteralPath $agentsPath -Encoding UTF8 -Value ($agentsClean.Replace('GLOSSARY.md ', ''))
        $missingKeywordHits = @(Get-AgentGuideViolations -Root $docRoot) -join "`n"
        if (-not $missingKeywordHits.Contains('缺少关键指针：GLOSSARY.md')) {
            throw '架构护栏自测失败：AGENTS 缺关键指针未命中'
        }
        Set-Content -LiteralPath $agentsPath -Encoding UTF8 -Value ($agentsClean + "`n[坏链](missing-agents-doc.md)")
        $agentsBrokenHits = @(Get-AgentGuideViolations -Root $docRoot) -join "`n"
        if (-not $agentsBrokenHits.Contains('AGENTS.md 链接不可达：missing-agents-doc.md')) {
            throw '架构护栏自测失败：AGENTS 断链未命中'
        }
        Set-Content -LiteralPath $agentsPath -Encoding UTF8 -Value (("line`n" * 81) + $agentsClean)
        $agentsLongHits = @(Get-AgentGuideViolations -Root $docRoot) -join "`n"
        if (-not $agentsLongHits.Contains('超过 80 行')) {
            throw '架构护栏自测失败：AGENTS 超行数未命中'
        }
        Set-Content -LiteralPath $agentsPath -Encoding UTF8 -Value ($agentsClean + "`n" + ('x' * 4200))
        $agentsBytesHits = @(Get-AgentGuideViolations -Root $docRoot) -join "`n"
        if (-not $agentsBytesHits.Contains('超过 4096 字节上限')) {
            throw '架构护栏自测失败：AGENTS 超字节上限未命中'
        }
        Set-Content -LiteralPath $agentsPath -Encoding UTF8 -Value $agentsClean

        $removedProcessPath = Join-Path $docRoot 'docs/agents/parallel-development-playbook.md'
        New-Item -ItemType Directory -Force -Path (Split-Path -Parent $removedProcessPath) | Out-Null
        Set-Content -LiteralPath $removedProcessPath -Encoding UTF8 -Value '# restored'
        $removedProcessHits = @(Get-AgentGuideViolations -Root $docRoot) -join "`n"
        if (-not $removedProcessHits.Contains('已按 #354 盲测删除的过程 prose 不应恢复')) {
            throw '架构护栏自测失败：#354 已删除过程 prose 恢复未命中'
        }
        Remove-Item -LiteralPath $removedProcessPath -Force

        $uiRoot = Join-Path $temp 'ui-authority'
        $uiRequired = @(
            '.agents/skills/README.md',
            '.agents/skills/genshin-go-ui-rules/SKILL.md',
            '.agents/skills/nsh-design-guides/SKILL.md',
            '.agents/skills/nsh-design-guides/references/motion-gate.md',
            '.agents/skills/nsh-design-guides/references/checklists.md',
            'docs/design/README.md'
        )
        foreach ($doc in $uiRequired) {
            $full = Join-Path $uiRoot $doc
            New-Item -ItemType Directory -Force -Path (Split-Path -Parent $full) | Out-Null
            Set-Content -LiteralPath $full -Encoding UTF8 -Value '# stub'
        }
        Set-Content -LiteralPath (Join-Path $uiRoot 'AGENTS.md') -Encoding UTF8 -Value '# agents'
        Set-Content -LiteralPath (Join-Path $uiRoot 'README.md') -Encoding UTF8 -Value '# readme'
        $archDir = Join-Path $uiRoot 'docs/architecture'
        New-Item -ItemType Directory -Force -Path $archDir | Out-Null
        Set-Content -LiteralPath (Join-Path $archDir 'README.md') -Encoding UTF8 -Value '# arch'
        $designClean = @(
            '# DESIGN',
            '## 权威来源与冲突仲裁',
            '本仓库 UI/UX 权威顺序只在本节定义。',
            '1. owner 最新拍板',
            '2. DESIGN.md ui/design/tokens.ts GLOSSARY.md',
            '3. nsh-design-guides references/motion-gate.md'
        ) -join "`n"
        Set-Content -LiteralPath (Join-Path $uiRoot 'DESIGN.md') -Encoding UTF8 -Value $designClean
        $uiClean = @(Get-UiAuthorityViolations -Root $uiRoot)
        if ($uiClean.Count -ne 0) {
            throw "架构护栏自测失败：UI 权威单一来源合规样例被误报（$($uiClean -join '; ')）"
        }

        $uiFlowPath = Join-Path $uiRoot 'docs/design/README.md'
        Set-Content -LiteralPath $uiFlowPath -Encoding UTF8 -Value "# stub`n## 权威顺序`nowner 最新拍板 -> DESIGN.md"
        $uiSecondHits = @(Get-UiAuthorityViolations -Root $uiRoot) -join "`n"
        if (-not $uiSecondHits.Contains('出现第二处权威顺序/分工定义标题') -or -not $uiSecondHits.Contains('出现与单一权威/单一流程入口冲突的声明或旧入口：owner 最新拍板')) {
            throw '架构护栏自测失败：第二套权威声明未命中'
        }
        Set-Content -LiteralPath $uiFlowPath -Encoding UTF8 -Value '# stub'

        $oldUiDir = Join-Path $uiRoot '.agents/skills/uiux-html-preview'
        New-Item -ItemType Directory -Force -Path $oldUiDir | Out-Null
        Set-Content -LiteralPath (Join-Path $oldUiDir 'SKILL.md') -Encoding UTF8 -Value '# old'
        $uiOldHits = @(Get-UiAuthorityViolations -Root $uiRoot) -join "`n"
        if (-not $uiOldHits.Contains('旧设计 skill 目录不应恢复：uiux-html-preview')) {
            throw '架构护栏自测失败：旧设计 skill 目录未命中'
        }
        Remove-Item -LiteralPath $oldUiDir -Recurse -Force

        $uiRemovedFlow = Join-Path $uiRoot '.agents/skills/ui-design-workflow/SKILL.md'
        New-Item -ItemType Directory -Force -Path (Split-Path -Parent $uiRemovedFlow) | Out-Null
        Set-Content -LiteralPath $uiRemovedFlow -Encoding UTF8 -Value '# restored'
        $uiRemovedFlowHits = @(Get-UiAuthorityViolations -Root $uiRoot) -join "`n"
        if (-not $uiRemovedFlowHits.Contains('已按 #354 盲测删除的 UI 流程 skill 不应恢复')) {
            throw '架构护栏自测失败：#354 已删除 UI 流程 skill 恢复未命中'
        }
        Remove-Item -LiteralPath (Join-Path $uiRoot '.agents/skills/ui-design-workflow') -Recurse -Force

        foreach ($removedVendored in @(
                @{ Rel = '.agents/skills/rust-skills/SKILL.md'; Cleanup = '.agents/skills/rust-skills' },
                @{ Rel = '.agents/skills/nsh/references/rust.md'; Cleanup = '.agents/skills/nsh/references' },
                @{ Rel = '.agents/skills/nsh-design-guides/references/design-guides.md'; Cleanup = '.agents/skills/nsh-design-guides/references/design-guides.md' }
            )) {
            $vendoredPath = Join-Path $uiRoot $removedVendored.Rel
            New-Item -ItemType Directory -Force -Path (Split-Path -Parent $vendoredPath) | Out-Null
            Set-Content -LiteralPath $vendoredPath -Encoding UTF8 -Value '# vendored'
            $vendoredHits = @(Get-UiAuthorityViolations -Root $uiRoot) -join "`n"
            if (-not $vendoredHits.Contains('已按 #352 删除的上游 vendored 文本块不应恢复')) {
                throw "架构护栏自测失败：已删除 vendored 文本块恢复未命中（$($removedVendored.Rel)）"
            }
            Remove-Item -LiteralPath (Join-Path $uiRoot $removedVendored.Cleanup) -Recurse -Force
        }

        $uiChecklistPath = Join-Path $uiRoot '.agents/skills/nsh-design-guides/references/checklists.md'
        Remove-Item -LiteralPath $uiChecklistPath -Force
        $uiChecklistHits = @(Get-UiAuthorityViolations -Root $uiRoot) -join "`n"
        if (-not $uiChecklistHits.Contains('缺少必需的 UI 规范/流程/归档文档')) {
            throw '架构护栏自测失败：缺验收 checklist 文档未命中'
        }
        Set-Content -LiteralPath $uiChecklistPath -Encoding UTF8 -Value '# stub'

        $uiMotionPath = Join-Path $uiRoot '.agents/skills/nsh-design-guides/references/motion-gate.md'
        Remove-Item -LiteralPath $uiMotionPath -Force
        $uiMissingDocHits = @(Get-UiAuthorityViolations -Root $uiRoot) -join "`n"
        if (-not $uiMissingDocHits.Contains('缺少必需的 UI 规范/流程/归档文档')) {
            throw '架构护栏自测失败：缺 UI 规范/流程文档未命中'
        }
        Set-Content -LiteralPath $uiMotionPath -Encoding UTF8 -Value '# stub'

        Set-Content -LiteralPath (Join-Path $uiRoot 'DESIGN.md') -Encoding UTF8 -Value '# DESIGN only'
        $uiMissingCanonicalHits = @(Get-UiAuthorityViolations -Root $uiRoot) -join "`n"
        if (-not $uiMissingCanonicalHits.Contains('缺少单一权威顺序要素')) {
            throw '架构护栏自测失败：DESIGN 缺失单一权威顺序定义未命中'
        }

        $adrDuplicate = @(Get-DuplicateAdrNumbers -FileNames @('0005-a.md', 'ADR-0005-b.md', '0016-c.md'))
        if ($adrDuplicate.Count -ne 1 -or -not $adrDuplicate[0].StartsWith('0005:')) {
            throw "架构护栏自测失败：重复 ADR 编号未命中（实际 $($adrDuplicate -join '; ')）"
        }
        $adrUnique = @(Get-DuplicateAdrNumbers -FileNames @('0001-a.md', 'ADR-0005-b.md', '0016-local-db-and-adapter-seams.md'))
        if ($adrUnique.Count -ne 0) {
            throw '架构护栏自测失败：唯一 ADR 编号被误报'
        }
        Write-Host '架构护栏离线自测通过（C1-C8 规则、索引链接/最小指针、UI 单一权威与流程入口、ADR 编号唯一性与 helper 正反用例）'
        exit 0
    } finally {
        if (Test-Path -LiteralPath $temp) { Remove-Item -LiteralPath $temp -Recurse -Force }
    }
}

if ([string]::IsNullOrWhiteSpace($Root)) {
    $Root = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..'))
}
$violations = Get-ArchitectureViolations -Root $Root
if ($violations.Count -gt 0) {
    $violations | ForEach-Object { Write-Host $_ }
    throw "检测到 $($violations.Count) 处架构护栏违规（C1-C8 与文档索引/AGENTS 指针）；先读 docs/architecture/README.md 与对应架构文档，按报错中的修复指引修改后重跑 ./scripts/check-static.ps1（规则可用 -SelfTest 离线验证）"
}
Write-Host '架构护栏检查通过（C1-C8：图标/响应式/Profile/强类型/死代码/圣遗物/隔离/米游社）'
