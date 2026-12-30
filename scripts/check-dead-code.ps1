#requires -Version 7.2
<#
.SYNOPSIS
    Lightweight dead-code and refactor-guard checks for the inventory workspace
    (#341) plus zero-use design primitive guards (#345). Wired into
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

function Get-LineCount([string]$path) {
    return @(Get-Content -LiteralPath $path -Encoding UTF8).Count
}

function Get-Violations([string]$root) {
    $violations = [Collections.Generic.List[string]]::new()
    $webSrc = @(
        Get-ChildItem -LiteralPath (Join-Path $root 'ui') -Recurse -File -Include '*.ts','*.tsx' -ErrorAction SilentlyContinue
    )

    # 1. RosterPanel dead PresetsSection must stay removed (no references anywhere).
    $presetsPattern = '\bPresetsSection\b'
    foreach ($file in $webSrc) {
        $text = Get-Content -LiteralPath $file.FullName -Raw -Encoding UTF8
        if ($text -match $presetsPattern) {
            $rel = [IO.Path]::GetRelativePath($root, $file.FullName).Replace('\','/')
            $violations.Add("${rel}: 检测到已删除的死代码 PresetsSection")
        }
    }

    # 2. InventoryPage.tsx stays a thin entry; workspace owns the only UID linkedSignal.
    $inventoryPage = Join-Path $root 'ui/inventory/InventoryPage.tsx'
    if (-not (Test-Path -LiteralPath $inventoryPage -PathType Leaf)) {
        $violations.Add('ui/inventory/InventoryPage.tsx 缺失')
    } else {
        $pageLines = Get-LineCount $inventoryPage
        if ($pageLines -gt 80) {
            $violations.Add("ui/inventory/InventoryPage.tsx 行数 $pageLines 超过薄入口阈值 80")
        }
    }
    $inventoryFiles = @($webSrc | Where-Object { $_.FullName -match '[\\/]ui[\\/]inventory[\\/]' })
    if ($inventoryFiles.Count -eq 0) {
        $violations.Add('未找到 ui/inventory 源码')
    }
    $linkedSignals = @()
    foreach ($file in $inventoryFiles) {
        $text = Get-Content -LiteralPath $file.FullName -Raw -Encoding UTF8
        $count = ([regex]::Matches($text, '\blinkedSignal\s*(?:<[^>\r\n]*>)?\s*\(')).Count
        $rel = [IO.Path]::GetRelativePath($root, $file.FullName).Replace('\','/')
        if ($count -gt 0) { $linkedSignals += "${rel}:${count}" }
        if ($rel -ne 'ui/inventory/workspace.ts' -and $count -gt 0) {
            $violations.Add("${rel}: linkedSignal 只能存在于 ui/inventory/workspace.ts 的单一 QueryState")
        }
        if ($rel -eq 'ui/inventory/workspace.ts' -and $count -ne 1) {
            $violations.Add("${rel}: 期望恰好 1 处 QueryState linkedSignal，实际 $count 处")
        }
        if ($text -match '\bfunction\s+InventoryBrowser\s*\(') {
            $violations.Add("${rel}: 禁止恢复 62-prop 浅转发 InventoryBrowser，请向视图注入 workspace")
        }
        if ($rel -match 'ui/inventory/InventoryWorkspace\.tsx$') {
            $limit = 1300
            $lines = Get-LineCount $file.FullName
            if ($lines -gt $limit) {
                $violations.Add("${rel}: 行数 $lines 超过阈值 $limit，请先拆分视图")
            }
        }
        if ($rel -match 'ui/inventory/workspace\.ts$') {
            $limit = 1150
            $lines = Get-LineCount $file.FullName
            if ($lines -gt $limit) {
                $violations.Add("${rel}: 行数 $lines 超过阈值 $limit，请拆分请求/动作或选择器")
            }
        }
    }
    if ($linkedSignals.Count -eq 0) {
        $violations.Add('ui/inventory/workspace.ts 缺少 QueryState linkedSignal')
    }

    # 3. RosterPanel size guard: the removed PresetsSection must not creep back.
    $rosterPanel = Join-Path $root 'ui/profile/RosterPanel.tsx'
    if (Test-Path -LiteralPath $rosterPanel -PathType Leaf) {
        $rosterLines = Get-LineCount $rosterPanel
        if ($rosterLines -gt 2100) {
            $violations.Add("ui/profile/RosterPanel.tsx 行数 $rosterLines 超过阈值 2100（防止死代码回潮）")
        }
    }

    # 4. Deleted zero-use design primitives (#345) must stay removed.
    foreach ($file in $webSrc) {
        $text = Get-Content -LiteralPath $file.FullName -Raw -Encoding UTF8
        if ($text -cmatch '\b(BodyText|StatusStrip|PageToolbar)\b') {
            $rel = [IO.Path]::GetRelativePath($root, $file.FullName).Replace('\','/')
            $violations.Add("${rel}: 检测到已删除的零使用设计原语（BodyText/StatusStrip/PageToolbar）；请使用共享 ToolbarCard/PropertyRow 等替代")
        }
    }

    # 5. Every exported React primitive under ui/design/components must have a
    #    production caller outside its own file and the barrel.
    $componentDir = Join-Path $root 'ui/design/components'
    if (Test-Path -LiteralPath $componentDir -PathType Container) {
        $componentFiles = @(Get-ChildItem -LiteralPath $componentDir -File -Filter '*.tsx')
        foreach ($componentFile in $componentFiles) {
            $content = Get-Content -LiteralPath $componentFile.FullName -Raw -Encoding UTF8
            foreach ($match in [regex]::Matches($content, '(?m)^export\s+function\s+([A-Z][A-Za-z0-9_]*)')) {
                $name = $match.Groups[1].Value
                $used = $false
                foreach ($file in $webSrc) {
                    if ($file.FullName -eq $componentFile.FullName) { continue }
                    $rel = [IO.Path]::GetRelativePath($root, $file.FullName).Replace('\','/')
                    if ($rel -eq 'ui/design/components.tsx') { continue }
                    $text = Get-Content -LiteralPath $file.FullName -Raw -Encoding UTF8
                    if ($text -cmatch ('\b' + [regex]::Escape($name) + '\b')) {
                        $used = $true
                        break
                    }
                }
                if (-not $used) {
                    $rel = [IO.Path]::GetRelativePath($root, $componentFile.FullName).Replace('\','/')
                    $violations.Add("${rel}: 设计原语 $name 无生产调用方，请删除或先接到页面")
                }
            }
        }
    }
    return $violations
}

if ($SelfTest) {
    $temp = Join-Path ([IO.Path]::GetTempPath()) ('genshin-go-dead-code-' + [guid]::NewGuid().ToString('N'))
    try {
        New-Item -ItemType Directory -Force -Path (Join-Path $temp 'ui/inventory'), (Join-Path $temp 'ui/profile'), (Join-Path $temp 'ui/design/components'), (Join-Path $temp 'ui/probe') | Out-Null
        Set-Content -LiteralPath (Join-Path $temp 'ui/inventory/InventoryPage.tsx') -Value 'export function InventoryPage() {}' -Encoding UTF8
        Set-Content -LiteralPath (Join-Path $temp 'ui/inventory/workspace.ts') -Value 'const q = linkedSignal(() => 0);' -Encoding UTF8
        Set-Content -LiteralPath (Join-Path $temp 'ui/profile/RosterPanel.tsx') -Value 'export function RosterPanel() {}' -Encoding UTF8
        Set-Content -LiteralPath (Join-Path $temp 'ui/design/components/Probe.tsx') -Value 'export function Probe() { return null; }' -Encoding UTF8
        Set-Content -LiteralPath (Join-Path $temp 'ui/probe/ProbePage.tsx') -Value 'import { Probe } from "../design/components/Probe"; export function ProbePage() { return <Probe />; }' -Encoding UTF8
        $clean = Get-Violations $temp
        if ($clean.Count -ne 0) {
            throw "死代码守卫自测失败：干净样例应通过，实际：$($clean -join '; ')"
        }
        Add-Content -LiteralPath (Join-Path $temp 'ui/inventory/InventoryPage.tsx') -Value '// PresetsSection InventoryBrowser BodyText' -Encoding UTF8
        Set-Content -LiteralPath (Join-Path $temp 'ui/inventory/workspace.ts') -Value 'const q = linkedSignal(() => 0); const r = linkedSignal(() => 1);' -Encoding UTF8
        Set-Content -LiteralPath (Join-Path $temp 'ui/design/components/Dead.tsx') -Value 'export function DeadPrimitive() { return null; }' -Encoding UTF8
        $dirty = Get-Violations $temp
        if ($dirty.Count -lt 4) {
            throw "死代码守卫自测失败：脏样例应命中 PresetsSection、linkedSignal、已删除原语与零使用设计原语规则（实际 $($dirty.Count) 项）"
        }
        Write-Host '死代码守卫离线自测通过'
        return
    } finally {
        if (Test-Path -LiteralPath $temp) { Remove-Item -LiteralPath $temp -Recurse -Force }
    }
}

$root = Get-RepoRoot
$violations = Get-Violations $root
if ($violations.Count -gt 0) {
    $violations | ForEach-Object { Write-Host $_ }
    throw "检测到 $($violations.Count) 处死代码/规模回归；先读 docs/architecture/inventory-workspace.md、docs/architecture/seams.md 与 docs/agents/seam-review-checklist.md，拆分/删除死代码并保持共享设计原语有生产调用方"
}
Write-Host '死代码与规模守卫通过（InventoryPage 薄入口 / 单一 linkedSignal / RosterPanel 无 PresetsSection / 无零使用或已删除设计原语）'
exit 0
