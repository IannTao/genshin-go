#requires -Version 7.2
param(
    [Parameter(Mandatory)][int]$Parent,
    [Parameter(Mandatory)][string]$PlanPath,
    [string]$Repo = 'IannTao/genshin-go',
    [string]$Label = 'ready-for-agent',
    [int]$RetryBaseMs = 500,
    [switch]$Apply
)

$ErrorActionPreference = 'Stop'

# `gh` emits UTF-8 JSON. Without this, Windows PowerShell decodes it with the
# local code page and `ConvertFrom-Json` fails on Chinese issue bodies.
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)

function Invoke-GitHub {
    param([string[]]$Arguments)
    # Reads are safe to retry. Writes are not: a lost response can hide a
    # successful create, so a failed write is reconciled by rerunning the plan.
    $isWrite = ($Arguments -contains '-X') -or ($Arguments -contains '--method') -or
        ($Arguments -contains '-F') -or ($Arguments -contains '-f') -or
        ($Arguments.Length -ge 2 -and $Arguments[0] -eq 'issue' -and $Arguments[1] -in @('create', 'edit'))
    $attempts = if ($isWrite) { 1 } else { 5 }
    $lastError = ''
    for ($attempt = 1; $attempt -le $attempts; $attempt++) {
        try {
            $output = & gh @Arguments 2>&1
        } catch {
            $lastError = $_.Exception.Message
            if ($attempt -lt $attempts -and $lastError -match '(?i)EOF|timeout|timed out|connection reset|502|503|504|rate limit') {
                Start-Sleep -Milliseconds ([int]($RetryBaseMs * [Math]::Pow(2, $attempt - 1)))
                continue
            }
            throw
        }
        if ($LASTEXITCODE -eq 0) {
            if ($null -eq $output) { return }
            # Keep warnings on stderr out of the JSON read by callers.
            return @($output | Where-Object { $_ -isnot [System.Management.Automation.ErrorRecord] })
        }
        $lastError = ($output | Out-String).Trim()
        if ($attempt -lt $attempts -and $lastError -match '(?i)EOF|timeout|timed out|connection reset|502|503|504|rate limit') {
            Start-Sleep -Milliseconds ([int]($RetryBaseMs * [Math]::Pow(2, $attempt - 1)))
            continue
        }
        break
    }
    throw "GitHub command failed: gh $($Arguments -join ' ')`n$lastError"
}

function Read-IssueRows {
    param([string]$Endpoint, [string]$Filter)
    $lines = Invoke-GitHub -Arguments @('api', '--paginate', $Endpoint, '--jq', $Filter)
    foreach ($line in $lines) {
        if (-not [string]::IsNullOrWhiteSpace($line)) {
            ConvertFrom-Json -InputObject $line -AsHashtable
        }
    }
}

function Read-IssueDetail {
    param([int]$Number)
    # REST is more reliable here than `gh issue view` (GraphQL) on this host.
    $json = Invoke-GitHub -Arguments @('api', "repos/$Repo/issues/$Number")
    $issue = ConvertFrom-Json -InputObject ($json -join "`n") -AsHashtable
    if ($issue.ContainsKey('html_url')) {
        $issue['url'] = $issue['html_url']
    }
    $issue
}

function Save-PlanAtomic {
    param($Items, [string]$Path)
    $temp = "$Path.$([guid]::NewGuid()).tmp"
    try {
        [IO.File]::WriteAllText($temp, (ConvertTo-Json -InputObject @($Items) -Depth 6) + [Environment]::NewLine)
        [IO.File]::Move($temp, $Path, $true)
    } finally {
        if ([IO.File]::Exists($temp)) { [IO.File]::Delete($temp) }
    }
}

function Get-DesiredBody {
    param([string]$Local, [string]$Remote)
    $checked = @(
        $Remote.Replace("`r`n", "`n").Split("`n") |
            Where-Object { $_ -cmatch '^- \[[xX]\] ' } |
            ForEach-Object { $_.Substring(6) }
    )
    ($Local.Replace("`r`n", "`n").TrimEnd().Split("`n") | ForEach-Object {
        if ($_.StartsWith('- [ ] ') -and $_.Substring(6) -cin $checked) {
            '- [x] ' + $_.Substring(6)
        } else {
            $_
        }
    }) -join "`n"
}

function Resolve-Plan {
    param([string]$ResolvedPlanPath)
    $raw = Get-Content -LiteralPath $ResolvedPlanPath -Raw
    $items = @(ConvertFrom-Json -InputObject $raw)
    if (-not $items.Count) {
        throw "Plan is empty: $ResolvedPlanPath"
    }
    $planDir = Split-Path -Parent $ResolvedPlanPath
    $seenIds = @{}
    $seenTitles = @{}
    $result = [Collections.Generic.List[hashtable]]::new()
    foreach ($entry in $items) {
        $id = [int]$entry.id
        if ($id -le 0 -or $seenIds.ContainsKey($id)) {
            throw "Invalid or duplicate ticket id: $id"
        }
        $title = [string]$entry.title
        if ([string]::IsNullOrWhiteSpace($title) -or $seenTitles.ContainsKey($title)) {
            throw "Invalid or duplicate ticket title for id ${id}: $title"
        }
        $blockers = @($entry.blockers | ForEach-Object { [int]$_ })
        foreach ($blockerId in $blockers) {
            if (-not $seenIds.ContainsKey($blockerId)) {
                throw "Ticket $id has invalid or non-topological blocker: $blockerId"
            }
        }
        $bodyFile = [string]$entry.bodyFile
        $fullBodyPath = if ([IO.Path]::IsPathRooted($bodyFile)) {
            $bodyFile
        } else {
            [IO.Path]::GetFullPath((Join-Path $planDir $bodyFile))
        }
        if (-not (Test-Path -LiteralPath $fullBodyPath -PathType Leaf)) {
            throw "Missing bodyFile for ticket ${id}: $fullBodyPath"
        }
        $seenIds[$id] = $true
        $seenTitles[$title] = $true
        $number = $null
        if ($null -ne $entry.PSObject.Properties['number'] -and $null -ne $entry.number -and "$($entry.number)" -ne '') {
            $number = [int]$entry.number
            if ($number -le 0 -or $number -eq $Parent) {
                throw "Invalid issue number $number for ticket $id"
            }
        }
        $result.Add(@{
            id           = $id
            title        = $title
            blockers     = $blockers
            bodyFile     = $bodyFile
            fullBodyPath = $fullBodyPath
            number       = $number
        })
    }
    $result
}

$resolvedPlanPath = (Resolve-Path -LiteralPath $PlanPath).Path
$tickets = Resolve-Plan -ResolvedPlanPath $resolvedPlanPath

$parentIssue = Read-IssueDetail -Number $Parent
if ($parentIssue.state -ine 'OPEN') {
    throw "Parent issue #$Parent is not OPEN (state: $($parentIssue.state))."
}

$issuesEndpoint = "repos/$Repo/issues"
$remoteIssues = @(Read-IssueRows -Endpoint "${issuesEndpoint}?state=all&per_page=100" -Filter '.[] | select(.pull_request == null) | {number,id,title,body,state,labels:[.labels[].name]} | @json')
$subIssueNumbers = @(Invoke-GitHub -Arguments @('api', "$issuesEndpoint/$Parent/sub_issues?per_page=100", '--jq', '.[] | .number') |
    Where-Object { -not [string]::IsNullOrWhiteSpace($_) } |
    ForEach-Object { [int]$_ })

$byNumber = @{}
foreach ($issue in $remoteIssues) {
    $byNumber[[int]$issue.number] = $issue
}

$byId = @{}
$rows = [Collections.Generic.List[pscustomobject]]::new()
foreach ($ticket in $tickets) {
    $byId[$ticket.id] = $ticket
    $matched = $null
    if ($null -ne $ticket.number) {
        $matched = $byNumber[[int]$ticket.number]
        if (-not $matched) {
            throw "Mapped issue #$($ticket.number) not found in $Repo"
        }
    } else {
        $exactSub = @($remoteIssues | Where-Object { $_.title -ceq $ticket.title -and ([int]$_.number -in $subIssueNumbers) })
        if ($exactSub.Count -gt 1) { throw "Ambiguous sub-issue title match: $($ticket.title)" }
        if ($exactSub.Count -eq 1) {
            $matched = $exactSub[0]
        } else {
            $exactOpen = @($remoteIssues | Where-Object { $_.title -ceq $ticket.title -and $_.state -ieq 'open' })
            if ($exactOpen.Count -gt 1) { throw "Ambiguous open issue title match: $($ticket.title)" }
            if ($exactOpen.Count -eq 1) { $matched = $exactOpen[0] }
        }
        if ($matched) {
            $ticket.number = [int]$matched.number
        }
    }

    $localBody = Get-Content -LiteralPath $ticket.fullBodyPath -Raw
    $desiredBody = Get-DesiredBody -Local $localBody -Remote ([string]$matched.body)
    $changes = [Collections.Generic.List[string]]::new()
    $actualBlockers = @()
    if (-not $matched) {
        $changes.Add('create')
    } else {
        if ([int]$matched.number -notin $subIssueNumbers) { $changes.Add('parent') }
        if ($matched.title -cne $ticket.title) { $changes.Add('title') }
        if ($matched.state -ieq 'open' -and ($Label -notin @($matched.labels))) { $changes.Add('label') }
        if ($desiredBody -cne ([string]$matched.body).Replace("`r`n", "`n").TrimEnd()) { $changes.Add('body') }
        $actualBlockers = @(Read-IssueRows -Endpoint "$issuesEndpoint/$($matched.number)/dependencies/blocked_by?per_page=100" -Filter '.[] | {number,id} | @json')
        $expectedNumbers = @($ticket.blockers | ForEach-Object { $byId[$_].number })
        $actualSort = (@($actualBlockers | ForEach-Object { [int]$_.number } | Sort-Object) -join ',')
        $expectedSort = (@($expectedNumbers | Sort-Object) -join ',')
        if (($expectedNumbers -contains $null) -or ($actualSort -ne $expectedSort)) {
            $changes.Add('dependencies')
        }
    }
    $rows.Add([pscustomobject]@{
        Ticket         = $ticket
        Issue          = $matched
        Body           = $desiredBody
        ActualBlockers = $actualBlockers
        Changes        = $changes
    })
}

foreach ($row in $rows) {
    $tag = if ($row.Ticket.number) { "#$($row.Ticket.number)" } else { "<new:$($row.Ticket.id)>" }
    $changeText = if ($row.Changes.Count) { $row.Changes -join ', ' } else { 'up-to-date' }
    Write-Host "[$($row.Ticket.id)] $tag $($row.Ticket.title) [$changeText]"
    if ($row.Ticket.blockers.Count) {
        Write-Host "    blocked_by ids: $($row.Ticket.blockers -join ', ')"
    }
}

if (-not $Apply) {
    Write-Host 'Preview only. Use -Apply to publish and verify.'
    return
}

$mutex = [Threading.Mutex]::new($false, 'GenshinGoSubIssuePublisher')
$locked = $false
try {
    try { $locked = $mutex.WaitOne(0) } catch [Threading.AbandonedMutexException] { $locked = $true }
    if (-not $locked) { throw 'Another sub-issue publisher is running.' }

    $planModified = $false
    foreach ($row in $rows) {
        $ticket = $row.Ticket
        $changes = $row.Changes
        $tempFile = [IO.Path]::GetTempFileName()
        try {
            [IO.File]::WriteAllText($tempFile, $row.Body, [Text.UTF8Encoding]::new($false))
            if ('create' -in $changes) {
                $createArgs = @('issue', 'create', '--repo', $Repo, '--title', $ticket.title, '--body-file', $tempFile, '--label', $Label, '--parent', "$Parent")
                $url = (Invoke-GitHub -Arguments $createArgs | Select-Object -Last 1).Trim()
                if ($url -notmatch '/issues/(\d+)$') {
                    throw "Unexpected issue create output: $url"
                }
                $ticket.number = [int]$Matches[1]
                $planModified = $true
                $serializable = @($tickets | ForEach-Object {
                    [ordered]@{
                        id       = $_.id
                        title    = $_.title
                        blockers = @($_.blockers)
                        bodyFile = $_.bodyFile
                        number   = $_.number
                    }
                })
                Save-PlanAtomic -Items $serializable -Path $resolvedPlanPath
            }

            $number = [int]$ticket.number
            if ('parent' -in $changes) {
                $dbId = (Invoke-GitHub -Arguments @('api', "$issuesEndpoint/$number", '--jq', '.id') | Select-Object -Last 1).Trim()
                $null = Invoke-GitHub -Arguments @('api', '--silent', '-X', 'POST', "$issuesEndpoint/$Parent/sub_issues", '-F', "sub_issue_id=$dbId")
            }

            $editArgs = @()
            if ('title' -in $changes) { $editArgs += @('--title', $ticket.title) }
            if ('body' -in $changes) { $editArgs += @('--body-file', $tempFile) }
            if ('label' -in $changes) { $editArgs += @('--add-label', $Label) }
            if ($editArgs.Count) {
                $null = Invoke-GitHub -Arguments (@('issue', 'edit', "$number", '--repo', $Repo) + $editArgs)
            }

            if (('dependencies' -in $changes) -or ('create' -in $changes)) {
                $wantedNumbers = @($ticket.blockers | ForEach-Object { [int]$byId[$_].number })
                $actualNums = @($row.ActualBlockers | ForEach-Object { [int]$_.number })
                $depEndpoint = "$issuesEndpoint/$number/dependencies/blocked_by"
                foreach ($blockerNum in $wantedNumbers) {
                    if ($blockerNum -notin $actualNums) {
                        $blockerDbId = (Invoke-GitHub -Arguments @('api', "$issuesEndpoint/$blockerNum", '--jq', '.id') | Select-Object -Last 1).Trim()
                        $null = Invoke-GitHub -Arguments @('api', '--silent', '-X', 'POST', $depEndpoint, '-F', "issue_id=$blockerDbId")
                    }
                }
                foreach ($edge in $row.ActualBlockers) {
                    if ([int]$edge.number -notin $wantedNumbers) {
                        $null = Invoke-GitHub -Arguments @('api', '--silent', '-X', 'DELETE', "$depEndpoint/$($edge.id)")
                    }
                }
            }
        } finally {
            [IO.File]::Delete($tempFile)
        }
    }

    if ($planModified) {
        $serializable = @($tickets | ForEach-Object {
            [ordered]@{
                id       = $_.id
                title    = $_.title
                blockers = @($_.blockers)
                bodyFile = $_.bodyFile
                number   = $_.number
            }
        })
        Save-PlanAtomic -Items $serializable -Path $resolvedPlanPath
    }

    $verifiedParent = Read-IssueDetail -Number $Parent
    if ($verifiedParent.state -ine 'OPEN') {
        throw "Verification failed: parent #$Parent state is $($verifiedParent.state)"
    }
    $verifiedSubs = @(Invoke-GitHub -Arguments @('api', "$issuesEndpoint/$Parent/sub_issues?per_page=100", '--jq', '.[] | .number') |
        Where-Object { -not [string]::IsNullOrWhiteSpace($_) } |
        ForEach-Object { [int]$_ })

    Write-Host "Verified parent #$($verifiedParent.number) ($($verifiedParent.state)): $($verifiedParent.url)"
    foreach ($row in $rows) {
        $ticket = $row.Ticket
        $number = [int]$ticket.number
        if ($number -notin $verifiedSubs) {
            throw "Verification failed: #$number is not attached as a sub-issue of #$Parent"
        }
        $detail = Read-IssueDetail -Number $number
        $labelNames = @($detail.labels | ForEach-Object { $_.name })
        if ($detail.title -cne $ticket.title) {
            throw "Verification failed for #${number}: title mismatch"
        }
        if (([string]$detail.body).Replace("`r`n", "`n").TrimEnd() -cne $row.Body) {
            throw "Verification failed for #${number}: body mismatch"
        }
        if ($detail.state -ieq 'open' -and ($Label -notin $labelNames)) {
            throw "Verification failed for #${number}: missing label $Label"
        }
        $verifiedDeps = @(Read-IssueRows -Endpoint "$issuesEndpoint/$number/dependencies/blocked_by?per_page=100" -Filter '.[] | {number,id} | @json' | ForEach-Object { [int]$_.number } | Sort-Object)
        $expectedDeps = @($ticket.blockers | ForEach-Object { [int]$byId[$_].number } | Sort-Object)
        if (($verifiedDeps -join ',') -ne ($expectedDeps -join ',')) {
            throw "Verification failed for #${number}: blocked_by mismatch (expected [$($expectedDeps -join ',')], got [$($verifiedDeps -join ',')])"
        }
        $depText = if ($verifiedDeps.Count) { '#' + ($verifiedDeps -join ', #') } else { 'none' }
        Write-Host "Verified #$number $($detail.url) [$($detail.state)] blocked_by=$depText"
    }
} finally {
    if ($locked) { $mutex.ReleaseMutex() }
    $mutex.Dispose()
}
