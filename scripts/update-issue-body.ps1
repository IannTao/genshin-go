#requires -Version 7.2
param(
    [Parameter(Mandatory)]
    [int]$Issue,
    [string]$Repo = 'IannTao/genshin-go',
    [string]$Export,
    [string]$BodyFile,
    [string[]]$Tick = @(),
    [switch]$DryRun
)

$ErrorActionPreference = 'Stop'

# 直接 `gh ... | Out-File` 会按本地代码页解码 gh 的 UTF-8 输出，中文正文会被写成乱码。
# 本脚本在设置 UTF-8 控制台编码后读取，并以 UTF-8 body 文件回写，最后回读校验。
function Read-IssueBody([int]$Number, [string]$Repository) {
    $previous = [Console]::OutputEncoding
    [Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
    try {
        $lines = gh api "repos/$Repository/issues/$Number" --jq .body
        if ($LASTEXITCODE -ne 0) {
            throw "读取 Issue #$Number 正文失败（退出码 $LASTEXITCODE）"
        }
        return ($lines -join "`n")
    } finally {
        [Console]::OutputEncoding = $previous
    }
}

function Assert-UsableBody([string]$Body, [string]$Label) {
    if ([string]::IsNullOrWhiteSpace($Body)) {
        throw "$Label 为空，拒绝回写以保护 Issue 内容"
    }
    if ($Body.Contains([char]0xFFFD)) {
        throw "$Label 包含 U+FFFD 替换字符，可能已发生编码损坏"
    }
}

$body = Read-IssueBody -Number $Issue -Repository $Repo
Assert-UsableBody $body '当前正文'

foreach ($needle in $Tick) {
    $pattern = '(?m)^- \[ \] ([^\n]*' + [Regex]::Escape($needle) + '[^\n]*)'
    if ($body -notmatch $pattern) {
        throw "未找到包含「$needle」的未勾选验收项"
    }
    $body = $body -replace $pattern, '- [x] $1'
}

if (-not [string]::IsNullOrWhiteSpace($BodyFile)) {
    $body = [IO.File]::ReadAllText([IO.Path]::GetFullPath($BodyFile))
}
Assert-UsableBody $body '待发布正文'

if (-not [string]::IsNullOrWhiteSpace($Export)) {
    $target = [IO.Path]::GetFullPath($Export)
    $parent = [IO.Path]::GetDirectoryName($target)
    if ($parent) {
        New-Item -ItemType Directory -Force -Path $parent | Out-Null
    }
    [IO.File]::WriteAllText($target, $body, [Text.UTF8Encoding]::new($false))
    Write-Host "已导出待发布正文：$target"
}

if ($DryRun) {
    Write-Host "演练完成，未回写 Issue #$($Issue)（勾选 $($Tick.Count) 项）"
    return
}

$workspace = Join-Path ([IO.Path]::GetTempPath()) ('genshin-go-issue-body-' + [guid]::NewGuid())
New-Item -ItemType Directory -Path $workspace | Out-Null
try {
    $payload = Join-Path $workspace 'body.md'
    [IO.File]::WriteAllText($payload, $body, [Text.UTF8Encoding]::new($false))
    gh issue edit $Issue --repo $Repo --body-file $payload | Out-Null
    if ($LASTEXITCODE -ne 0) {
        throw "回写 Issue #$($Issue) 正文失败（退出码 $LASTEXITCODE）"
    }
} finally {
    Remove-Item -LiteralPath $workspace -Recurse -Force
}

$readback = Read-IssueBody -Number $Issue -Repository $Repo
Assert-UsableBody $readback '回读正文'
if ($readback.TrimEnd() -ne $body.TrimEnd()) {
    throw '回读正文与发布内容不一致，请检查正文是否包含被平台改写的格式'
}
foreach ($needle in $Tick) {
    $ticked = $readback
        -split "`n"
        | Where-Object { $_ -match '^- \[x\]' -and $_.Contains($needle) }
    if (-not $ticked) {
        throw "回读未确认已勾选：$needle"
    }
}

Write-Host "已更新 Issue #$($Issue) 正文并通过回读校验（勾选 $($Tick.Count) 项）"
