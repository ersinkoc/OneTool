#requires -Version 7.3
# Local capacity screen, not a cross-host speed comparison. See docs/benchmarks.md.
[CmdletBinding()]
param([Parameter(Mandatory)][string]$Report)
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'scale.ps1')
Set-StrictMode -Version Latest

# Freeze limits before testing a candidate. Do not fit them to report data.
$budgets = [ordered]@{
    medium = [ordered]@{total_ns=7000000000L; host_peak_bytes=48MB; container_peak_bytes=32MB; retained_bytes=10MB; written_bytes=16MB}
    large = [ordered]@{total_ns=12000000000L; host_peak_bytes=128MB; container_peak_bytes=96MB; retained_bytes=36MB; written_bytes=60MB}
}
$lines = @(Get-Content -LiteralPath $Report -Encoding utf8 -TotalCount 65)
$rows = @($lines | ConvertFrom-Json -AsHashtable)
if ($rows.Count -lt 14 -or $rows.Count -ne $lines.Count) { throw 'Incomplete scale report.' }
$meta = $rows[0]
$n = $meta.samples
$end = $rows[-1]
if ($meta.kind -cne 'environment' -or $meta.suite -cne 'scale' -or $meta.metric -cne 'total_ns' -or
    $meta.model -cne 'none' -or $meta.profile -cne 'cargo test' -or $meta.optimized -ne '0' -or
    $meta.debug_assertions -isnot [bool] -or !$meta.debug_assertions -or
    $meta.binary_sha256 -notmatch '^[a-f0-9]{64}$' -or $meta.workload_sha256 -notmatch '^[a-f0-9]{64}$' -or
    $n -isnot [long] -or $n -notin 5..30 -or $rows.Count -ne 2 * ($n + 1) + 2 -or
    $end.kind -cne 'scale_summary' -or $end.attempts -ne ($rows.Count - 2) -or $end.scenarios.Count -ne 2) {
    throw 'Invalid or incomplete scale report.'
}
$attempts = @()
$index = 1
foreach ($round in 0..$n) {
    foreach ($task in $budgets.Keys) {
        $row = $rows[$index++]
        if ($row.kind -cne 'attempt' -or $row.task -cne $task -or $row.round -isnot [long] -or $row.round -ne $round -or
            $row.ok -isnot [bool] -or !$row.ok -or $row.exit_code -isnot [long] -or $row.exit_code -ne 0) {
            throw "Failed or missing attempt: $task round $round"
        }
        $data = $row.data
        $hostPeak = $data.host_peak_bytes
        $data.Remove('host_peak_bytes')
        $wire = 'SCALE ' + (ConvertTo-Json -InputObject $data -Compress)
        $checked = Read-ScaleRecord @($wire) $task
        if (!$checked -or !$checked.container_peak_bytes -or $hostPeak -isnot [long] -or $hostPeak -le 0) {
            throw "Invalid or unavailable measurement: $task round $round"
        }
        $data.host_peak_bytes = $hostPeak
        $attempts += [pscustomobject]$row
    }
}
# Recompute the decision from every attempt, including first-round resource peaks.
$summary = @(Get-ScaleSummary $attempts $n)
$results = foreach ($i in 0..1) {
    $item = $summary[$i]
    $saved = $end.scenarios[$i]
    if (!$item.complete -or $saved.complete -isnot [bool] -or !$saved.complete -or $saved.task -cne $item.task -or $saved.warm -ne $n) {
        throw 'Inconsistent scale summary.'
    }
    $limits = $budgets[$item.task]
    $exceeded = foreach ($key in $limits.Keys) {
        $value = $item.metrics[$key]
        if ($key -eq 'total_ns') { $value = $value.median }
        if ($value -gt $limits[$key]) { $key }
    }
    [ordered]@{task=$item.task; metrics=$item.metrics; limits=$limits; exceeded=@($exceeded)}
}
[ordered]@{kind='scale_budget'; samples=$n; scenarios=$results} | ConvertTo-Json -Depth 6 -Compress
if (@($results | Where-Object { $_.exceeded.Count }).Count) { throw 'Scale budget exceeded.' }
