#requires -Version 7.2
<#
.SYNOPSIS
    Architecture seam guards for C9 (#345): pure passthrough re-exports,
    single-implementation dyn traits, and core lookup SQL scans. Wired into
    scripts/check-static.ps1 and scripts/check-windows.ps1 offline self-tests (#346).
#>
param(
    [switch]$SelfTest
)
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)

function Get-RepoRoot {
    return [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..'))
}

function Remove-RustComments([string]$text) {
    $withoutBlock = [regex]::Replace($text, '(?s)/\*.*?\*/', '')
    return [regex]::Replace($withoutBlock, '(?m)^\s*//.*$', '')
}

function Get-RustSources([string]$root) {
    $sources = [Collections.Generic.List[object]]::new()
    foreach ($dirName in @('crates', 'apps')) {
        $dir = Join-Path $root $dirName
        if (-not (Test-Path -LiteralPath $dir -PathType Container)) { continue }
        $files = Get-ChildItem -LiteralPath $dir -Recurse -File -Filter '*.rs' -ErrorAction SilentlyContinue |
            Where-Object { $_.FullName -notmatch '[\\/](target|\.nsh|node_modules)[\\/]' }
        foreach ($file in $files) {
            $relative = [IO.Path]::GetRelativePath($root, $file.FullName).Replace('\', '/')
            $text = Get-Content -LiteralPath $file.FullName -Raw -Encoding UTF8
            $sources.Add([pscustomobject]@{ Path = $relative; Text = $text })
        }
    }
    return $sources
}

function Get-PassthroughViolations([object[]]$sources) {
    $violations = [Collections.Generic.List[string]]::new()
    foreach ($entry in $sources) {
        $clean = Remove-RustComments $entry.Text
        $clean = [regex]::Replace($clean, '(?m)^\s*#!?\[.*\]\s*$', '')
        $statements = @($clean -split ';' |
            ForEach-Object { $_.Trim() } |
            Where-Object { $_ -ne '' })
        if ($statements.Count -eq 0) { continue }
        $allReexports = $true
        foreach ($statement in $statements) {
            if ($statement -notmatch '^pub(?:\([^)]*\))?\s+use\b') {
                $allReexports = $false
                break
            }
        }
        if ($allReexports) {
            $violations.Add("$($entry.Path): 禁止纯透传重导出文件；请让调用方直接引用源模块（或把有信息量的 API 留在定义处）")
        }
    }
    return $violations
}

function Get-SingleImplDynTraitViolations([object[]]$sources) {
    $violations = [Collections.Generic.List[string]]::new()
    $stripped = [Collections.Generic.List[object]]::new()
    foreach ($entry in $sources) {
        $stripped.Add([pscustomobject]@{
            Path = $entry.Path
            Text = (Remove-RustComments $entry.Text)
        })
    }
    $traits = @{}
    foreach ($entry in $stripped) {
        $matches = [regex]::Matches(
            $entry.Text,
            '(?m)^\s*(?:pub(?:\([^)]*\))?\s+)?(?:unsafe\s+)?trait\s+([A-Za-z_][A-Za-z0-9_]*)'
        )
        foreach ($match in $matches) {
            $name = $match.Groups[1].Value
            if (-not $traits.ContainsKey($name)) {
                $traits[$name] = $entry.Path
            }
        }
    }
    foreach ($name in ($traits.Keys | Sort-Object)) {
        $escaped = [regex]::Escape($name)
        $implCount = 0
        $dynCount = 0
        $dynFiles = [Collections.Generic.List[string]]::new()
        foreach ($entry in $stripped) {
            $implCount += [regex]::Matches(
                $entry.Text,
                "\bimpl(?:\s*<[^>{}]*>)?\s+(?:[A-Za-z_][A-Za-z0-9_]*::)*$escaped(?:\s*<[^>{}]*>)?\s+for\s+"
            ).Count
            $dynMatches = [regex]::Matches(
                $entry.Text,
                "\bdyn\s+(?:[A-Za-z_][A-Za-z0-9_]*::)*$escaped\b"
            )
            if ($dynMatches.Count -gt 0) {
                $dynCount += $dynMatches.Count
                if (-not $dynFiles.Contains($entry.Path)) { $dynFiles.Add($entry.Path) }
            }
        }
        if ($dynCount -gt 0 -and $implCount -lt 2) {
            $where = ($dynFiles -join ', ')
            $violations.Add(
                "$($traits[$name]): dyn trait $name 只有 $implCount 个实现且被 $where 作为 trait object 使用；请直接调用具体类型/泛型，或提供真实第二 adapter / 测试 fake"
            )
        }
    }
    return $violations
}

function Get-CoreQueryViolations([string]$root) {
    $violations = [Collections.Generic.List[string]]::new()
    $storePath = Join-Path $root 'crates/workbench/src/presets/store.rs'
    $testsPath = Join-Path $root 'crates/workbench/src/presets/tests.rs'
    if (-not (Test-Path -LiteralPath $storePath -PathType Leaf)) {
        $violations.Add('缺少 crates/workbench/src/presets/store.rs')
        return $violations
    }
    if (-not (Test-Path -LiteralPath $testsPath -PathType Leaf)) {
        $violations.Add('缺少 crates/workbench/src/presets/tests.rs')
        return $violations
    }
    $store = Get-Content -LiteralPath $storePath -Raw -Encoding UTF8
    $tests = Get-Content -LiteralPath $testsPath -Raw -Encoding UTF8
    if ($store -notmatch '(?s)const\s+READ_PRESET_SQL\s*:&?.*?=\s*".*?WHERE\s+id\s*=\s*\?2') {
        $violations.Add('presets/store.rs: READ_PRESET_SQL 必须按主键 `WHERE id = ?2` 参数化查询，禁止加载整 UID 预设后再过滤')
    }
    $start = $store.IndexOf('fn read_preset')
    $end = $store.IndexOf('fn list_presets')
    if ($start -lt 0 -or $end -le $start) {
        $violations.Add('presets/store.rs: 未找到 read_preset / list_presets 边界')
    } else {
        $body = $store.Substring($start, $end - $start)
        if ($body -notmatch 'READ_PRESET_SQL') {
            $violations.Add('presets/store.rs: read_preset 必须使用 READ_PRESET_SQL 主键查询')
        }
        if ($body -match 'load_presets\s*\(') {
            $violations.Add('presets/store.rs: read_preset 禁止调用 load_presets 全 UID 扫描')
        }
    }
    foreach ($required in @('EXPLAIN QUERY PLAN', 'READ_PRESET_SQL', 'metrics.rows')) {
        if ($tests -notmatch [regex]::Escape($required)) {
            $violations.Add("presets/tests.rs: 缺少 read_preset 查询计划/读取行数门禁（$required）")
        }
    }
    $sources = Get-RustSources $root
    foreach ($entry in $sources) {
        if ($entry.Text -match '(?s)load_presets\(tx,\s*uid,\s*None\)\s*\.map\(\|mut presets\|') {
            $violations.Add("$($entry.Path): 检测到先加载全 UID 预设再内存过滤的读路径")
        }
    }
    return $violations
}

function Get-Violations([string]$root) {
    $violations = [Collections.Generic.List[string]]::new()
    $sources = @(Get-RustSources $root)
    foreach ($violation in (Get-PassthroughViolations $sources)) { $violations.Add($violation) }
    foreach ($violation in (Get-SingleImplDynTraitViolations $sources)) { $violations.Add($violation) }
    foreach ($violation in (Get-CoreQueryViolations $root)) { $violations.Add($violation) }
    return $violations
}

if ($SelfTest) {
    $temp = Join-Path ([IO.Path]::GetTempPath()) ('genshin-go-seams-' + [guid]::NewGuid().ToString('N'))
    try {
        $demo = Join-Path $temp 'crates/demo/src'
        $presets = Join-Path $temp 'crates/workbench/src/presets'
        New-Item -ItemType Directory -Force -Path $demo, $presets | Out-Null
        Set-Content -LiteralPath (Join-Path $demo 'lib.rs') -Value "mod service;`npub struct Thing;" -Encoding UTF8
        Set-Content -LiteralPath (Join-Path $demo 'service.rs') -Value @'
pub(crate) trait FakeSeam {
    fn run(&self);
}

pub(crate) struct Service;

impl FakeSeam for Service {
    fn run(&self) {}
}

#[cfg(test)]
pub(crate) struct TestFake;

#[cfg(test)]
impl FakeSeam for TestFake {
    fn run(&self) {}
}

pub(crate) fn use_it(seam: &dyn FakeSeam) {
    seam.run();
}
'@ -Encoding UTF8
        Set-Content -LiteralPath (Join-Path $presets 'store.rs') -Value @'
pub(super) const READ_PRESET_SQL: &str = "SELECT id FROM artifact_presets WHERE id = ?2 AND uid = ?1";

pub(crate) fn read_preset() -> Option<i64> {
    let _ = READ_PRESET_SQL;
    None
}

pub(crate) fn list_presets() -> Vec<i64> {
    Vec::new()
}
'@ -Encoding UTF8
        Set-Content -LiteralPath (Join-Path $presets 'tests.rs') -Value @'
#[test]
fn plan() {
    let sql = format!("EXPLAIN QUERY PLAN {}", crate::presets::store::READ_PRESET_SQL);
    let metrics = genshin_go_core::test_metrics::snapshot();
    assert_eq!(metrics.rows, 1);
    let _ = sql;
}
'@ -Encoding UTF8
        $clean = Get-Violations $temp
        if ($clean.Count -ne 0) {
            throw "seam 守卫自测失败：干净样例应通过，实际：$($clean -join '; ')"
        }

        Set-Content -LiteralPath (Join-Path $demo 'passthrough.rs') -Value 'pub use genshin_go_core::demo::*;' -Encoding UTF8
        Set-Content -LiteralPath (Join-Path $demo 'single.rs') -Value @'
pub(crate) trait LoneSeam {
    fn run(&self);
}

pub(crate) struct Lone;

impl LoneSeam for Lone {
    fn run(&self) {}
}

pub(crate) fn use_lone(seam: &dyn LoneSeam) {
    seam.run();
}
'@ -Encoding UTF8
        Set-Content -LiteralPath (Join-Path $presets 'store.rs') -Value @'
pub(crate) fn read_preset() -> Option<i64> {
    load_presets().retain(|preset| preset.id == 1);
    None
}

pub(crate) fn list_presets() -> Vec<i64> {
    Vec::new()
}
'@ -Encoding UTF8
        Set-Content -LiteralPath (Join-Path $presets 'tests.rs') -Value '#[test] fn empty() {}' -Encoding UTF8
        $dirty = Get-Violations $temp
        if ($dirty.Count -lt 5) {
            throw "seam 守卫自测失败：脏样例应命中透传重导出、单实现 dyn trait 与 read_preset 扫描（实际 $($dirty.Count) 项：$($dirty -join '; ')）"
        }
        Write-Host 'seam 守卫离线自测通过'
        return
    } finally {
        if (Test-Path -LiteralPath $temp) { Remove-Item -LiteralPath $temp -Recurse -Force }
    }
}

$root = Get-RepoRoot
$violations = Get-Violations $root
if ($violations.Count -gt 0) {
    $violations | ForEach-Object { Write-Host $_ }
    throw "检测到 $($violations.Count) 处 seam 规则回归；先读 docs/architecture/seams.md 与 docs/agents/seam-review-checklist.md，优先删除透传/单实现 dyn，或补真实第二 adapter/测试 fake，并保持 read_preset 主键查询与查询计划测试"
}
Write-Host 'seam 守卫通过（无纯透传重导出 / 无单实现 dyn trait / read_preset 主键查询门禁）'
exit 0
