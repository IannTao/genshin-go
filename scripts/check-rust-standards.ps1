#requires -Version 7.2
<#
.SYNOPSIS
    Zero-allowlist Rust standards guards encoded from CODING_STANDARDS.md:
    pinned git dependencies, no tokio "full" feature, no Box<dyn Error> in
    public APIs, and no direct blocking calls inside async fn bodies.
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

function Get-FilesByName([string]$root, [string]$fileName, [string[]]$relativeDirs = @(), [string[]]$skipDirs = @()) {
    $results = [Collections.Generic.List[object]]::new()
    $roots = if ($relativeDirs.Count -gt 0) { $relativeDirs | ForEach-Object { Join-Path $root $_ } } else { @($root) }
    $skip = @('.git', 'target', '.nsh', 'node_modules', '.scratch', 'dist', 'vendor', '.orca') + $skipDirs
    foreach ($start in $roots) {
        if (-not (Test-Path -LiteralPath $start -PathType Container)) { continue }
        $stack = [Collections.Generic.Stack[string]]::new()
        $stack.Push($start)
        while ($stack.Count -gt 0) {
            $dir = $stack.Pop()
            foreach ($file in [IO.Directory]::GetFiles($dir, $fileName)) {
                $rel = [IO.Path]::GetRelativePath($root, $file).Replace('\', '/')
                $results.Add([pscustomobject]@{ Rel = $rel; Full = $file })
            }
            foreach ($sub in [IO.Directory]::GetDirectories($dir)) {
                $name = [IO.Path]::GetFileName($sub)
                if ($skip -contains $name) { continue }
                $stack.Push($sub)
            }
        }
    }
    return $results
}

function Get-RustSourceFiles([string]$root) {
    $results = [Collections.Generic.List[object]]::new()
    foreach ($relDir in @('crates', 'apps')) {
        $dir = Join-Path $root $relDir
        if (-not (Test-Path -LiteralPath $dir -PathType Container)) { continue }
        $stack = [Collections.Generic.Stack[string]]::new()
        $stack.Push($dir)
        while ($stack.Count -gt 0) {
            $current = $stack.Pop()
            foreach ($file in [IO.Directory]::GetFiles($current, '*.rs')) {
                $rel = [IO.Path]::GetRelativePath($root, $file).Replace('\', '/')
                $results.Add([pscustomobject]@{ Rel = $rel; Full = $file })
            }
            foreach ($sub in [IO.Directory]::GetDirectories($current)) {
                $name = [IO.Path]::GetFileName($sub)
                if (@('target', '.nsh', 'node_modules', 'vendor', '.scratch') -contains $name) { continue }
                $stack.Push($sub)
            }
        }
    }
    return $results
}

function Get-ProductionPart([string]$text) {
    if ([string]::IsNullOrEmpty($text)) { return '' }
    $lines = $text -split "`n"
    for ($i = 0; $i -lt $lines.Count; $i++) {
        $trimmed = $lines[$i].Trim()
        if ($trimmed -notmatch '^#\[cfg\(.*\btest\b.*\)\]$') { continue }
        $next = $i + 1
        while ($next -lt $lines.Count) {
            $nextTrimmed = $lines[$next].Trim()
            if ($nextTrimmed.Length -eq 0 -or $nextTrimmed.StartsWith('//')) { $next++; continue }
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

function Get-MaskedRustText([string]$text) {
    $chars = $text.ToCharArray()
    $length = $chars.Length
    $i = 0
    while ($i -lt $length) {
        $ch = $chars[$i]
        $next = if (($i + 1) -lt $length) { $chars[$i + 1] } else { [char]0 }
        if ($ch -eq '/' -and $next -eq '/') {
            while ($i -lt $length -and $chars[$i] -ne "`n") {
                if ($chars[$i] -ne "`r") { $chars[$i] = ' ' }
                $i++
            }
            continue
        }
        if ($ch -eq '/' -and $next -eq '*') {
            $depth = 1
            $chars[$i] = ' '; $chars[$i + 1] = ' '
            $i += 2
            while ($i -lt $length -and $depth -gt 0) {
                $a = $chars[$i]
                $b = if (($i + 1) -lt $length) { $chars[$i + 1] } else { [char]0 }
                if ($a -eq '/' -and $b -eq '*') {
                    $depth++
                    $chars[$i] = ' '; $chars[$i + 1] = ' '
                    $i += 2
                    continue
                }
                if ($a -eq '*' -and $b -eq '/') {
                    $depth--
                    $chars[$i] = ' '; $chars[$i + 1] = ' '
                    $i += 2
                    continue
                }
                if ($a -ne "`n" -and $a -ne "`r") { $chars[$i] = ' ' }
                $i++
            }
            continue
        }
        if ($ch -eq 'r' -and $next -match '["#]') {
            $j = $i + 1
            $hashes = 0
            while ($j -lt $length -and $chars[$j] -eq '#') { $hashes++; $j++ }
            if ($j -lt $length -and $chars[$j] -eq '"') {
                $start = $i
                $j++
                $closing = '"' + ('#' * $hashes)
                $end = -1
                while ($j -le ($length - $closing.Length)) {
                    if ($text.Substring($j, $closing.Length) -eq $closing) { $end = $j + $closing.Length; break }
                    $j++
                }
                if ($end -gt 0) {
                    for ($k = $start; $k -lt $end; $k++) {
                        if ($chars[$k] -ne "`n" -and $chars[$k] -ne "`r") { $chars[$k] = ' ' }
                    }
                    $i = $end
                    continue
                }
            }
        }
        if ($ch -eq '"') {
            $chars[$i] = ' '
            $i++
            while ($i -lt $length) {
                $a = $chars[$i]
                if ($a -eq '\') {
                    $chars[$i] = ' '
                    if (($i + 1) -lt $length) {
                        if ($chars[$i + 1] -ne "`n" -and $chars[$i + 1] -ne "`r") { $chars[$i + 1] = ' ' }
                        $i += 2
                    } else { $i++ }
                    continue
                }
                if ($a -eq '"') {
                    $chars[$i] = ' '
                    $i++
                    break
                }
                if ($a -ne "`n" -and $a -ne "`r") { $chars[$i] = ' ' }
                $i++
            }
            continue
        }
        if ($ch -eq "'") {
            $j = $i + 1
            $close = -1
            if ($j -lt $length -and $chars[$j] -eq '\') {
                if (($i + 3) -lt $length -and $chars[$i + 3] -eq "'") { $close = $i + 3 }
            } elseif (($i + 2) -lt $length -and $chars[$i + 2] -eq "'" -and $chars[$i + 1] -ne "`n") {
                $close = $i + 2
            }
            if ($close -gt 0) {
                for ($k = $i; $k -le $close; $k++) { $chars[$k] = ' ' }
                $i = $close + 1
                continue
            }
        }
        $i++
    }
    return -join $chars
}

function Get-ManifestViolations([string]$root) {
    $violations = [Collections.Generic.List[string]]::new()
    $manifests = Get-FilesByName $root 'Cargo.toml'
    foreach ($manifest in $manifests) {
        $text = Read-Utf8Text $manifest.Full
        if ($null -eq $text) { continue }
        foreach ($match in [regex]::Matches($text, '(?ms)(?<![A-Za-z0-9_-])([A-Za-z0-9_-]+)\s*=\s*\{([^{}]*)\}')) {
            $dep = $match.Groups[1].Value
            $body = $match.Groups[2].Value
            if ($body -match '(?m)(?:^|[\s,{])git\s*=' -and $body -notmatch '\brev\s*=\s*"[^"]+"') {
                $line = Get-LineNumberAt $text $match.Index
                $violations.Add("[$($manifest.Rel):$line] UNPINNED_GIT_DEP 依赖 $dep 使用 git 但未 pin rev（见 scripts/check-rust-standards.ps1）")
            }
        }
        foreach ($match in [regex]::Matches($text, '(?ms)^\s*\[([^\]]*dependencies\.([A-Za-z0-9_-]+))\]\s*\n(.*?)(?=\n\s*\[|\z)')) {
            $dep = $match.Groups[2].Value
            $body = $match.Groups[3].Value
            if ($body -match '(?m)^\s*git\s*=' -and $body -notmatch '(?m)^\s*rev\s*=\s*"[^"]+"') {
                $line = Get-LineNumberAt $text $match.Index
                $violations.Add("[$($manifest.Rel):$line] UNPINNED_GIT_DEP 依赖 $dep 使用 git 但未 pin rev（见 scripts/check-rust-standards.ps1）")
            }
        }
        foreach ($match in [regex]::Matches($text, '(?ms)(?<![A-Za-z0-9_-])tokio\s*=\s*\{([^{}]*)\}')) {
            $body = $match.Groups[1].Value
            if ($body -match '(?s)features\s*=\s*\[[^\]]*"full"[^\]]*\]') {
                $line = Get-LineNumberAt $text $match.Index
                $violations.Add("[$($manifest.Rel):$line] TOKIO_FULL_IN_LIB 禁止启用 tokio 的 full 特性，请只声明所需特性（见 scripts/check-rust-standards.ps1）")
            }
        }
        foreach ($match in [regex]::Matches($text, '(?ms)^\s*\[(?:[^\]]*\.)?tokio\]\s*\n(.*?)(?=\n\s*\[|\z)')) {
            if ($match.Groups[1].Value -match '(?s)features\s*=\s*\[[^\]]*"full"[^\]]*\]') {
                $line = Get-LineNumberAt $text $match.Index
                $violations.Add("[$($manifest.Rel):$line] TOKIO_FULL_IN_LIB 禁止启用 tokio 的 full 特性，请只声明所需特性（见 scripts/check-rust-standards.ps1）")
            }
        }
    }
    return $violations
}

function Test-PublicSignatureAt([string]$masked, [int]$index) {
    $start = -1
    for ($i = $index - 1; $i -ge 0; $i--) {
        $ch = $masked[$i]
        if ($ch -eq ';' -or $ch -eq '{' -or $ch -eq '}') { $start = $i; break }
    }
    $segmentStart = $start + 1
    $length = $index - $segmentStart
    if ($length -le 0) { return $false }
    $segment = $masked.Substring($segmentStart, $length)
    return [bool]($segment -match '(?m)\bpub(?:\s*\([^)]*\))?\s+(?:async\s+)?(?:unsafe\s+)?(?:const\s+)?(?:fn|type)\s+[A-Za-z0-9_]+')
}

function Get-RustSourceViolations([string]$root) {
    $violations = [Collections.Generic.List[string]]::new()
    $files = Get-RustSourceFiles $root
    foreach ($file in $files) {
        $rel = $file.Rel
        if ($rel -match '(^|/)tests\.rs$' -or $rel -match '_tests\.rs$' -or $rel -match '(^|/)tests/' -or $rel -match '(^|/)examples/' -or $rel -match '(^|/)benches/') { continue }
        $raw = Read-Utf8Text $file.Full
        if ($null -eq $raw) { continue }
        $production = Get-ProductionPart $raw
        if (-not ($production -match 'Box\s*<\s*dyn\s+.*Error\b' -or $production -match '\basync\s+fn\b')) { continue }
        $masked = Get-MaskedRustText $production

        if ($masked -match 'Box\s*<\s*dyn\s+.*Error\b') {
            foreach ($match in [regex]::Matches($masked, 'Box\s*<\s*dyn\s+(?:[A-Za-z0-9_]+::)*\s*Error\s*>')) {
                if (Test-PublicSignatureAt $masked $match.Index) {
                    $line = Get-LineNumberAt $production $match.Index
                    $violations.Add("[${rel}:${line}] BOX_DYN_ERROR_PUBLIC_API 公开 API 不得返回 Box<dyn Error>；请使用具体错误类型（见 scripts/check-rust-standards.ps1）")
                }
            }
        }

        if ($masked -match '\basync\s+fn\b') {
            foreach ($fnMatch in [regex]::Matches($masked, '\basync\s+fn\s+[A-Za-z0-9_]+')) {
                $open = -1
                for ($i = $fnMatch.Index + $fnMatch.Length; $i -lt $masked.Length; $i++) {
                    if ($masked[$i] -eq ';') { $open = -1; break }
                    if ($masked[$i] -eq '{') { $open = $i; break }
                }
                if ($open -lt 0) { continue }
                $depth = 0
                $close = -1
                for ($i = $open; $i -lt $masked.Length; $i++) {
                    if ($masked[$i] -eq '{') { $depth++ }
                    elseif ($masked[$i] -eq '}') {
                        $depth--
                        if ($depth -eq 0) { $close = $i; break }
                    }
                }
                if ($close -lt 0) { continue }
                $bodyStart = $open + 1
                $bodyLength = $close - $open - 1
                if ($bodyLength -le 0) { continue }
                $body = $masked.Substring($bodyStart, $bodyLength)
                $allowed = [Collections.Generic.List[object]]::new()
                foreach ($spawn in [regex]::Matches($body, '\bspawn_blocking\b')) {
                    $sOpen = -1
                    for ($i = $spawn.Index + $spawn.Length; $i -lt $body.Length; $i++) {
                        if ($body[$i] -eq ';') { break }
                        if ($body[$i] -eq '{') { $sOpen = $i; break }
                    }
                    if ($sOpen -lt 0) { continue }
                    $sDepth = 0
                    for ($i = $sOpen; $i -lt $body.Length; $i++) {
                        if ($body[$i] -eq '{') { $sDepth++ }
                        elseif ($body[$i] -eq '}') {
                            $sDepth--
                            if ($sDepth -eq 0) {
                                $allowed.Add([pscustomobject]@{ Start = $sOpen; End = $i })
                                break
                            }
                        }
                    }
                }
                $patterns = @(
                    @{ Regex = '\bstd::fs\s*::'; Message = 'async fn 内直接调用 std::fs（阻塞文件 I/O），请改用 tokio::fs 或下放同步层 / spawn_blocking' },
                    @{ Regex = '\b(?:std::)?thread::sleep\s*\('; Message = 'async fn 内直接调用阻塞 sleep，请改用 tokio::time::sleep 或下放同步层 / spawn_blocking' },
                    @{ Regex = '\.\s*(?:blocking_lock|blocking_read|blocking_write|blocking_send)\s*\('; Message = 'async fn 内使用阻塞锁/通道等待，请改用异步 API' },
                    @{ Regex = '\bblock_on\s*\('; Message = 'async fn 内嵌套 block_on，请直接 await 当前 future' },
                    @{ Regex = '\bstd::net::TcpStream::connect\s*\('; Message = 'async fn 内直接调用阻塞 TCP 连接，请改用 tokio::net 或 spawn_blocking' }
                )
                foreach ($pattern in $patterns) {
                    foreach ($match in [regex]::Matches($body, $pattern.Regex)) {
                        $skipped = $false
                        foreach ($range in $allowed) {
                            if ($match.Index -ge $range.Start -and $match.Index -le $range.End) { $skipped = $true; break }
                        }
                        if ($skipped) { continue }
                        $line = Get-LineNumberAt $production ($bodyStart + $match.Index)
                        $violations.Add("[${rel}:${line}] BLOCKING_IN_ASYNC_FILE $($pattern.Message)（见 scripts/check-rust-standards.ps1）")
                    }
                }
            }
        }
    }
    return $violations
}

function Get-RustStandardViolations([string]$root) {
    $all = [Collections.Generic.List[string]]::new()
    foreach ($v in @(Get-ManifestViolations $root)) { $all.Add($v) }
    foreach ($v in @(Get-RustSourceViolations $root)) { $all.Add($v) }
    return $all
}

if ($SelfTest) {
    $temp = Join-Path ([IO.Path]::GetTempPath()) ('genshin-go-rust-standards-' + [guid]::NewGuid().ToString('N'))
    $utf8 = [Text.UTF8Encoding]::new($false)
    try {
        New-Item -ItemType Directory -Force -Path (Join-Path $temp 'crates/demo/src') | Out-Null
        $manifestPath = Join-Path $temp 'crates/demo/Cargo.toml'
        $libPath = Join-Path $temp 'crates/demo/src/lib.rs'
        [IO.File]::WriteAllText($manifestPath, @'
[package]
name = "demo"
version = "0.1.0"

[dependencies]
tokio = { version = "1", features = ["rt", "time"] }
uigf = { git = "https://example.com/demo", rev = "0123456789abcdef" }
'@, $utf8)
        [IO.File]::WriteAllText($libPath, @'
use std::error::Error;

fn private_box() -> Result<(), Box<dyn Error>> { Ok(()) }

fn sync_file() -> Option<String> {
    std::fs::read_to_string("x").ok()
}

async fn good_async() {
    let _ = tokio::fs::read("x").await;
    tokio::task::spawn_blocking(|| {
        let _ = std::fs::read("y");
    }).await.ok();
    // std::fs::read("commented out");
    let _text = "std::fs::read in string";
}
'@, $utf8)
        $clean = @(Get-RustStandardViolations $temp)
        if ($clean.Count -ne 0) {
            throw "Rust 约束自测失败：正确样例被误报（$($clean -join '; ')）"
        }

        [IO.File]::WriteAllText($manifestPath, @'
[package]
name = "demo"
version = "0.1.0"

[dependencies]
tokio = { version = "1", features = ["rt", "full"] }
uigf = { git = "https://example.com/demo" }
'@, $utf8)
        $manifestHits = @(Get-ManifestViolations $temp) -join "`n"
        if (-not $manifestHits.Contains('UNPINNED_GIT_DEP')) { throw 'Rust 约束自测失败：未 pin git 依赖未命中' }
        if (-not $manifestHits.Contains('TOKIO_FULL_IN_LIB')) { throw 'Rust 约束自测失败：tokio full 未命中' }

        [IO.File]::WriteAllText($libPath, @'
pub fn leak() -> Result<(), Box<dyn std::error::Error>> { Ok(()) }
async fn bad_async() {
    let _ = std::fs::read("x");
    std::thread::sleep(std::time::Duration::from_millis(1));
}
'@, $utf8)
        $sourceHits = @(Get-RustSourceViolations $temp) -join "`n"
        if (-not $sourceHits.Contains('BOX_DYN_ERROR_PUBLIC_API')) { throw 'Rust 约束自测失败：公开 API Box<dyn Error> 未命中' }
        if (-not $sourceHits.Contains('BLOCKING_IN_ASYNC_FILE')) { throw 'Rust 约束自测失败：async fn 阻塞调用未命中' }

        Write-Host 'Rust 约束自测通过（正例 + 未 pin git / tokio full / 公开 Box<dyn Error> / async 阻塞反例）'
        exit 0
    } finally {
        if (Test-Path -LiteralPath $temp) { Remove-Item -LiteralPath $temp -Recurse -Force }
    }
}

if ([string]::IsNullOrWhiteSpace($Root)) {
    $Root = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..'))
}
$violations = Get-RustStandardViolations $Root
if ($violations.Count -gt 0) {
    $violations | ForEach-Object { Write-Host $_ }
    throw "检测到 $($violations.Count) 处 Rust 工程约束违规；修复：按 scripts/check-rust-standards.ps1 报错改为 pin rev / 最小 tokio 特性 / 具体错误类型 / 异步 API 或 spawn_blocking（-SelfTest 可离线验证）"
}
Write-Host 'Rust 工程约束检查通过（git 依赖 pin rev / 无 tokio full / 公开 API 无 Box<dyn Error> / async fn 无阻塞调用）'
