#requires -Version 7.2
# Resolve the next automatic beta version and decide whether a nightly release
# needs to publish. With -SelfTest it runs an offline case table and exits 0.

param(
    [string]$StableVersion,
    [string]$BetaVersion,
    [string]$Date,
    [string]$CurrentCommit,
    [string]$LastPublishedCommit,
    [switch]$Force,
    [switch]$SelfTest
)

$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)

. (Join-Path $PSScriptRoot 'semver.ps1')

function Resolve-AppBetaRelease {
    param(
        [Parameter(Mandatory = $true)]
        [string]$StableVersion,

        [string]$BetaVersion,

        [string]$Date,

        [string]$CurrentCommit,

        [string]$LastPublishedCommit,

        [switch]$Force
    )

    if ([string]::IsNullOrWhiteSpace($Date)) {
        $Date = [TimeZoneInfo]::ConvertTimeBySystemTimeZoneId(
            [DateTime]::UtcNow,
            'China Standard Time').ToString('yyyyMMdd')
    }
    if ([string]::IsNullOrWhiteSpace($StableVersion)) {
        throw '缺少稳定版版本'
    }

    $version = Get-NextAppBetaVersion -StableVersion $StableVersion -BetaVersion $BetaVersion -Date $Date
    $betaAhead = $false
    if (-not [string]::IsNullOrWhiteSpace($BetaVersion)) {
        $betaAhead = (Compare-SemVer -Left $BetaVersion -Right $StableVersion) -gt 0
    }
    $sameCommit = -not [string]::IsNullOrWhiteSpace($CurrentCommit) -and
        -not [string]::IsNullOrWhiteSpace($LastPublishedCommit) -and
        $CurrentCommit.Trim() -eq $LastPublishedCommit.Trim()

    $publish = $Force.IsPresent -or (-not $sameCommit) -or (-not $betaAhead)
    if ($Force.IsPresent) {
        $reason = '已强制发布'
    } elseif ([string]::IsNullOrWhiteSpace($LastPublishedCommit)) {
        $reason = '缺少上次体验版 source-commit 标记'
    } elseif (-not $sameCommit) {
        $reason = 'main 有新提交'
    } elseif (-not $betaAhead) {
        $reason = '当前体验版版本不高于稳定版，需要补发'
    } else {
        $reason = 'main 无新提交且体验版版本仍高于稳定版，跳过'
    }

    [pscustomobject]@{
        Publish        = [bool]$publish
        Version        = $version
        Reason         = $reason
        StableVersion  = $StableVersion
        BetaVersion    = $BetaVersion
        Date           = $Date
        Force          = [bool]$Force.IsPresent
        CurrentCommit  = $CurrentCommit
        LastCommit     = $LastPublishedCommit
    }
}

function Assert-SelfTestEqual([object]$Actual, [object]$Expected, [string]$Label) {
    if ([string]$Actual -ne [string]$Expected) {
        throw "自测失败（$Label）：期望 $Expected，实际 $Actual"
    }
}

function Assert-SelfTestTrue([object]$Value, [string]$Label) {
    if (-not [bool]$Value) {
        throw "自测失败（$Label）：期望为真"
    }
}

function Assert-SelfTestThrows([scriptblock]$Action, [string]$Label) {
    $threw = $false
    try {
        & $Action | Out-Null
    } catch {
        $threw = $true
    }
    if (-not $threw) {
        throw "自测失败（$Label）：应当抛出错误"
    }
}

if ($SelfTest) {
    Assert-SelfTestEqual (
        Get-NextAppBetaVersion -StableVersion '1.0.6' -BetaVersion '1.0.1-beta.20261215.1' -Date '20261222'
    ) '1.0.7-beta.20261222.1' '低体验版切换到下一补丁'
    Assert-SelfTestEqual (
        Get-NextAppBetaVersion -StableVersion '1.0.6' -BetaVersion '1.0.7-beta.20261222.1' -Date '20261222'
    ) '1.0.7-beta.20261222.2' '同日重跑递增序号'
    Assert-SelfTestEqual (
        Get-NextAppBetaVersion -StableVersion '1.0.6' -BetaVersion '1.0.7-beta.20261222.1' -Date '20261223'
    ) '1.0.7-beta.20261223.1' '次日序号归一并递增日期'
    Assert-SelfTestEqual (
        Get-NextAppBetaVersion -StableVersion '1.0.6' -BetaVersion '1.0.7-beta.20261225.4' -Date '20261222'
    ) '1.0.7-beta.20261225.5' '现有体验版日期晚于今天'
    Assert-SelfTestEqual (
        Get-NextAppBetaVersion -StableVersion '1.0.6' -BetaVersion '1.1.0-beta.20261220.1' -Date '20261222'
    ) '1.1.0-beta.20261222.1' '体验版基线更高时沿用'
    Assert-SelfTestEqual (
        Get-NextAppBetaVersion -StableVersion '1.0.7' -BetaVersion '1.0.7-beta.20261222.2' -Date '20261223'
    ) '1.0.8-beta.20261223.1' '稳定版追上体验版基线'
    Assert-SelfTestEqual (
        Get-NextAppBetaVersion -StableVersion '1.0.6' -Date '20261222'
    ) '1.0.7-beta.20261222.1' '首次体验版发布'
    Assert-SelfTestThrows {
        Get-NextAppBetaVersion -StableVersion '1.0.7-beta.1' -Date '20261222'
    } '稳定版不接受预发布版本'
    Assert-SelfTestThrows {
        Get-NextAppBetaVersion -StableVersion '1.0.6' -BetaVersion '1.0.7-beta.20261222.1' -Date '20261399'
    } '非法日期被拒绝'
    Assert-SelfTestThrows {
        Get-NextAppBetaVersion -StableVersion '1.0.6' -BetaVersion 'not-semver' -Date '20261222'
    } '非法体验版版本被拒绝'
    Assert-SelfTestThrows {
        Get-NextAppBetaVersion -StableVersion '1.0.6' -BetaVersion '1.0.7-alpha.1' -Date '20261222'
    } '同基线未知预发布格式被拒绝'

    $skip = Resolve-AppBetaRelease -StableVersion '1.0.6' -BetaVersion '1.0.7-beta.20261222.1' `
        -Date '20261222' -CurrentCommit 'abc123' -LastPublishedCommit 'abc123'
    Assert-SelfTestEqual $skip.Publish $false '无新提交且 beta 领先时跳过'
    Assert-SelfTestEqual $skip.Version '1.0.7-beta.20261222.2' '跳过时仍可推导下一版本'

    $forced = Resolve-AppBetaRelease -StableVersion '1.0.6' -BetaVersion '1.0.7-beta.20261222.1' `
        -Date '20261222' -CurrentCommit 'abc123' -LastPublishedCommit 'abc123' -Force
    Assert-SelfTestEqual $forced.Publish $true 'force 强制发布'

    $newCommit = Resolve-AppBetaRelease -StableVersion '1.0.6' -BetaVersion '1.0.7-beta.20261222.1' `
        -Date '20261222' -CurrentCommit 'def456' -LastPublishedCommit 'abc123'
    Assert-SelfTestEqual $newCommit.Publish $true 'main 有新提交时发布'

    $noMarker = Resolve-AppBetaRelease -StableVersion '1.0.6' -BetaVersion '1.0.7-beta.20261222.1' `
        -Date '20261222' -CurrentCommit 'abc123' -LastPublishedCommit ''
    Assert-SelfTestEqual $noMarker.Publish $true '缺少标记时首次补发'

    $stableCaughtUp = Resolve-AppBetaRelease -StableVersion '1.0.7' -BetaVersion '1.0.7-beta.20261222.1' `
        -Date '20261223' -CurrentCommit 'abc123' -LastPublishedCommit 'abc123'
    Assert-SelfTestEqual $stableCaughtUp.Publish $true '稳定版追上时即使无新提交也补发'
    Assert-SelfTestEqual $stableCaughtUp.Version '1.0.8-beta.20261223.1' '补发到下一补丁'

    $firstBeta = Resolve-AppBetaRelease -StableVersion '1.0.6' -BetaVersion '' `
        -Date '20261222' -CurrentCommit 'abc123' -LastPublishedCommit ''
    Assert-SelfTestEqual $firstBeta.Publish $true '无体验版清单时首次发布'
    Assert-SelfTestTrue ($firstBeta.Version -eq '1.0.7-beta.20261222.1') '首次发布版本'

    Write-Host '体验版版本解析与发布判定自测通过'
    exit 0
}

if ([string]::IsNullOrWhiteSpace($StableVersion)) {
    throw '缺少稳定版版本（-StableVersion）'
}

Resolve-AppBetaRelease -StableVersion $StableVersion -BetaVersion $BetaVersion -Date $Date `
    -CurrentCommit $CurrentCommit -LastPublishedCommit $LastPublishedCommit -Force:$Force
