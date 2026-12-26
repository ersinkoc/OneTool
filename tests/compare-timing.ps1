#requires -Version 7.3
# Compare timing/v1 JSONL batches on one host. Never fit the limit to the candidate.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string[]]$Baseline,
    [Parameter(Mandatory)][string]$Candidate
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

function Get-Median([double[]]$Values) {
    $sorted = @($Values | Sort-Object)
    $middle = [math]::Floor($sorted.Count / 2)
    if ($sorted.Count % 2) { return $sorted[$middle] }
    return ($sorted[$middle - 1] + $sorted[$middle]) / 2
}

$tasks = 'inspect', 'build', 'stream', 'conflict', 'long'
$seen = @{}
$reference = $null
$projects = @{}
$before = @{}
$after = @{}
foreach ($task in $tasks) { $before[$task] = @(); $after[$task] = @() }
if ($Baseline.Count -lt 4) { throw 'Supply at least four independent baseline batches.' }

# Validate complete runs, including round zero, before emitting any comparison.
# Use raw timings, not precomputed medians, and reject partial or failed runs.
$paths = $Baseline + @($Candidate)
for ($i = 0; $i -lt $paths.Count; $i++) {
    $rows = @(Get-Content -LiteralPath $paths[$i] -Encoding utf8 | ConvertFrom-Json -AsHashtable)
    if ($rows.Count -lt 2) { throw 'Expected a current timing report with build and workload identity.' }
    $meta = $rows[0]
    $summary = $rows[-1]
    if ($meta.kind -cne 'environment' -or $meta.suite -cne 'timing' -or $meta.metric -cne 'scenario_ms' -or
        $meta.model -cne 'scripted loopback' -or $meta.samples -isnot [long] -or $meta.samples -notin 5..30 -or
        $meta.workload_sha256 -notmatch '^[a-f0-9]{64}$' -or $meta.binary_sha256 -notmatch '^[a-f0-9]{64}$' -or
        $meta.revision -notmatch '^[a-f0-9]{40,64}$' -or $meta.run_id -notmatch '^[a-f0-9-]{36}$') {
        throw 'Expected a current timing report with build and workload identity.'
    }
    if ($seen.ContainsKey($meta.run_id)) { throw 'Duplicate benchmark run.' }
    $seen[$meta.run_id] = $true
    $isBaseline = $i -lt $Baseline.Count
    if ($i -eq 0) { $reference = $meta }
    $keys = 'workload_sha256', 'samples', 'platform', 'rust', 'pwsh', 'docker', 'engine_limits',
            'profile', 'optimized', 'debug_assertions', 'cache'
    if ($isBaseline) { $keys += 'binary_sha256', 'revision', 'dirty' }
    foreach ($key in $keys) {
        if (!$meta.Contains($key) -or [string]::IsNullOrWhiteSpace($meta[$key]) -or
            ![object]::Equals($reference[$key], $meta[$key])) { throw "Incompatible benchmark field: $key" }
    }
    $count = $tasks.Count * $meta.samples
    if ($rows.Count -ne ($count + $tasks.Count + 2) -or $summary.kind -cne 'warm_summary' -or
        $summary.attempts -ne $count -or $summary.failed_tests -ne 0) { throw 'Incomplete or failed timing run.' }
    $index = 1
    foreach ($round in 0..$meta.samples) {
        foreach ($task in $tasks) {
            $row = $rows[$index++]
            if ($row.kind -cne 'attempt' -or $row.round -isnot [long] -or $row.round -ne $round -or
                $row.task -cne $task -or $row.ok -isnot [bool] -or !$row.ok -or $row.exit_code -ne 0) {
                throw "Missing, reordered or failed attempt: $task round $round"
            }
            $data = $row.data
            if ($data.fixture -cne 'timing/v1' -or $data.task -cne $task -or $data.image -notmatch '^rust@sha256:[a-f0-9]{64}$' -or
                $data.project_files -isnot [long] -or $data.project_files -lt 0 -or
                $data.project_bytes -isnot [long] -or $data.project_bytes -lt 0 -or
                $data.scenario_ms -isnot [long] -or $data.scenario_ms -le 0) { throw "Invalid timing data: $task" }
            $project = $data.image, $data.project_files, $data.project_bytes -join ':'
            if ($i -eq 0 -and $round -eq 0) { $projects[$task] = $project }
            if ($projects[$task] -cne $project) { throw "Image or workload changed: $task" }
            if (!$round) { continue }
            if ($isBaseline) { $before[$task] += $data.scenario_ms }
            else { $after[$task] += $data.scenario_ms }
        }
    }
}

$results = foreach ($task in $tasks) {
    $center = Get-Median $before[$task]
    $mad = Get-Median ($before[$task] | ForEach-Object { [math]::Abs($_ - $center) })
    # Robust three-sigma screening rule, rounded up to whole milliseconds.
    $limit = [math]::Ceiling($center + 3 * 1.4826 * $mad)
    $current = Get-Median $after[$task]
    [ordered]@{
        task = $task; baseline_ms = $center; mad_ms = $mad; limit_ms = $limit
        candidate_ms = $current; delta_pct = [math]::Round(100 * ($current - $center) / $center, 2)
        regression = $current -gt $limit
    }
}
[ordered]@{
    kind = 'timing_comparison'; workload_sha256 = $reference.workload_sha256
    baseline_revision = $reference.revision; candidate_revision = $meta.revision
    baseline_binary = $reference.binary_sha256; candidate_binary = $meta.binary_sha256
    baseline_samples = $Baseline.Count * $reference.samples; candidate_samples = $meta.samples
    scenarios = $results
} | ConvertTo-Json -Depth 4 -Compress
if ($results.regression -contains $true) { throw 'Timing regression: candidate median exceeds its baseline budget.' }
