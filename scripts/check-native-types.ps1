#requires -Version 7.2
<#
.SYNOPSIS
    Sync or verify the checked-in `genshin-go/native` TypeScript declarations.

.DESCRIPTION
    NSH generates `.nsh/types/genshin-go/native.d.ts` from Rust `#[derive(JsObject)]`
    types whenever an `nsh` command runs (for example `nsh check`). This script
    keeps the tracked snapshot `types/genshin-go-native.d.ts` in sync with that
    generated file. Root `tsconfig.json` extends `.nsh/tsconfig.json`, so `tsc`
    consumes `.nsh/types` directly; the tracked snapshot is the reviewable copy
    checked by the architecture guard and by `-Check`.

    -Sync copies the freshly generated `.nsh/types` file into the tracked snapshot.
    -Check (default) fails when `.nsh/types` is missing or the tracked snapshot is
    stale compared with it.
    -RunNsh runs `nsh check` first to refresh `.nsh/types` (and validates the Rust
    contract plus TypeScript type check in the same step).

.PARAMETER Sync
    Update `types/genshin-go-native.d.ts` from `.nsh/types/genshin-go/native.d.ts`.

.PARAMETER Check
    Fail when the tracked snapshot differs from the generated declaration.

.PARAMETER RunNsh
    Run `nsh check` before reading the generated declaration.

.EXAMPLE
    nsh check
    ./scripts/check-native-types.ps1 -Sync

.EXAMPLE
    ./scripts/check-native-types.ps1 -Check -RunNsh
#>
param(
    [switch]$Sync,
    [switch]$Check,
    [switch]$RunNsh
)

$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)

if (-not $Sync -and -not $Check) {
    $Check = $true
}
if ($Sync -and $Check) {
    throw '参数 -Sync 与 -Check 互斥：请选择同步生成物或校验生成物'
}

$root = Split-Path -Parent $PSScriptRoot
$generatedPath = Join-Path $root '.nsh/types/genshin-go/native.d.ts'
$snapshotPath = Join-Path $root 'types/genshin-go-native.d.ts'

if ($RunNsh) {
    Push-Location $root
    try {
        & nsh check
        if ($LASTEXITCODE -ne 0) {
            throw "nsh check 失败（退出码 $LASTEXITCODE）"
        }
    } finally {
        Pop-Location
    }
}

if (-not (Test-Path -LiteralPath $generatedPath -PathType Leaf)) {
    throw "缺少生成的类型声明：$generatedPath；请先运行 nsh check"
}

$generated = ((Get-Content -LiteralPath $generatedPath -Raw -Encoding UTF8) -replace "`r`n", "`n")
if ($Sync) {
    $parent = Split-Path -Parent $snapshotPath
    if (-not (Test-Path -LiteralPath $parent -PathType Container)) {
        New-Item -ItemType Directory -Path $parent -Force | Out-Null
    }
    [IO.File]::WriteAllText($snapshotPath, $generated, [Text.UTF8Encoding]::new($false))
    Write-Host "已同步生成类型声明到 types/genshin-go-native.d.ts"
    exit 0
}

if (-not (Test-Path -LiteralPath $snapshotPath -PathType Leaf)) {
    throw "缺少已提交的生成类型声明：$snapshotPath；请运行 ./scripts/check-native-types.ps1 -Sync"
}
$snapshot = ((Get-Content -LiteralPath $snapshotPath -Raw -Encoding UTF8) -replace "`r`n", "`n")
if ($snapshot -cne $generated) {
    throw 'types/genshin-go-native.d.ts 已过期；请运行 nsh check 后执行 ./scripts/check-native-types.ps1 -Sync，并将生成物一并提交'
}
Write-Host '生成类型声明与当前 Rust JsObject 契约一致'
