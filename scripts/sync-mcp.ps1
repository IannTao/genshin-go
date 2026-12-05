#requires -Version 7.2
<#
.SYNOPSIS
把 .agents/mcp.json 的权威 MCP 清单同步到各 agent 的配置落点。

.DESCRIPTION
唯一事实源：<仓库>/.agents/mcp.json
落点：
  - <仓库>/opencode.jsonc          opencode（含 opencode2 worker，项目级）
  - ~/.gemini/config/mcp_config.json        agy / Antigravity（该 CLI 的 MCP 配置只有用户级）
  - ~/.gemini/antigravity-cli/settings.json agy 权限白名单（追加 mcp(<server>/*)）

幂等：重复运行结果一致；只增改清单里的服务器，不删除其它已存在的条目。
生成文件带「请勿手改」标记，要改内容请改 .agents/mcp.json 后重跑本脚本。

.EXAMPLE
./scripts/sync-mcp.ps1
./scripts/sync-mcp.ps1 -WhatIfOnly
#>
param(
    [string]$AgyConfig = (Join-Path $HOME '.gemini/config/mcp_config.json'),
    [string]$AgySettings = (Join-Path $HOME '.gemini/antigravity-cli/settings.json'),
    [switch]$WhatIfOnly
)

$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)

$root = Split-Path -Parent $PSScriptRoot
$canonicalPath = Join-Path $root '.agents/mcp.json'
if (-not (Test-Path -LiteralPath $canonicalPath)) {
    throw "找不到权威清单：$canonicalPath"
}

$canonical = Get-Content -LiteralPath $canonicalPath -Raw | ConvertFrom-Json
$servers = $canonical.servers
$names = @($servers.PSObject.Properties.Name)
if ($names.Count -eq 0) { throw '权威清单里没有任何服务器。' }

function Write-File([string]$Path, [string]$Text) {
    if ($WhatIfOnly) {
        Write-Host "[would write] $Path"
        return
    }
    $dir = Split-Path -Parent $Path
    if ($dir -and -not (Test-Path -LiteralPath $dir)) { New-Item -ItemType Directory -Path $dir -Force | Out-Null }
    Set-Content -LiteralPath $Path -Value $Text -Encoding utf8NoBOM
    Write-Host "[written] $Path"
}

# ---------- 1. opencode 项目级配置 ----------
$opencodeServers = [ordered]@{}
foreach ($name in $names) {
    $server = $servers.$name
    if ($server.type -eq 'http') {
        $opencodeServers[$name] = [ordered]@{ type = 'remote'; url = $server.url }
    }
    elseif ($server.type -eq 'stdio') {
        $command = @($server.command) + @($server.args | Where-Object { $_ })
        $opencodeServers[$name] = [ordered]@{ type = 'local'; command = $command }
    }
    else {
        throw "服务器 $name 的 type 只能是 http 或 stdio。"
    }
}
$opencodeDoc = [ordered]@{
    '$schema' = 'https://opencode.ai/config.json'
    mcp       = [ordered]@{
        timeout = [ordered]@{ startup = 60000 }
        servers = $opencodeServers
    }
}
$opencodeJson = $opencodeDoc | ConvertTo-Json -Depth 10
$opencodeHeader = "// 本文件由 scripts/sync-mcp.ps1 从 .agents/mcp.json 生成，请勿手改。`n"
Write-File (Join-Path $root 'opencode.jsonc') ($opencodeHeader + $opencodeJson + "`n")

# ---------- 2. agy / Antigravity 的 MCP 配置（用户级） ----------
$agyDoc = $null
if (Test-Path -LiteralPath $AgyConfig) {
    $raw = Get-Content -LiteralPath $AgyConfig -Raw
    if ($raw.Trim()) { $agyDoc = $raw | ConvertFrom-Json }
}
if ($null -eq $agyDoc) { $agyDoc = [pscustomobject]@{ mcpServers = [pscustomobject]@{} } }

$agyServers = [ordered]@{}
if ($agyDoc.PSObject.Properties.Name -contains 'mcpServers' -and $agyDoc.mcpServers) {
    foreach ($prop in $agyDoc.mcpServers.PSObject.Properties) {
        $agyServers[$prop.Name] = $prop.Value
    }
}
foreach ($name in $names) {
    $server = $servers.$name
    if ($server.type -eq 'http') {
        $agyServers[$name] = [ordered]@{ url = $server.url; disabled = $false }
    }
    else {
        $agyServers[$name] = [ordered]@{
            command  = $server.command
            args     = @($server.args | Where-Object { $_ })
            disabled = $false
        }
    }
}
$agyOut = [ordered]@{ mcpServers = $agyServers }
Write-File $AgyConfig (($agyOut | ConvertTo-Json -Depth 10) + "`n")

# ---------- 3. agy 的权限白名单 ----------
if (Test-Path -LiteralPath $AgySettings) {
    $settingsRaw = Get-Content -LiteralPath $AgySettings -Raw
    if ($settingsRaw.Trim()) {
        $settings = $settingsRaw | ConvertFrom-Json
        $allow = @()
        if ($settings.PSObject.Properties.Name -contains 'permissions' -and $settings.permissions -and $settings.permissions.allow) {
            $allow = @($settings.permissions.allow)
        }
        $added = @()
        foreach ($name in $names) {
            $rule = "mcp($name/*)"
            if ($allow -notcontains $rule) {
                $allow += $rule
                $added += $rule
            }
        }
        if ($added.Count -gt 0) {
            if ($settings.PSObject.Properties.Name -contains 'permissions') {
                $settings.permissions | Add-Member -NotePropertyName allow -NotePropertyValue $allow -Force
            }
            else {
                $settings | Add-Member -NotePropertyName permissions -NotePropertyValue ([pscustomobject]@{ allow = $allow }) -Force
            }
            Write-File $AgySettings (($settings | ConvertTo-Json -Depth 12) + "`n")
        }
        else {
            Write-Host "[unchanged] $AgySettings（权限已包含全部 mcp(*)）"
        }
    }
}
else {
    Write-Host "[skip] 未找到 agy 设置文件：$AgySettings"
}

Write-Host ("同步完成：{0} 个 MCP 服务器（{1}）。" -f $names.Count, ($names -join '、'))
