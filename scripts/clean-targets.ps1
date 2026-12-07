#requires -Version 7.2
[CmdletBinding()]
param(
    [string[]]$Worktree = @(),
    [switch]$Apply
)

$ErrorActionPreference = 'Stop'

# Keep Chinese output readable in Windows terminals.
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)

function Get-WorktreeEntries {
    $entries = [Collections.Generic.List[object]]::new()
    $current = $null
    foreach ($line in (git worktree list --porcelain)) {
        if ($line.StartsWith('worktree ')) {
            if ($null -ne $current) { $entries.Add($current) }
            $current = [pscustomobject]@{
                Path   = $line.Substring('worktree '.Length)
                Branch = '(detached)'
            }
        } elseif ($null -ne $current -and $line.StartsWith('branch refs/heads/')) {
            $current.Branch = $line.Substring('branch refs/heads/'.Length)
        }
    }
    if ($null -ne $current) { $entries.Add($current) }
    return $entries
}

function Get-NormalizedPath([string]$Path) {
    return [IO.Path]::TrimEndingDirectorySeparator([IO.Path]::GetFullPath($Path))
}

function Get-DirectoryBytes([string]$Path) {
    if (-not (Test-Path -LiteralPath $Path -PathType Container)) { return [long]0 }
    $measure = Get-ChildItem -LiteralPath $Path -Recurse -Force -File -ErrorAction SilentlyContinue |
        Measure-Object -Property Length -Sum
    if ($null -eq $measure.Sum) { return [long]0 }
    return [long]$measure.Sum
}

Push-Location (Join-Path $PSScriptRoot '..')
try {
    $worktrees = @(Get-WorktreeEntries)
    if ($worktrees.Count -eq 0) { throw '未读取到 git worktree 列表' }

    $mainPath = Get-NormalizedPath $worktrees[0].Path
    $currentPath = Get-NormalizedPath (git rev-parse --show-toplevel)

    $known = @{}
    foreach ($wt in $worktrees) {
        $path = Get-NormalizedPath $wt.Path
        $known[$path] = [pscustomobject]@{
            Path   = $path
            Branch = $wt.Branch
            Bytes  = Get-DirectoryBytes (Join-Path $path 'target')
        }
    }

    if ($Apply) {
        if ($Worktree.Count -eq 0) {
            throw '带 -Apply 时必须用 -Worktree 指定要清理的工作区（可重复），先用 ./scripts/target-usage.ps1 确认。'
        }
        if (-not [string]::IsNullOrWhiteSpace($env:CARGO_TARGET_DIR)) {
            throw "检测到 CARGO_TARGET_DIR=$env:CARGO_TARGET_DIR；cargo clean 会清理该共享目录而不是工作区自身的 target/，已拒绝执行。"
        }
    }

    $requested = [Collections.Generic.HashSet[string]]::new([StringComparer]::OrdinalIgnoreCase)
    foreach ($item in $Worktree) {
        $resolved = Resolve-Path -LiteralPath $item -ErrorAction Stop
        $path = Get-NormalizedPath $resolved.Path
        if ($path -eq $mainPath) {
            throw "拒绝清理主检出：$path"
        }
        if ($path -eq $currentPath) {
            throw "拒绝清理当前正在使用的工作区：$path"
        }
        if (-not $known.ContainsKey($path)) {
            throw "不是 git worktree 列表中的工作区：$path"
        }
        if (-not $requested.Contains($path)) { $requested.Add($path) }
    }

    $candidates = [Collections.Generic.List[object]]::new()
    foreach ($entry in $known.Values) {
        if ($entry.Path -eq $mainPath -or $entry.Path -eq $currentPath) { continue }
        if ($Worktree.Count -gt 0 -and -not $requested.Contains($entry.Path)) { continue }
        if (-not (Test-Path -LiteralPath (Join-Path $entry.Path 'target') -PathType Container)) { continue }
        $candidates.Add($entry)
    }
    $candidates = @($candidates | Sort-Object -Property Bytes -Descending)

    if ($candidates.Count -eq 0) {
        Write-Host '没有可清理的 target/（已排除主检出与当前工作区）。'
        return
    }

    if (-not $Apply) {
        Write-Host '可清理的工作区（dry-run，不删除任何内容）：'
        foreach ($candidate in $candidates) {
            Write-Host ("{0,9:N2} GB  {1}  ({2})" -f ($candidate.Bytes / 1GB), $candidate.Path, $candidate.Branch)
        }
        Write-Host '确认工作区不再使用后，执行：./scripts/clean-targets.ps1 -Apply -Worktree <路径>（可重复 -Worktree）。'
        Write-Host '主检出与当前正在使用的工作区始终跳过。'
        return
    }

    Write-Host '将执行 cargo clean 并删除以下 target/：'
    $planned = [long]0
    foreach ($candidate in $candidates) {
        Write-Host ("{0,9:N2} GB  {1}" -f ($candidate.Bytes / 1GB), $candidate.Path)
        $planned += $candidate.Bytes
    }
    Write-Host ("合计 {0:N2} GB" -f ($planned / 1GB))

    foreach ($candidate in $candidates) {
        Write-Host ("清理 {0}" -f $candidate.Path)
        Push-Location -LiteralPath $candidate.Path
        try {
            cargo clean
            if ($LASTEXITCODE -ne 0) { throw "cargo clean 失败（退出码 $LASTEXITCODE）：$($candidate.Path)" }
        } finally {
            Pop-Location
        }
        $remaining = Get-DirectoryBytes (Join-Path $candidate.Path 'target')
        Write-Host ("已清理，剩余 target {0:N2} GB：{1}" -f ($remaining / 1GB), $candidate.Path)
    }
} finally {
    Pop-Location
}
