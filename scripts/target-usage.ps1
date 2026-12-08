#requires -Version 7.2
[CmdletBinding()]
param()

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

    $rows = foreach ($worktree in $worktrees) {
        $path = Get-NormalizedPath $worktree.Path
        $targetPath = Join-Path $path 'target'
        $targetExists = Test-Path -LiteralPath $targetPath -PathType Container
        $bytes = if ($targetExists) { Get-DirectoryBytes $targetPath } else { [long]0 }
        $flags = [Collections.Generic.List[string]]::new()
        if ($path -eq $mainPath) { $flags.Add('主检出') }
        if ($path -eq $currentPath) { $flags.Add('当前工作区') }
        if (-not $targetExists) { $flags.Add('无 target') }
        [pscustomobject]@{
            Path   = $path
            Branch = $worktree.Branch
            Bytes  = $bytes
            Flags  = ($flags -join '，')
        }
    }

    $rows = @($rows | Sort-Object -Property Bytes -Descending)
    $total = [long]0
    foreach ($row in $rows) { $total += $row.Bytes }

    Write-Host '各 worktree 的 target/ 占用（按大小降序）'
    foreach ($row in $rows) {
        $suffix = if ([string]::IsNullOrEmpty($row.Flags)) { '' } else { "  [$($row.Flags)]" }
        Write-Host ("{0,9:N2} GB  {1}  ({2}){3}" -f ($row.Bytes / 1GB), $row.Path, $row.Branch, $suffix)
    }
    Write-Host ("合计：{0:N2} GB（{1} 个 worktree）" -f ($total / 1GB), $rows.Count)
    Write-Host '本脚本只读，不删除任何内容；清理前先用 ./scripts/clean-targets.ps1 预览，再对不再使用的工作区加 -Apply。'
} finally {
    Pop-Location
}
