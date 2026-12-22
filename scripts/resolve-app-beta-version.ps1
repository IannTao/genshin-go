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
    # Stable derivation and unified date version validation.
    Assert-SelfTestEqual (
        Get-NextAppStableVersion -StableVersion '1.0.6' -Date '20261223'
    ) '1.1.0-20261223' '旧稳定版过渡到当日 1.1.0 日期版本'
    Assert-SelfTestEqual (
        Get-NextAppStableVersion -Date '20261223'
    ) '1.1.0-20261223' '无稳定版清单时自动推导当日稳定版'
    Assert-SelfTestEqual (
        Get-NextAppStableVersion -StableVersion '1.1.0-20261223' -Date '20261223'
    ) '1.1.0-20261223.2' '同日稳定版重跑从 .2 开始'
    Assert-SelfTestEqual (
        Get-NextAppStableVersion -StableVersion '1.1.0-20261223.2' -Date '20261223'
    ) '1.1.0-20261223.3' '同日多次稳定版重跑递增'
    Assert-SelfTestEqual (
        Get-NextAppStableVersion -StableVersion '1.1.0-20261223.3' -Date '20261224'
    ) '1.1.0-20261224' '稳定版跨日归零序号'
    Assert-SelfTestEqual (
        Get-NextAppStableVersion -StableVersion '1.1.0-20261225' -Date '20261222'
    ) '1.1.0-20261225.2' '稳定版已有更晚日期时基于更晚日期递增'
    Assert-SelfTestEqual (
        Get-NextAppStableVersion -StableVersion '1.1.0-20261225.4' -Date '20261222'
    ) '1.1.0-20261225.5' '稳定版更晚日期已有序号时继续递增'

    Assert-AppDateVersion -Version '1.1.0-20261223' -Channel stable
    Assert-AppDateVersion -Version '1.1.0-20261223.2' -Channel stable
    Assert-AppDateVersion -Version '1.1.0-20261223.1' -Channel beta
    Assert-SelfTestThrows {
        Assert-AppDateVersion -Version '1.1.0-20261223' -Channel beta
    } '体验版必须带日期序号'
    Assert-SelfTestThrows {
        Assert-AppDateVersion -Version '1.0.6' -Channel stable
    } '稳定版拒绝旧版本号'
    Assert-SelfTestThrows {
        Assert-AppDateVersion -Version '1.1.0-2026122' -Channel stable
    } '拒绝非法日期长度'
    Assert-SelfTestThrows {
        Assert-AppDateVersion -Version '1.1.0-20261223.0' -Channel stable
    } '拒绝零序号'
    Assert-SelfTestThrows {
        Assert-AppDateVersion -Version '1.1.0-20261223.01' -Channel beta
    } '拒绝带前导零序号'
    Assert-SelfTestThrows {
        Assert-AppDateVersion -Version '1.1.0-20261399' -Channel stable
    } '拒绝非法日历日期'
    Assert-SelfTestThrows {
        Get-NextAppStableVersion -StableVersion '1.1.0-20261223' -Date '20261399'
    } '稳定版推导拒绝非法日期'
    Assert-SelfTestThrows {
        Get-NextAppStableVersion -StableVersion '1.1.0-beta.1' -Date '20261223'
    } '稳定版推导拒绝预发布现有版本'
    Assert-SelfTestThrows {
        Get-NextAppStableVersion -StableVersion '1.1.0' -Date '20261223'
    } '稳定版推导拒绝固定前缀正式版'

    # Beta derivation: transition, same-day ordering, reruns, cross-day and later dates.
    Assert-SelfTestEqual (
        Get-NextAppBetaVersion -StableVersion '1.0.6' -BetaVersion '1.0.7-beta.20261222.1' -Date '20261223'
    ) '1.1.0-20261223.1' '1.0.6 与旧体验版平滑过渡到 1.1.0 日期版本'
    Assert-SelfTestEqual (
        Get-NextAppBetaVersion -StableVersion '1.0.6' -BetaVersion '1.0.1-beta.20261215.1' -Date '20261222'
    ) '1.1.0-20261222.1' '低体验版切换到固定前缀日期版本'
    Assert-SelfTestEqual (
        Get-NextAppBetaVersion -StableVersion '1.0.6' -BetaVersion '1.0.7-beta.20261225.4' -Date '20261222'
    ) '1.1.0-20261222.1' '旧体验版日期不影响固定前缀过渡基准'
    Assert-SelfTestEqual (
        Get-NextAppBetaVersion -StableVersion '1.0.6' -Date '20261222'
    ) '1.1.0-20261222.1' '首次体验版发布'
    Assert-SelfTestEqual (
        Get-NextAppBetaVersion -StableVersion '1.1.0-20261223' -Date '20261223'
    ) '1.1.0-20261223.1' '同日稳定版后发体验版为 .1'
    Assert-SelfTestEqual (
        Get-NextAppBetaVersion -StableVersion '1.1.0-20261223' -BetaVersion '1.1.0-20261223.1' -Date '20261223'
    ) '1.1.0-20261223.2' '同日多次体验版 .2'
    Assert-SelfTestEqual (
        Get-NextAppBetaVersion -StableVersion '1.1.0-20261223' -BetaVersion '1.1.0-20261223.2' -Date '20261223'
    ) '1.1.0-20261223.3' '同日多次体验版 .3'
    Assert-SelfTestEqual (
        Get-NextAppBetaVersion -StableVersion '1.1.0-20261223.2' -BetaVersion '1.1.0-20261223.1' -Date '20261223'
    ) '1.1.0-20261223.3' '同日稳定版 .2 后体验版继续高于稳定版'
    Assert-SelfTestEqual (
        Get-NextAppBetaVersion -StableVersion '1.1.0-20261223' -BetaVersion '1.1.0-20261223.3' -Date '20261224'
    ) '1.1.0-20261224.1' '跨日递增并重置序号'
    Assert-SelfTestEqual (
        Get-NextAppBetaVersion -StableVersion '1.0.6' -BetaVersion '1.1.0-20261225.4' -Date '20261222'
    ) '1.1.0-20261225.5' '已有更晚日期体验版时基于较晚日期递增'
    Assert-SelfTestEqual (
        Get-NextAppBetaVersion -StableVersion '1.1.0-20261224' -BetaVersion '1.1.0-20261223.1' -Date '20261223'
    ) '1.1.0-20261224.1' '稳定版日期更晚时基于稳定版较晚日期'
    Assert-SelfTestEqual (
        Get-NextAppBetaVersion -StableVersion '1.1.0-20261225.6' -BetaVersion '1.1.0-20261225.4' -Date '20261222'
    ) '1.1.0-20261225.7' '稳定版同日均含序号时取较高者递增'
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
        Get-NextAppBetaVersion -StableVersion '1.0.6' -BetaVersion '1.1.0-beta.20261220.1' -Date '20261222'
    } '固定前缀下未知体验版预发布格式被拒绝'
    Assert-SelfTestThrows {
        Get-NextAppBetaVersion -StableVersion '1.1.0' -Date '20261222'
    } '固定前缀正式稳定版无法被日期体验版超越'

    $skip = Resolve-AppBetaRelease -StableVersion '1.1.0-20261223' -BetaVersion '1.1.0-20261223.1' `
        -Date '20261223' -CurrentCommit 'abc123' -LastPublishedCommit 'abc123'
    Assert-SelfTestEqual $skip.Publish $false '无新提交且 beta 领先时跳过'
    Assert-SelfTestEqual $skip.Version '1.1.0-20261223.2' '跳过时仍可推导下一版本'

    $legacySkip = Resolve-AppBetaRelease -StableVersion '1.0.6' -BetaVersion '1.0.7-beta.20261222.1' `
        -Date '20261223' -CurrentCommit 'abc123' -LastPublishedCommit 'abc123'
    Assert-SelfTestEqual $legacySkip.Publish $false '旧版本线无新提交时沿用 source-commit 跳过'
    Assert-SelfTestEqual $legacySkip.Version '1.1.0-20261223.1' '跳过时仍推导过渡后的版本'

    $forced = Resolve-AppBetaRelease -StableVersion '1.0.6' -BetaVersion '1.0.7-beta.20261222.1' `
        -Date '20261223' -CurrentCommit 'abc123' -LastPublishedCommit 'abc123' -Force
    Assert-SelfTestEqual $forced.Publish $true 'force 强制发布'
    Assert-SelfTestEqual $forced.Version '1.1.0-20261223.1' '强制发布版本为日期版本 .1'

    $newCommit = Resolve-AppBetaRelease -StableVersion '1.1.0-20261223' -BetaVersion '1.1.0-20261223.1' `
        -Date '20261223' -CurrentCommit 'def456' -LastPublishedCommit 'abc123'
    Assert-SelfTestEqual $newCommit.Publish $true 'main 有新提交时发布'
    Assert-SelfTestEqual $newCommit.Version '1.1.0-20261223.2' '新提交发布同日递增'

    $noMarker = Resolve-AppBetaRelease -StableVersion '1.1.0-20261223' -BetaVersion '1.1.0-20261223.1' `
        -Date '20261223' -CurrentCommit 'abc123' -LastPublishedCommit ''
    Assert-SelfTestEqual $noMarker.Publish $true '缺少标记时首次补发'

    $stableCaughtUp = Resolve-AppBetaRelease -StableVersion '1.1.0-20261223.2' -BetaVersion '1.1.0-20261223.1' `
        -Date '20261223' -CurrentCommit 'abc123' -LastPublishedCommit 'abc123'
    Assert-SelfTestEqual $stableCaughtUp.Publish $true '稳定版追上时即使无新提交也补发'
    Assert-SelfTestEqual $stableCaughtUp.Version '1.1.0-20261223.3' '补发到严格高于稳定版的日期序号'

    $firstBeta = Resolve-AppBetaRelease -StableVersion '1.0.6' -BetaVersion '' `
        -Date '20261222' -CurrentCommit 'abc123' -LastPublishedCommit ''
    Assert-SelfTestEqual $firstBeta.Publish $true '无体验版清单时首次发布'
    Assert-SelfTestTrue ($firstBeta.Version -eq '1.1.0-20261222.1') '首次发布版本'

    Write-Host '体验版版本解析与发布判定自测通过'
    exit 0
}

if ([string]::IsNullOrWhiteSpace($StableVersion)) {
    throw '缺少稳定版版本（-StableVersion）'
}

Resolve-AppBetaRelease -StableVersion $StableVersion -BetaVersion $BetaVersion -Date $Date `
    -CurrentCommit $CurrentCommit -LastPublishedCommit $LastPublishedCommit -Force:$Force
