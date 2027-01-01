#requires -Version 7.2
<#
.SYNOPSIS
    Enforces test placement and root-test size budgets:
    - root *.test.tsx and .windows/*.test.tsx are frozen legacy budgets (no stacking)
    - new fixture tests must live in tests/.fixture/tsx-<page>-*.test.tsx
      (or tests/.fixture/.windows/tsx-<page>-*.test.tsx)
#>
param(
    [switch]$SelfTest,
    [string]$Root
)
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)

$rootTestBudgets = @{
    'Achievements.test.tsx' = 740
    'App.test.tsx' = 239
    'Encyclopedia.test.tsx' = 320
    'Plugins.test.tsx' = 286
    'Profile.test.tsx' = 641
    'Settings.test.tsx' = 696
    'Wishes.test.tsx' = 466
}
$rootWindowsTestBudgets = @{
    'account-uid-form.test.tsx' = 101
    'achievements-redesign.test.tsx' = 477
    'confirm-dialog.test.tsx' = 85
    'encyclopedia-redesign.test.tsx' = 459
    'inventory-redesign.test.tsx' = 359
    'inventory-triage-layout.test.tsx' = 172
    'inventory-weapon-types.test.tsx' = 138
    'playtime-dialog.test.tsx' = 170
    'plugins-dialogs.test.tsx' = 183
    'plugins-redesign.test.tsx' = 156
    'settings-clear-cache.test.tsx' = 61
    'settings-dialogs.test.tsx' = 121
    'shared-primitives.test.tsx' = 51
    'topbar-controls.test.tsx' = 108
    'wide-layout.test.tsx' = 54
    'window-close.test.tsx' = 59
    'wishes-clear-dialog.test.tsx' = 146
    'wishes-detail-toolbar.test.tsx' = 348
    'wishes-import-dialog.test.tsx' = 161
    'wishes-pool-order.test.tsx' = 152
}

function Get-LineCount([string]$path) {
    return @(Get-Content -LiteralPath $path -Encoding UTF8).Count
}

function Get-TestLayoutViolations([string]$root) {
    $violations = [Collections.Generic.List[string]]::new()

    $rootDir = Join-Path $root '.'
    if (Test-Path -LiteralPath $rootDir -PathType Container) {
        foreach ($file in @(Get-ChildItem -LiteralPath $rootDir -File -Filter '*.test.tsx')) {
            $name = $file.Name
            if (-not $rootTestBudgets.ContainsKey($name)) {
                $violations.Add("${name}: 未登记的根测试文件；新测试必须放 tests/.fixture/tsx-<page>-*.test.tsx 或 tests/.fixture/.windows/tsx-<page>-*.test.tsx")
                continue
            }
            $lines = Get-LineCount $file.FullName
            $budget = $rootTestBudgets[$name]
            if ($lines -gt $budget) {
                $violations.Add("${name}:${lines}: 根测试行数超过预算 $budget（禁止继续堆叠；请砍掉旧用例或把新用例移入 tests/.fixture）")
            }
        }
    }

    $rootWindowsDir = Join-Path $root '.windows'
    if (Test-Path -LiteralPath $rootWindowsDir -PathType Container) {
        foreach ($file in @(Get-ChildItem -LiteralPath $rootWindowsDir -File -Filter '*.test.tsx')) {
            $name = $file.Name
            $rel = ".windows/$name"
            if (-not $rootWindowsTestBudgets.ContainsKey($name)) {
                $violations.Add("${rel}: 未登记的根窗口测试文件；新真实窗口测试必须放 tests/.fixture/.windows/tsx-<page>-*.test.tsx")
                continue
            }
            $lines = Get-LineCount $file.FullName
            $budget = $rootWindowsTestBudgets[$name]
            if ($lines -gt $budget) {
                $violations.Add("${rel}:${lines}: 根窗口测试行数超过预算 $budget（禁止继续堆叠；请把新用例移入 tests/.fixture/.windows/tsx-<page>-*.test.tsx）")
            }
        }
    }

    $fixtureRoot = Join-Path $root 'tests/.fixture'
    if (Test-Path -LiteralPath $fixtureRoot -PathType Container) {
        foreach ($file in @(Get-ChildItem -LiteralPath $fixtureRoot -Recurse -File -Filter '*.test.tsx')) {
            $relative = [IO.Path]::GetRelativePath($root, $file.FullName).Replace('\', '/')
            $name = $file.Name
            if ($relative -match '^tests/\.fixture/\.windows/[^/]+\.test\.tsx$') {
                if ($name -notmatch '^tsx-[a-z0-9]+(?:-[a-z0-9]+)*\.test\.tsx$') {
                    $violations.Add("${relative}: 夹具窗口测试命名必须是 tsx-<page>-*.test.tsx")
                }
                continue
            }
            if ($relative -match '^tests/\.fixture/[^/]+\.test\.tsx$') {
                if ($name -notmatch '^(?:tsx-[a-z0-9]+(?:-[a-z0-9]+)*|App)\.test\.tsx$') {
                    $violations.Add("${relative}: 夹具测试命名必须是 tsx-<page>-*.test.tsx（或 App.test.tsx）")
                }
                continue
            }
            $violations.Add("${relative}: 测试文件位置非法；请直接放 tests/.fixture/ 或 tests/.fixture/.windows/")
        }
    }

    return $violations
}

if ($SelfTest) {
    $temp = Join-Path ([IO.Path]::GetTempPath()) ('genshin-go-test-layout-' + [guid]::NewGuid().ToString('N'))
    $utf8 = [Text.UTF8Encoding]::new($false)
    try {
        New-Item -ItemType Directory -Force -Path (Join-Path $temp '.windows'), (Join-Path $temp 'tests/.fixture/.windows') | Out-Null
        foreach ($name in $rootTestBudgets.Keys) {
            [IO.File]::WriteAllText((Join-Path $temp $name), "export {};`n", $utf8)
        }
        foreach ($name in $rootWindowsTestBudgets.Keys) {
            [IO.File]::WriteAllText((Join-Path $temp ".windows/$name"), "export {};`n", $utf8)
        }
        [IO.File]::WriteAllText((Join-Path $temp 'tests/.fixture/App.test.tsx'), "export {};`n", $utf8)
        [IO.File]::WriteAllText((Join-Path $temp 'tests/.fixture/tsx-home.test.tsx'), "export {};`n", $utf8)
        [IO.File]::WriteAllText((Join-Path $temp 'tests/.fixture/.windows/tsx-home.test.tsx'), "export {};`n", $utf8)
        $clean = @(Get-TestLayoutViolations $temp)
        if ($clean.Count -ne 0) {
            throw "测试位置守卫自测失败：正确样例被误报（$($clean -join '; ')）"
        }

        [IO.File]::WriteAllText((Join-Path $temp 'NewPage.test.tsx'), "export {};`n", $utf8)
        [IO.File]::WriteAllText((Join-Path $temp 'App.test.tsx'), ("// pad`n" * 240), $utf8)
        [IO.File]::WriteAllText((Join-Path $temp 'tests/.fixture/BadName.test.tsx'), "export {};`n", $utf8)
        [IO.File]::WriteAllText((Join-Path $temp 'tests/.fixture/.windows/bad.test.tsx'), "export {};`n", $utf8)
        [IO.File]::WriteAllText((Join-Path $temp '.windows/extra.test.tsx'), "export {};`n", $utf8)
        $dirty = @(Get-TestLayoutViolations $temp) -join "`n"
        foreach ($needle in @('NewPage.test.tsx', 'App.test.tsx', 'BadName.test.tsx', 'bad.test.tsx', 'extra.test.tsx')) {
            if (-not $dirty.Contains($needle)) {
                throw "测试位置守卫自测失败：脏样例未命中 $needle（实际：$dirty）"
            }
        }
        Write-Host '测试位置与根测试预算自测通过（正例 + 新根测试/根测试堆叠/非法夹具命名/非法根窗口测试反例）'
        exit 0
    } finally {
        if (Test-Path -LiteralPath $temp) { Remove-Item -LiteralPath $temp -Recurse -Force }
    }
}

if ([string]::IsNullOrWhiteSpace($Root)) {
    $Root = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..'))
}
$violations = Get-TestLayoutViolations $Root
if ($violations.Count -gt 0) {
    $violations | ForEach-Object { Write-Host $_ }
    throw "检测到 $($violations.Count) 处测试位置或根测试预算违规；修复：新测试放 tests/.fixture/tsx-<page>-*.test.tsx（或 .windows/tsx-<page>-*.test.tsx），不要继续堆叠根测试（见 scripts/check-test-layout.ps1）"
}
Write-Host '测试位置与根测试预算检查通过（根测试/根窗口测试预算内，夹具测试命名与位置合规）'
