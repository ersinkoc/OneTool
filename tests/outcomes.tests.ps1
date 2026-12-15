#requires -Version 7.3
# Synthetic protocol inputs, never used as evaluation results.
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'outcomes.ps1')

function New-Attempt($Task, $Verification, $Repairs, $Stopped = $false) {
    $raw = @{
        fixture='outcomes/v1'; source='scripted'; task=$Task; verification=$Verification
        image='rust@sha256:' + ('a' * 64); calls=2; retries=0; tools=1; repairs=$Repairs
        completed=[int]($Task -notin 'stall','rerun'); pending=$false; no_progress=$Stopped
        reported=2; missing=0; input=100; output=10; cached=50
    }
    $line = 'OUTCOMES ' + ($raw | ConvertTo-Json -Compress)
    $data = Read-OutcomeRecord @('unrelated output', $line) $Task
    if (!(Test-Outcome $data $Task)) { throw "Invalid positive case: $Task" }
    [pscustomobject]@{task=$Task; data=$data; ok=$true; exit_code=0}
}
$rows = @(
    New-Attempt calculator passed 0
    New-Attempt offline unavailable 0
    New-Attempt stale failed 1
    New-Attempt repair passed 1
    New-Attempt architecture 'not required' 0
    New-Attempt stall unavailable 0 $true
    New-Attempt rerun unavailable 0
    New-Attempt conflict unavailable 0
    New-Attempt stream unavailable 0
)
$result = Get-OutcomeSummary $rows
if ($result.checkable -ne 4 -or $result.verified -ne 2 -or $result.first_try -ne 1 -or
    $result.verified_rate -ne 0.5 -or $result.first_try_rate -ne 0.25 -or $result.unavailable -ne 1 -or
    $result.verification_failed -ne 1 -or $result.recovery_rate -ne 1 -or
    $result.failed_repairs -ne 1 -or $result.failed_repair_rate -ne 0.5 -or $result.no_progress_rate -ne 0.5 -or
    $result.false_stops -or $result.synthetic_tokens.per_verified -ne 220 -or $result.synthetic_tokens.cached -ne 200) {
    throw 'Expected independent cohorts, including unavailable checks and cached tokens as a subset.'
}
$line = 'OUTCOMES ' + ($rows[0].data | ConvertTo-Json -Compress)
foreach ($bad in @($line,$line), @('OUTCOMES {'), @($line.Replace('scripted','live')),
    @($line.Replace('calculator','offline')), @($line.Replace('"input":100','"input":"100"')),
    @($line.Replace('"input":100','"input":100,"diagnostic":"private"'))) {
    if (Read-OutcomeRecord $bad calculator) { throw 'Accepted mixed, invalid or ambiguous evidence.' }
}
if (Read-OutcomeRecord ($line.Replace('OUTCOMES {','OUTCOMES [{') + ']') calculator) { throw 'Array accepted' }
$rows[0].data.pending = $true
if (Test-Outcome $rows[0].data calculator) { throw 'Undelivered success' }
$rows[0].data.pending = $false
$rows[0].data.source = 'live'
try { $null = Get-OutcomeSummary $rows; throw 'Mixed sources accepted' }
catch { if (!$_.Exception.Message.Contains('Cannot mix')) { throw } }
$rows[0].data.source = 'scripted'
$rows[0].ok = $false # a failed held-out check despite a passing CLI observation
$rows[3].ok = $false
$result = Get-OutcomeSummary $rows
if ($result.verified -or $result.checkable -ne 4 -or $result.recovery_rate -ne (2/3) -or
    $null -ne $result.failed_repair_rate -or $null -ne $result.synthetic_tokens.per_verified) { throw 'Failed tests counted as success.' }
$rows[6].data.no_progress = $true
$rows[6].ok = Test-Outcome $rows[6].data rerun
$rows[1].data = @{scenario_ms=9}
$rows[1].ok = $false
$rows[5].data = @{scenario_ms=12}
$rows[5].ok = $false
$result = Get-OutcomeSummary $rows
if ($rows[6].ok -or $result.false_stops -ne 1 -or $result.unknown_stops -ne 1 -or $null -ne $result.no_progress_rate -or
    $result.missing_evidence -ne 1 -or $result.checkable -ne 4 -or $null -ne $result.synthetic_tokens) { throw 'Missing evidence or false stop hidden.' }
$rows[0].ok = $true
$rows[0].data.missing = 1
$rows[0].data.reported = 1
$result = Get-OutcomeSummary @($rows[0])
if ($result.verified -ne 1 -or $null -ne $result.synthetic_tokens -or $null -ne $result.recovery_rate) { throw 'Fabricated usage or rate.' }
'Outcome metrics contract passed.'
