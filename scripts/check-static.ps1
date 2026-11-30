#requires -Version 7.2
$ErrorActionPreference = 'Stop'

# Keep Chinese check output readable in Windows terminals.
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)

Push-Location (Join-Path $PSScriptRoot '..')
try {
    Write-Host 'Rust 格式检查'
    cargo fmt --check
    if ($LASTEXITCODE -ne 0) {
        throw "cargo fmt --check 失败（退出码 $LASTEXITCODE）"
    }

    Write-Host '零宽字符检查'
    $allFiles = @(
        git ls-files '*.rs' '*.ts' '*.tsx' '*.md' '*.ps1' '*.json'
        git ls-files --others --exclude-standard '*.rs' '*.ts' '*.tsx' '*.md' '*.ps1' '*.json'
    ) | Select-Object -Unique | Where-Object { Test-Path -LiteralPath $_ -PathType Leaf }

    $rawZeroWidth = '[\u200B\u200C\u200D]'
    $escapedZeroWidth = '\\u\{200[BbCcDd]\}'
    $zeroWidthHits = [Collections.Generic.List[object]]::new()
    foreach ($file in $allFiles) {
        $hits = Select-String -LiteralPath $file -Pattern $rawZeroWidth
        foreach ($hit in $hits) { $zeroWidthHits.Add($hit) }
        if ($file -match '\.(rs|ts|tsx)$') {
            $escapedHits = Select-String -LiteralPath $file -Pattern $escapedZeroWidth
            foreach ($hit in $escapedHits) { $zeroWidthHits.Add($hit) }
        }
    }
    if ($zeroWidthHits.Count) {
        $zeroWidthHits | ForEach-Object { Write-Host "$($_.Path):$($_.LineNumber): $($_.Line.Trim())" }
        throw '检测到源码或文档包含零宽字符（U+200B..U+200D）'
    }

    Write-Host '协作与技能文档链接检查'
    $docCandidates = [Collections.Generic.List[string]]::new()
    foreach ($single in @('AGENTS.md', 'CODING_STANDARDS.md', 'GLOSSARY.md')) {
        if (Test-Path -LiteralPath $single -PathType Leaf) { $docCandidates.Add((Resolve-Path -LiteralPath $single).Path) }
    }
    foreach ($dir in @('docs/agents', 'docs/adr')) {
        if (Test-Path -LiteralPath $dir -PathType Container) {
            Get-ChildItem -LiteralPath $dir -File -Filter '*.md' | ForEach-Object { $docCandidates.Add($_.FullName) }
        }
    }
    if (Test-Path -LiteralPath '.agents/skills' -PathType Container) {
        Get-ChildItem -LiteralPath '.agents/skills' -Recurse -File -Filter 'SKILL.md' | ForEach-Object { $docCandidates.Add($_.FullName) }
    }

    $brokenLinks = [Collections.Generic.List[string]]::new()
    $linkPattern = '\]\((?!https?://|mailto:|conversation://|file://|#)([^)#\s]+)'
    foreach ($doc in $docCandidates) {
        $baseDir = Split-Path -Parent $doc
        $raw = Get-Content -LiteralPath $doc -Raw
        $stripped = [regex]::Replace($raw, '(?ms)^```.*?^```', '')
        $stripped = [regex]::Replace($stripped, '`[^`\r\n]*`', '')
        foreach ($match in [regex]::Matches($stripped, $linkPattern)) {
            $rel = $match.Groups[1].Value.Trim('<', '>')
            if ([string]::IsNullOrWhiteSpace($rel)) { continue }
            $resolved = [IO.Path]::GetFullPath((Join-Path $baseDir $rel))
            if (-not (Test-Path -LiteralPath $resolved)) {
                $brokenLinks.Add("${doc}: broken link '$rel' -> '$resolved'")
            }
        }
    }
    if ($brokenLinks.Count) {
        $brokenLinks | ForEach-Object { Write-Host $_ }
        throw "检测到 $($brokenLinks.Count) 处失效文档链接"
    }
} finally {
    Pop-Location
}
