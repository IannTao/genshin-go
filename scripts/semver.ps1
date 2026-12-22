# SemVer 2.0.0 helpers shared by the version check, set-version and the app
# release pipeline. Dot-source this file, then call Test-SemVer / Assert-SemVer /
# Compare-SemVer. Build metadata is accepted but ignored when comparing.

$script:SemVerPattern = '^(?<major>0|[1-9]\d*)\.(?<minor>0|[1-9]\d*)\.(?<patch>0|[1-9]\d*)(?:-(?<prerelease>(?:0|[1-9]\d*|\d*[A-Za-z-][0-9A-Za-z-]*)(?:\.(?:0|[1-9]\d*|\d*[A-Za-z-][0-9A-Za-z-]*))*))?(?:\+[0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*)?$'

function Test-SemVer([string]$Version) {
    if ([string]::IsNullOrWhiteSpace($Version)) { return $false }
    return [regex]::IsMatch($Version, $script:SemVerPattern)
}

function Assert-SemVer([string]$Version, [string]$Label = '版本号') {
    if (-not (Test-SemVer $Version)) {
        throw "$Label 不是合法 semver：$Version"
    }
}

function ConvertTo-SemVerParts([string]$Version) {
    $match = [regex]::Match($Version, $script:SemVerPattern)
    if (-not $match.Success) { throw "版本号不是合法 semver：$Version" }
    return @{
        Major      = [long]$match.Groups['major'].Value
        Minor      = [long]$match.Groups['minor'].Value
        Patch      = [long]$match.Groups['patch'].Value
        Prerelease = if ($match.Groups['prerelease'].Success) { $match.Groups['prerelease'].Value } else { '' }
    }
}

function Compare-SemVerPrerelease([string]$Left, [string]$Right) {
    if ($Left -eq $Right) { return 0 }
    # A release is newer than any prerelease of the same major.minor.patch.
    if ($Left -eq '') { return 1 }
    if ($Right -eq '') { return -1 }

    $leftParts = $Left.Split('.')
    $rightParts = $Right.Split('.')
    $shared = [Math]::Min($leftParts.Count, $rightParts.Count)
    for ($index = 0; $index -lt $shared; $index++) {
        $leftPart = $leftParts[$index]
        $rightPart = $rightParts[$index]
        $leftNumeric = $leftPart -match '^\d+$'
        $rightNumeric = $rightPart -match '^\d+$'
        if ($leftNumeric -and $rightNumeric) {
            $comparison = ([long]$leftPart).CompareTo([long]$rightPart)
        } elseif ($leftNumeric) {
            $comparison = -1
        } elseif ($rightNumeric) {
            $comparison = 1
        } else {
            $comparison = [string]::CompareOrdinal($leftPart, $rightPart)
        }
        if ($comparison -ne 0) { return [Math]::Sign($comparison) }
    }
    return [Math]::Sign($leftParts.Count - $rightParts.Count)
}

function Compare-SemVer([string]$Left, [string]$Right) {
    $leftParts = ConvertTo-SemVerParts $Left
    $rightParts = ConvertTo-SemVerParts $Right
    foreach ($field in @('Major', 'Minor', 'Patch')) {
        $comparison = $leftParts[$field].CompareTo($rightParts[$field])
        if ($comparison -ne 0) { return [Math]::Sign($comparison) }
    }
    return Compare-SemVerPrerelease $leftParts.Prerelease $rightParts.Prerelease
}

function Assert-SemVerDate([string]$Date) {
    $parsed = [datetime]::MinValue
    if ($Date -notmatch '^\d{8}$' -or -not [datetime]::TryParseExact(
            $Date,
            'yyyyMMdd',
            [Globalization.CultureInfo]::InvariantCulture,
            [Globalization.DateTimeStyles]::None,
            [ref]$parsed)) {
        throw "日期不是有效的 yyyyMMdd：$Date"
    }
}

# Unified app version line: a fixed 1.1.0 core with an Asia/Shanghai date
# (YYYYMMDD) and an optional same-day sequence. Stable releases use
# 1.1.0-YYYYMMDD (reruns .2, .3, ...); beta releases use 1.1.0-YYYYMMDD.N.
$script:AppVersionPrefix = '1.1.0'
$script:AppVersionPattern = '^1\.1\.0-(?<date>\d{8})(?:\.(?<sequence>[1-9]\d*))?$'

function ConvertTo-AppVersionParts([string]$Version) {
    $match = [regex]::Match($Version, $script:AppVersionPattern)
    if (-not $match.Success) {
        throw "版本号不符合应用日期版本规则（1.1.0-YYYYMMDD[.N]）：$Version"
    }
    $date = $match.Groups['date'].Value
    Assert-SemVerDate $date
    $hasSequence = $match.Groups['sequence'].Success
    $sequence = if ($hasSequence) { [long]$match.Groups['sequence'].Value } else { [long]0 }
    return @{
        Date        = $date
        HasSequence = [bool]$hasSequence
        Sequence    = $sequence
    }
}

function Assert-AppDateVersion {
    [CmdletBinding()]
    param(
        [Parameter(Mandatory = $true)]
        [string]$Version,

        [ValidateSet('stable', 'beta')]
        [string]$Channel = 'stable',

        [string]$Label = '版本号'
    )

    Assert-SemVer -Version $Version -Label $Label
    $parts = ConvertTo-AppVersionParts $Version
    if ($Channel -eq 'beta' -and -not $parts.HasSequence) {
        throw "$Label 不符合体验版日期版本规则（1.1.0-YYYYMMDD.N）：$Version"
    }
}

# Derives the next stable version 1.1.0-YYYYMMDD (reruns .2, .3, ...) from the
# current stable manifest, or returns the base date version on the legacy line.
function Get-NextAppStableVersion {
    [CmdletBinding()]
    param(
        [string]$StableVersion,

        [Parameter(Mandatory = $true)]
        [string]$Date
    )

    Assert-SemVerDate $Date
    $targetDate = $Date
    $nextSequence = [long]0

    if (-not [string]::IsNullOrWhiteSpace($StableVersion)) {
        Assert-SemVer -Version $StableVersion -Label '稳定版现有版本'
        $match = [regex]::Match($StableVersion, $script:AppVersionPattern)
        if ($match.Success) {
            $parts = ConvertTo-AppVersionParts $StableVersion
            $dateComparison = [string]::CompareOrdinal($parts.Date, $targetDate)
            if ($dateComparison -gt 0) {
                $targetDate = $parts.Date
                $nextSequence = if ($parts.HasSequence) { $parts.Sequence + 1 } else { [long]2 }
            } elseif ($dateComparison -eq 0) {
                $nextSequence = if ($parts.HasSequence) { $parts.Sequence + 1 } else { [long]2 }
            }
        } else {
            $stableParts = ConvertTo-SemVerParts $StableVersion
            if ($stableParts.Prerelease -ne '') {
                throw "稳定版版本不能是预发布版本：$StableVersion"
            }
            $stableCore = "$($stableParts.Major).$($stableParts.Minor).$($stableParts.Patch)"
            if ((Compare-SemVer -Left $stableCore -Right $script:AppVersionPrefix) -ge 0) {
                throw "稳定版现有版本高于固定前缀 1.1.0，无法推导日期版本：$StableVersion"
            }
        }
    }

    $candidate = if ($nextSequence -eq 0) {
        "$($script:AppVersionPrefix)-$targetDate"
    } else {
        "$($script:AppVersionPrefix)-$targetDate.$nextSequence"
    }
    if (-not (Test-SemVer $candidate)) {
        throw "推导出的稳定版版本不是合法 semver：$candidate"
    }
    if (-not [string]::IsNullOrWhiteSpace($StableVersion) -and
        (Compare-SemVer -Left $candidate -Right $StableVersion) -le 0) {
        throw "推导版本 $candidate 不高于稳定版现有版本 $StableVersion"
    }
    return $candidate
}

# Derives the next beta version 1.1.0-YYYYMMDD.N, strictly higher than both the
# stable manifest and the previous beta manifest. The date follows the later of
# today and the existing unified manifests, and the sequence increments on the
# same date so 1.1.0-D < 1.1.0-D.1 < 1.1.0-D.2 < 1.1.0-(D+1).
function Get-NextAppBetaVersion {
    [CmdletBinding()]
    param(
        [Parameter(Mandatory = $true)]
        [string]$StableVersion,

        [string]$BetaVersion,

        [Parameter(Mandatory = $true)]
        [string]$Date
    )

    Assert-SemVer -Version $StableVersion -Label '稳定版版本'
    if (-not [string]::IsNullOrWhiteSpace($BetaVersion)) {
        Assert-SemVer -Version $BetaVersion -Label '体验版现有版本'
    }
    Assert-SemVerDate $Date

    $stableMatch = [regex]::Match($StableVersion, $script:AppVersionPattern)
    $stableParts = $null
    if ($stableMatch.Success) {
        $stableParts = ConvertTo-AppVersionParts $StableVersion
    } else {
        $semverParts = ConvertTo-SemVerParts $StableVersion
        if ($semverParts.Prerelease -ne '') {
            throw "稳定版版本不能是预发布版本：$StableVersion"
        }
        $stableCore = "$($semverParts.Major).$($semverParts.Minor).$($semverParts.Patch)"
        if ((Compare-SemVer -Left $stableCore -Right $script:AppVersionPrefix) -ge 0) {
            throw "稳定版现有版本高于固定前缀 1.1.0，无法推导日期版本：$StableVersion"
        }
    }

    $betaParts = $null
    if (-not [string]::IsNullOrWhiteSpace($BetaVersion)) {
        $betaMatch = [regex]::Match($BetaVersion, $script:AppVersionPattern)
        if ($betaMatch.Success) {
            $betaParts = ConvertTo-AppVersionParts $BetaVersion
        } else {
            $semverParts = ConvertTo-SemVerParts $BetaVersion
            $betaCore = "$($semverParts.Major).$($semverParts.Minor).$($semverParts.Patch)"
            if ((Compare-SemVer -Left $betaCore -Right $script:AppVersionPrefix) -ge 0) {
                throw "体验版现有版本无法推导为固定前缀日期版本：$BetaVersion"
            }
        }
    }

    $targetDate = $Date
    if ($null -ne $stableParts -and [string]::CompareOrdinal($stableParts.Date, $targetDate) -gt 0) {
        $targetDate = $stableParts.Date
    }
    if ($null -ne $betaParts -and [string]::CompareOrdinal($betaParts.Date, $targetDate) -gt 0) {
        $targetDate = $betaParts.Date
    }

    [long]$maxExistingSequence = -1
    if ($null -ne $stableParts -and $stableParts.Date -eq $targetDate -and
        $stableParts.Sequence -gt $maxExistingSequence) {
        $maxExistingSequence = $stableParts.Sequence
    }
    if ($null -ne $betaParts -and $betaParts.Date -eq $targetDate -and
        $betaParts.Sequence -gt $maxExistingSequence) {
        $maxExistingSequence = $betaParts.Sequence
    }
    $sequence = if ($maxExistingSequence -lt 0) { [long]1 } else { $maxExistingSequence + 1 }

    $candidate = "$($script:AppVersionPrefix)-$targetDate.$sequence"
    if (-not (Test-SemVer $candidate)) {
        throw "推导出的体验版版本不是合法 semver：$candidate"
    }
    if ((Compare-SemVer -Left $candidate -Right $StableVersion) -le 0) {
        throw "推导版本 $candidate 不高于稳定版版本 $StableVersion"
    }
    if (-not [string]::IsNullOrWhiteSpace($BetaVersion)) {
        while ((Compare-SemVer -Left $candidate -Right $BetaVersion) -le 0) {
            $sequence += 1
            if ($sequence -gt 999999) {
                throw "无法推导严格高于 $BetaVersion 的体验版版本"
            }
            $candidate = "$($script:AppVersionPrefix)-$targetDate.$sequence"
        }
    }
    return $candidate
}
