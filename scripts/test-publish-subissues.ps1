#requires -Version 7.2
# Offline verification for publish-subissues.ps1 without GitHub credentials or network.
$ErrorActionPreference = 'Stop'

$work = Join-Path ([IO.Path]::GetTempPath()) ('genshin-go-subissues-' + [guid]::NewGuid())
$null = New-Item -ItemType Directory -Path $work -Force

function Assert-Equal {
    param($Actual, $Expected, [string]$Message)
    if ($Actual -cne $Expected) {
        throw "$Message (expected '$Expected', got '$Actual')"
    }
}

function Get-FlagValue {
    param([object[]]$Items, [string]$Flag)
    for ($i = 0; $i -lt $Items.Length - 1; $i++) {
        if ("$($Items[$i])" -eq $Flag) {
            return "$($Items[$i + 1])"
        }
    }
    $null
}

$mock = @{
    issues = @{
        59 = @{
            number   = 59
            id       = 1059
            state    = 'OPEN'
            title    = 'Spec #59'
            url      = 'https://github.com/IannTao/genshin-go/issues/59'
            body     = 'Parent spec body'
            labels   = @(@{ name = 'ready-for-agent' })
            comments = @()
        }
    }
    subIssues            = [Collections.Generic.List[int]]::new()
    blockedBy            = @{}
    nextNum              = 60
    failAfterFirstCreate = $true
}

function gh {
    $global:LASTEXITCODE = 0
    if ($args[0] -eq 'issue' -and $args[1] -eq 'view') {
        $num = [int]$args[2]
        if (-not $mock.issues.ContainsKey($num)) {
            $global:LASTEXITCODE = 1
            return
        }
        ConvertTo-Json -InputObject $mock.issues[$num] -Depth 5 -Compress
        return
    }
    if ($args[0] -eq 'issue' -and $args[1] -eq 'create') {
        $title = Get-FlagValue $args '--title'
        $bodyFile = Get-FlagValue $args '--body-file'
        $label = Get-FlagValue $args '--label'
        $parent = [int](Get-FlagValue $args '--parent')
        foreach ($existing in $mock.issues.Values) {
            if ($existing.title -ceq $title) {
                throw "Duplicate issue created: $title"
            }
        }
        $num = $mock.nextNum
        $mock.nextNum++
        $url = "https://github.com/IannTao/genshin-go/issues/$num"
        $mock.issues[$num] = @{
            number   = $num
            id       = 1000 + $num
            state    = 'OPEN'
            title    = $title
            url      = $url
            body     = (Get-Content -LiteralPath $bodyFile -Raw)
            labels   = @(@{ name = $label })
            comments = @()
        }
        if ($parent -eq 59 -and ($num -notin $mock.subIssues)) {
            $mock.subIssues.Add($num)
        }
        $url
        if ($mock.failAfterFirstCreate) {
            $mock.failAfterFirstCreate = $false
            throw 'Simulated mid-batch interruption after creating first sub-issue'
        }
        return
    }
    if ($args[0] -eq 'issue' -and $args[1] -eq 'edit') {
        $num = [int]$args[2]
        $issue = $mock.issues[$num]
        $newTitle = Get-FlagValue $args '--title'
        $bodyFile = Get-FlagValue $args '--body-file'
        $addLabel = Get-FlagValue $args '--add-label'
        if ($newTitle) { $issue.title = $newTitle }
        if ($bodyFile) { $issue.body = Get-Content -LiteralPath $bodyFile -Raw }
        if ($addLabel -and ($addLabel -notin @($issue.labels | ForEach-Object { $_.name }))) {
            $issue.labels += @{ name = $addLabel }
        }
        return
    }
    if ($args[0] -eq 'api') {
        $path = [string]($args | Where-Object { "$_" -like 'repos/*' } | Select-Object -First 1)
        if ($path -like '*?state=all*') {
            foreach ($issue in $mock.issues.Values) {
                $row = @{
                    number = $issue.number
                    id     = $issue.id
                    title  = $issue.title
                    body   = $issue.body
                    state  = $issue.state.ToLowerInvariant()
                    labels = @($issue.labels | ForEach-Object { $_.name })
                }
                ConvertTo-Json -InputObject $row -Depth 4 -Compress
            }
            return
        }
        if ($path -like '*/issues/59/sub_issues*') {
            if ($args -contains 'POST') {
                $subId = [int](Get-FlagValue $args '-F').Split('=')[1] - 1000
                if ($subId -notin $mock.subIssues) { $mock.subIssues.Add($subId) }
                return
            }
            foreach ($num in $mock.subIssues) {
                [string]$num
            }
            return
        }
        if ($path -match '/issues/(\d+)/dependencies/blocked_by') {
            $targetNum = [int]$Matches[1]
            if (-not $mock.blockedBy.ContainsKey($targetNum)) {
                $mock.blockedBy[$targetNum] = [Collections.Generic.List[int]]::new()
            }
            if ($args -contains 'POST') {
                $depNum = [int](Get-FlagValue $args '-F').Split('=')[1] - 1000
                if ($depNum -notin $mock.blockedBy[$targetNum]) {
                    $mock.blockedBy[$targetNum].Add($depNum)
                }
                return
            }
            foreach ($depNum in $mock.blockedBy[$targetNum]) {
                ConvertTo-Json -InputObject @{ number = $depNum; id = 1000 + $depNum } -Compress
            }
            return
        }
        if ($path -match '/issues/(\d+)$') {
            [string](1000 + [int]$Matches[1])
            return
        }
        throw "Unexpected gh api call: $($args -join ' ')"
    }
    throw "Unexpected gh call: $($args -join ' ')"
}

try {
    $planPath = Join-Path $work 'plan.json'
    [IO.File]::WriteAllText((Join-Path $work 't1.md'), "## Parent`n`nhttps://github.com/IannTao/genshin-go/issues/59`n`n- [ ] Step A`n- [ ] Step B`n", [Text.UTF8Encoding]::new($false))
    [IO.File]::WriteAllText((Join-Path $work 't2.md'), "## Parent`n`nhttps://github.com/IannTao/genshin-go/issues/59`n`n- [ ] Step C`n", [Text.UTF8Encoding]::new($false))
    $plan = @(
        @{ id = 1; title = 'First tracer bullet'; blockers = @(); bodyFile = 't1.md' }
        @{ id = 2; title = 'Second tracer bullet'; blockers = @(1); bodyFile = 't2.md' }
    )
    [IO.File]::WriteAllText($planPath, (ConvertTo-Json -InputObject $plan -Depth 4), [Text.UTF8Encoding]::new($false))

    # 1. Preview creates nothing
    & "$PSScriptRoot/publish-subissues.ps1" -Parent 59 -PlanPath $planPath
    Assert-Equal $mock.issues.Count 1 'Preview should not create issues'

    # 2. Interrupted -Apply creates #60 and aborts
    try {
        & "$PSScriptRoot/publish-subissues.ps1" -Parent 59 -PlanPath $planPath -Apply
        throw 'Expected simulated interruption'
    } catch {
        if ($_.Exception.Message -notlike '*Simulated mid-batch interruption*') { throw }
    }
    Assert-Equal $mock.issues.Count 2 'First issue should have been created before interruption'

    # Simulate user checking Step A on remote before retry
    $mock.issues[60].body = $mock.issues[60].body.Replace('- [ ] Step A', '- [x] Step A')

    # 3. Retry recovers #60 without duplicate, creates #61 blocked by #60, preserves Step A [x], and passes read-back
    & "$PSScriptRoot/publish-subissues.ps1" -Parent 59 -PlanPath $planPath -Apply
    Assert-Equal $mock.issues.Count 3 'Retry should reuse #60 and create #61'
    Assert-Equal ($mock.issues[60].body -match '- \[x\] Step A') $true 'Retry should preserve checked items'
    Assert-Equal ($mock.blockedBy[61] -join ',') '60' 'Second issue should be natively blocked by first'
    Assert-Equal $mock.issues[59].state 'OPEN' 'Parent issue must remain OPEN'

    $savedPlan = @(ConvertFrom-Json -InputObject (Get-Content -LiteralPath $planPath -Raw))
    Assert-Equal $savedPlan[0].number 60 'Saved plan records first issue number'
    Assert-Equal $savedPlan[1].number 61 'Saved plan records second issue number'

    Write-Output 'Offline sub-issue publication checks passed.'
} finally {
    $tempRoot = [IO.Path]::GetFullPath([IO.Path]::GetTempPath()).TrimEnd('\', '/')
    $target = [IO.Path]::GetFullPath($work)
    if ([IO.Path]::GetDirectoryName($target).TrimEnd('\', '/') -eq $tempRoot) {
        Remove-Item -LiteralPath $target -Recurse -Force
    }
}
