#requires -Version 7.2
<#
.SYNOPSIS
    以只读方式对运行中的国服原神执行 agent 实机快照验证。

.DESCRIPTION
    这是 crates/agent/src/live 的 live_ro_verify_running_process 集成测试包装脚本：
    仅以 PROCESS_VM_READ | PROCESS_QUERY_INFORMATION 打开游戏进程并读取内存，
    零注入、零写入、不联网。需要管理员 PowerShell 与已登录大世界的 7.2.0 客户端。

.PARAMETER ProcessName
    游戏进程名，默认 YuanShen。

.PARAMETER OutDir
    快照输出目录，默认 %TEMP%。

.EXAMPLE
    pwsh -NoProfile -File scripts/verify-game-live.ps1
#>
[CmdletBinding()]
param(
    [string]$ProcessName = 'YuanShen',
    [string]$OutDir = $env:TEMP
)

$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)

$identity = [Security.Principal.WindowsIdentity]::GetCurrent()
$principal = [Security.Principal.WindowsPrincipal]::new($identity)
if (-not $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
    throw '请在管理员 PowerShell 中运行：只读打开游戏进程需要管理员权限。'
}

$process = Get-Process -Name $ProcessName -ErrorAction SilentlyContinue | Select-Object -First 1
if ($null -eq $process) {
    throw "未找到进程 $ProcessName。请先启动国服原神并登录到大世界，再重新运行。"
}

$env:GENSHIN_GO_RO_PID = [string]$process.Id
$env:GENSHIN_GO_RO_OUT_DIR = [IO.Path]::GetFullPath($OutDir)
Push-Location (Join-Path $PSScriptRoot '..')
try {
    Write-Host ("只读验证 PID {0}，输出目录 {1}" -f $process.Id, $env:GENSHIN_GO_RO_OUT_DIR)
    cargo test --locked -p genshin-go-agent -- --ignored --nocapture live_ro_verify_running_process
    if ($LASTEXITCODE -ne 0) {
        throw "live_ro_verify_running_process 失败（退出码 $LASTEXITCODE）"
    }
}
finally {
    Pop-Location
}

Write-Host ("完成：{0}\{1}" -f $env:GENSHIN_GO_RO_OUT_DIR, 'genshin_go_ro_live_verify.json')
Write-Host ("      {0}\{1}" -f $env:GENSHIN_GO_RO_OUT_DIR, 'genshin_go_ro_live_verify.txt')
