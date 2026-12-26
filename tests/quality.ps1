#requires -Version 7.3
# Run from the repository root. Stdout is JSON Lines, never raw test logs.
[CmdletBinding()]
param(
    [ValidateRange(5, 30)][int]$Samples = 5,
    [ValidateSet('quality', 'timing', 'scale', 'outcomes')][string]$Suite = 'quality'
)

$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true

function Get-QualitySummary($Rows) {
    # Membership is fixed before the run. An unavailable check is not a pass
    # and does not remove its task or tokens from the denominator.
    $required = @($Rows | Where-Object { $_.task -in 'calculator', 'offline' })
    $verified = @($required | Where-Object { $_.ok -and $_.data.verification -eq 'passed' })
    $incomplete = @($required | Where-Object {
        $null -eq $_.data.input -or $null -eq $_.data.output -or
        $_.data.missing -ne 0 -or $_.data.reported -ne $_.data.calls
    })
    $tokens = if (!$incomplete.Count -and $verified.Count) {
        $total = ($required | ForEach-Object { $_.data.input + $_.data.output } | Measure-Object -Sum).Sum
        $total / $verified.Count
    }
    [ordered]@{
        checkable = $required.Count; verified = $verified.Count
        unavailable = @($required | Where-Object { $_.data.verification -eq 'unavailable' }).Count
        first_try = @($verified | Where-Object { $_.data.repairs -eq 0 }).Count
        incomplete_usage = $incomplete.Count; synthetic_tokens_per_verified = $tokens
    }
}

function Get-Timings($Rows, $Metric) {
    foreach ($group in ($Rows | Group-Object task)) {
        $times = @($group.Group | ForEach-Object { $_.data.$Metric } | Where-Object { $null -ne $_ } | Sort-Object)
        $n = $times.Count
        $median = if ($n -ge 5) { ($times[[math]::Floor(($n-1)/2)] + $times[[math]::Floor($n/2)]) / 2 }
        [ordered]@{
            task = $group.Name; timed = $n; min_ms = $times[0]; median_ms = $median; max_ms = $times[-1]
            failed = @($group.Group | Where-Object { !$_.ok }).Count
            p95_ms = if ($n -ge 20) { $times[[math]::Ceiling($n * 0.95) - 1] }
        }
    }
}

# Build once. Resolve the actual test executable from Cargo rather than globbing
# target/ (which may contain stale binaries, or be redirected elsewhere).
$artifacts = cargo test --locked -j 1 --bin onetool --no-run --message-format=json-render-diagnostics |
    ConvertFrom-Json | Where-Object { $_.reason -eq 'compiler-artifact' -and $_.target.name -eq 'onetool' -and $_.executable }
$exe = $artifacts.executable
if (!$exe -or @($exe).Count -ne 1) { throw 'Expected one OneTool test executable' }
if ($Suite -eq 'scale') {
    . (Join-Path $PSScriptRoot 'scale.ps1')
    $metric = 'total_ns'
} elseif ($Suite -eq 'timing') {
    $metric = 'scenario_ms'
    $cases = [ordered]@{
        inspect = 'workflow::inspection_rejects_writes_and_plan_survives_reload'
        build = 'workflow::repair_failing_rust_build'
        stream = 'four_tools_share_sandbox_and_resume_once'
        conflict = 'workflow::task_status_survives_conflict_retry_and_local_review'
        long = 'turns::default_reaches_answer_after_96_completed_exchanges'
    }
} else {
    $metric = 'cli_ms'
    $cases = [ordered]@{
        calculator = 'workflow::quality::calculator_repair_passes_held_out_cases'
        offline = 'workflow::quality::missing_offline_dependency_is_unavailable'
        architecture = 'workflow::quality::architecture_question_requires_no_checks_or_writes'
        stale = 'workflow::quality::later_edit_invalidates_a_passing_milestone'
    }
    if ($Suite -eq 'outcomes') {
        . (Join-Path $PSScriptRoot 'outcomes.ps1')
        $metric = 'scenario_ms'
        $cases += [ordered]@{
            repair = 'workflow::repair_survives_interruption_and_rechecks_snapshot'
            stall = 'workflow::equivalent_reads_stop_after_three_with_no_progress'
            rerun = 'workflow::quality::outcomes::equivalent_reads_after_edit_are_not_a_stall'
            conflict = 'workflow::task_status_survives_conflict_retry_and_local_review'
            stream = 'workflow::quality::accounting::retries_compaction_and_delivery_across_resume'
        }
    }
}
$environment = [ordered]@{
    kind = 'environment'; suite = $Suite.ToLowerInvariant(); metric = $metric; model = 'scripted loopback'; samples = $Samples
    profile = 'cargo test'; optimized = $artifacts.profile.opt_level; debug_assertions = $artifacts.profile.debug_assertions
    revision = (git rev-parse HEAD); dirty = [bool](git status --porcelain -- src Cargo.lock Cargo.toml tests/quality.ps1)
    binary_sha256 = (Get-FileHash -LiteralPath $exe).Hash
    platform = [System.Runtime.InteropServices.RuntimeInformation]::OSDescription
    rust = (rustc -V); docker = (docker version --format '{{.Server.Version}} {{.Server.Os}}/{{.Server.Arch}}')
    cache = 'local image; fresh projects and containers; round 0 excluded from warm summary'
}
if ($Suite -in 'timing','scale','outcomes') {
    # Separate independent batches, and bind comparisons to the same test driver
    # and scripted workloads without including application code in that identity.
    $environment.run_id = [guid]::NewGuid().ToString()
    $environment.engine_limits = docker info --format '{{.NCPU}}/{{.MemTotal}}'
    $environment.pwsh = $PSVersionTable.PSVersion.ToString()
    $drivers = $PSCommandPath, 'src/acceptance.rs', 'src/acceptance/turns.rs', 'src/acceptance/workflow.rs'
    if ($Suite -eq 'scale') {
        $environment.model = 'none'
        $drivers = $PSCommandPath, 'tests/scale.ps1', 'src/session/tests/phases/scale.rs',
            'src/session/tests/phases.rs', 'src/shell/tests/phases.rs'
        $environment.dirty = $environment.dirty -or [bool](git status --porcelain -- tests/scale.ps1)
    }
    if ($Suite -eq 'outcomes') {
        $environment.source = 'scripted'
        $environment.fixture = 'outcomes/v1'
        $environment.checkable = $checkableTasks
        $environment.repair = $repairTasks
        $environment.progress = $progressTasks
        $environment.recovery = $recoveryTasks
        $drivers += 'tests/outcomes.ps1', 'src/acceptance/workflow/quality.rs',
            'src/acceptance/workflow/quality/accounting.rs', 'src/acceptance/workflow/quality/outcomes.rs'
        $environment.dirty = $environment.dirty -or [bool](git status --porcelain -- tests/outcomes.ps1)
    }
    $hashes = (Get-FileHash -LiteralPath $drivers -Algorithm SHA256).Hash -join ':'
    $environment.workload_sha256 = [Convert]::ToHexString(
        [Security.Cryptography.SHA256]::HashData([Text.Encoding]::ASCII.GetBytes($hashes)))
}
$environment | ConvertTo-Json -Compress
if ($Suite -eq 'scale') {
    $rows = @()
    foreach ($round in 0..$Samples) {
        foreach ($task in 'medium','large') {
            $row = [ordered]@{kind='attempt'; round=$round; task=$task} + (Invoke-ScaleProbe $exe $task)
            $rows += [pscustomobject]$row
            $row | ConvertTo-Json -Depth 4 -Compress
        }
    }
    $results = @(Get-ScaleSummary $rows $Samples)
    [ordered]@{kind='scale_summary'; attempts=$rows.Count; scenarios=$results} | ConvertTo-Json -Depth 6 -Compress
    if ($results.complete -contains $false) { throw 'Incomplete scale run; check test results and peak memory availability.' }
    return
}

$allOutcomes = @()
$warm = @()
$failed = $false
for ($round = 0; $round -le $Samples; $round++) {
    foreach ($task in $cases.Keys) {
        $test = 'acceptance::' + $cases[$task]
        # Preserve nonzero results as data, then fail after emitting all attempts.
        $PSNativeCommandUseErrorActionPreference = $false
        $timer = [Diagnostics.Stopwatch]::StartNew()
        $log = & $exe --exact $test --test-threads=1 --nocapture 2>&1
        $timer.Stop()
        $code = $LASTEXITCODE
        $PSNativeCommandUseErrorActionPreference = $true
        if ($Suite -eq 'outcomes') {
            $data = Read-OutcomeRecord $log $task
        } else {
            $records = @($log | ForEach-Object {
                # Protocol markers are ASCII. Culture-sensitive -match misses TIMING under tr-TR.
                if ("$_" -cmatch ($Suite.ToUpperInvariant() + ' (\{.*\})$')) {
                    # A damaged marker stays in the count, so it can never leave a clean-looking record.
                    try { $Matches[1] | ConvertFrom-Json -AsHashtable } catch { @{} }
                }
            })
            $data = if ($records.Count -eq 1 -and $records[0].task -eq $task) { $records[0] }
        }
        $ok = $code -eq 0 -and $null -ne $data -and [bool]($log -match 'test result: ok\. 1 passed;')
        if ($Suite -eq 'outcomes') { $ok = $ok -and (Test-Outcome $data $task) }
        if ($metric -eq 'scenario_ms') {
            # Include startup, setup, all CLI invocations and cleanup, even on failure.
            if ($null -eq $data) { $data = @{} }
            $data.scenario_ms = $timer.ElapsedMilliseconds
        }
        $attempt = [ordered]@{kind='attempt'; round=$round; task=$task; ok=$ok; exit_code=$code; data=$data}
        $attempt | ConvertTo-Json -Depth 4 -Compress
        if (!$ok) { $failed = $true }
        if ($Suite -eq 'outcomes') { $allOutcomes += [pscustomobject]$attempt }
        if ($round -gt 0) { $warm += [pscustomobject]$attempt }
    }
}
$summary = [ordered]@{
    kind = 'warm_summary'; attempts = $warm.Count; failed_tests = @($warm | Where-Object { !$_.ok }).Count
    timings = @(Get-Timings $warm $metric)
}
if ($Suite -eq 'quality') { $summary += (Get-QualitySummary $warm) }
if ($Suite -eq 'outcomes') {
    $summary.source = 'scripted'
    $summary.metrics = Get-OutcomeSummary $warm
    [ordered]@{kind='all_summary'; source='scripted'; metrics=(Get-OutcomeSummary $allOutcomes)} |
        ConvertTo-Json -Depth 4 -Compress
}
$summary | ConvertTo-Json -Depth 4 -Compress
if ($failed) { throw 'One or more benchmark checks failed; inspect attempts and rerun the named Rust tests.' }
