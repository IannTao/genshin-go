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

# Derives the next beta version from the stable manifest and the previous beta
# manifest: <next-patch>-beta.<yyyyMMdd>.<n>, strictly higher than both.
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

    $stableParts = ConvertTo-SemVerParts $StableVersion
    if ($stableParts.Prerelease -ne '') {
        throw "稳定版版本不能是预发布版本：$StableVersion"
    }

    $targetBase = "$($stableParts.Major).$($stableParts.Minor).$($stableParts.Patch + 1)"
    $targetDate = $Date
    $sequence = [long]1

    if (-not [string]::IsNullOrWhiteSpace($BetaVersion)) {
        $betaParts = ConvertTo-SemVerParts $BetaVersion
        $betaBase = "$($betaParts.Major).$($betaParts.Minor).$($betaParts.Patch)"
        if ((Compare-SemVer -Left $betaBase -Right $targetBase) -gt 0) {
            $targetBase = $betaBase
        }
        if ($betaBase -eq $targetBase) {
            $match = [regex]::Match($betaParts.Prerelease, '^beta\.(?<date>\d{8})\.(?<seq>\d+)$')
            if (-not $match.Success) {
                throw "体验版现有版本格式无法推导递增序号：$BetaVersion"
            }
            $existingDate = $match.Groups['date'].Value
            $existingSequence = [long]$match.Groups['seq'].Value
            if ([string]::CompareOrdinal($existingDate, $targetDate) -gt 0) {
                $targetDate = $existingDate
                $sequence = $existingSequence + 1
            } elseif ($existingDate -eq $targetDate) {
                $sequence = $existingSequence + 1
            }
        }
    }

    $candidate = "$targetBase-beta.$targetDate.$sequence"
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
            $candidate = "$targetBase-beta.$targetDate.$sequence"
        }
    }
    return $candidate
}
