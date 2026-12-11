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
