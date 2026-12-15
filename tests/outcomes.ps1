#requires -Version 7.3
# Scripted outcomes/v1 only. Cohorts are fixed before launch, not inferred from passes.
$checkableTasks = 'calculator','offline','stale','repair'
$repairTasks = 'stale','repair'
$progressTasks = 'stall','rerun'
$recoveryTasks = 'repair','conflict','stream'

function Read-OutcomeRecord($Log, $Task) {
    # A missing or malformed line is a failed attempt, not a reason to stop the batch.
    $records = @($Log | ForEach-Object {
        if ("$_" -cmatch '(?:^|\.\.\. )OUTCOMES (.*)$') { $Matches[1] }
    })
    if ($records.Count -ne 1) { return }
    try { $row = ConvertFrom-Json -InputObject $records[0] -AsHashtable -ErrorAction Stop }
    catch { return }
    if ($row -isnot [Collections.IDictionary] -or !$records[0].StartsWith('{')) { return }
    foreach ($key in 'fixture','source','task','image','verification') {
        if ($row[$key] -isnot [string]) { return }
    }
    if ($row.fixture -cne 'outcomes/v1' -or
        $row.source -cne 'scripted' -or $row.task -cne $Task -or
        $row.image -cnotmatch '^rust@sha256:[a-f0-9]{64}$' -or
        $row.verification -cnotin 'passed','failed','unavailable','not required','partial','not run' -or
        $row.pending -isnot [bool] -or $row.no_progress -isnot [bool]) { return }
    # Only emit known scalars. Never pass through stdout, diagnostics or checkpoint contents.
    $counts = 'completed','repairs','tools','calls','retries','reported','missing','input','output','cached'
    if ($row.Count -ne 7 + $counts.Count) { return }
    foreach ($key in $counts) {
        if (!$row.Contains($key)) { return }
        if ($key -in 'input','output','cached' -and $null -eq $row[$key]) { continue }
        if ($row[$key] -isnot [long] -or $row[$key] -lt 0) { return }
    }
    if ($row.calls -lt 1 -or $row.retries -ge $row.calls -or $row.tools -gt $row.calls -or
        $row.reported + $row.missing -gt $row.calls -or $row.completed -gt 1 -or
        ($null -ne $row.input -and $row.cached -gt $row.input)) { return }
    return $row
}

function Test-Outcome($Data, $Task) {
    if (!$Data -or $Data.pending -or $Data.source -cne 'scripted') { return $false }
    # Only these two scenarios pause at a guard instead of delivering an answer.
    if ($Data.completed -ne [int]($Task -notin $progressTasks) -or
        $Data.no_progress -ne ($Task -eq 'stall') -or
        $Data.repairs -ne [int]($Task -in $repairTasks)) { return $false }
    $expected = switch ($Task) {
        'calculator' { 'passed' }
        'repair' { 'passed' }
        'architecture' { 'not required' }
        'stale' { 'failed' }
        { $_ -in 'offline','stall','rerun','conflict','stream' } { 'unavailable' }
        default { return $false }
    }
    return $Data.verification -ceq $expected
}

function Get-OutcomeSummary($Rows) {
    foreach ($attempt in $Rows) {
        if ($attempt.data.fixture -and ($attempt.data.source -cne 'scripted' -or
            $attempt.data.fixture -cne 'outcomes/v1' -or $attempt.data.task -cne $attempt.task)) {
            throw 'Cannot mix outcome sources or fixtures.'
        }
    }
    $required = @($Rows | Where-Object { $_.task -in $checkableTasks })
    $verified = @($required | Where-Object { $_.ok -and $_.data.verification -ceq 'passed' })
    $first = @($verified | Where-Object { $_.data.repairs -eq 0 })
    $repairs = @($Rows | Where-Object { $_.task -in $repairTasks })
    $failed = @($repairs | Where-Object { $_.ok -and $_.data.verification -ceq 'failed' })
    $unknownRepair = @($repairs | Where-Object { !$_.ok }).Count
    $progress = @($Rows | Where-Object { $_.task -in $progressTasks })
    $stops = @($progress | Where-Object { $_.data.no_progress -eq $true })
    $unknownStop = @($progress | Where-Object { $null -eq $_.data.no_progress }).Count
    $recovery = @($Rows | Where-Object { $_.task -in $recoveryTasks })
    $recovered = @($recovery | Where-Object { $_.ok })
    $incomplete = @($required | Where-Object {
        !$_.data -or $null -eq $_.data.input -or $null -eq $_.data.output -or $null -eq $_.data.cached -or
        $_.data.missing -ne 0 -or $_.data.reported -ne $_.data.calls
    }).Count
    $usage = if (!$incomplete -and $required.Count) {
        $inTokens = ($required.data.input | Measure-Object -Sum).Sum
        $outTokens = ($required.data.output | Measure-Object -Sum).Sum
        [ordered]@{
            input=$inTokens; output=$outTokens; cached=($required.data.cached | Measure-Object -Sum).Sum
            per_verified=if ($verified.Count) { ($inTokens + $outTokens) / $verified.Count }
        }
    }
    [ordered]@{
        attempts=$Rows.Count; failed_tests=@($Rows | Where-Object { !$_.ok }).Count
        checkable=$required.Count; verified=$verified.Count; first_try=$first.Count
        verification_failed=@($required | Where-Object { $_.data.verification -ceq 'failed' }).Count
        unavailable=@($required | Where-Object { $_.data.verification -ceq 'unavailable' }).Count
        missing_evidence=@($required | Where-Object { !$_.data.fixture }).Count
        verified_rate=if ($required.Count) { $verified.Count / $required.Count }
        first_try_rate=if ($required.Count) { $first.Count / $required.Count }
        repair_attempts=$repairs.Count; failed_repairs=$failed.Count; unknown_repairs=$unknownRepair
        failed_repair_rate=if ($repairs.Count -and !$unknownRepair) { $failed.Count / $repairs.Count }
        progress_probes=$progress.Count; no_progress_stops=$stops.Count; unknown_stops=$unknownStop
        false_stops=@($stops | Where-Object task -eq 'rerun').Count
        no_progress_rate=if ($progress.Count -and !$unknownStop) { $stops.Count / $progress.Count }
        recovery_attempts=$recovery.Count; recovered=$recovered.Count
        missing_recovery_evidence=@($recovery | Where-Object { !$_.data.fixture }).Count
        recovery_rate=if ($recovery.Count) { $recovered.Count / $recovery.Count }
        incomplete_usage=$incomplete; synthetic_tokens=$usage
    }
}
