#Requires -Version 7.4
# Validate redirected output from the CLI fixtures, without fetching schemas.
param([switch]$ExitCriteria)
$ErrorActionPreference = 'Stop'
Push-Location (Join-Path $PSScriptRoot '..')
try {
    $result = Get-Content docs/schemas/result-v1.schema.json -Raw
    $event = Get-Content docs/schemas/event-v1.schema.json -Raw | ConvertFrom-Json -AsHashtable
    # Test-Json doesn't resolve external references by default. Inline the local
    # result schema and keep its document-relative count definitions at root.
    $payload = $event.oneOf[2].properties.result
    if ($payload.'$ref' -ne 'result-v1.schema.json') { throw 'Unexpected result schema reference' }
    $event.oneOf[2].properties.result = $result | ConvertFrom-Json -AsHashtable
    $event['$defs'] = $event.oneOf[2].properties.result['$defs']
    $schema = $event | ConvertTo-Json -Depth 40 -Compress

    $log = & cargo test --locked -j 1 --bin onetool acceptance::workflow::automation:: -- --test-threads=1 --nocapture 2>&1
    if ($LASTEXITCODE) { $log; throw 'CLI fixtures failed' }
    $events = $results = 0
    foreach ($line in $log) {
        if ([string]$line -notmatch '^WIRE (.+)$') { continue }
        $json = $Matches[1]
        $parsed = $json | ConvertFrom-Json -AsHashtable
        if ($parsed -is [Collections.IDictionary] -and $parsed.ContainsKey('event')) {
            if (!(Test-Json -Json $json -Schema $schema)) { throw 'Invalid session event' }
            $events++
        } else {
            if (!(Test-Json -Json $json -Schema $result)) { throw 'Invalid task result' }
            $results++
        }
    }
    if (!$results -or !$events) { throw 'Missing automation samples' }
    Write-Output "Validated $results JSON results and $events JSONL events."
    if ($ExitCriteria) {
        # Require a real run of each named case. A missing cargo filter alone
        # succeeds with zero tests, and an ignored test also exits successfully.
        $fixture = 'acceptance::workflow::automation::unattended::open_stdin_holds_edit_until_review_and_preserves_unrelated_changes'
        if (-not ($log -match "^test $([regex]::Escape($fixture)) \.\.\. ")) {
            throw 'Missing open-stdin fixture'
        }
        if (-not ($log -match '^test result: ok\. [1-9]\d* passed; 0 failed; 0 ignored;')) {
            throw 'Incomplete automation test run'
        }
        $cases = @(
            'acceptance::legacy_resume_preserves_checkpoint_on_hardlink'
            'acceptance::workflow::terminal::terminal_verbose_pipes_keep_previews_private_and_resume_normally'
            'acceptance::workflow::exits::exit_contract_approval_stops_queue_and_rechecks_on_resume'
            'acceptance::workflow::modes::working_mode_edit_resumes_partial_journal_only_after_approval'
            'acceptance::workflow::restore::restore_checkpoint_preview_decline_apply_and_reopen'
            'session::tests::journal::journal_cancellation_recovers_without_replaying_or_replacing_backup'
            'session::publication::restore::tests::restore_checkpoint_cancellation_and_retry'
        )
        $checks = & cargo test --locked -j 1 --bin onetool -- --test-threads=1 --exact @cases 2>&1
        if ($LASTEXITCODE) { $checks; throw 'Recovery or compatibility checks failed' }
        foreach ($case in $cases) {
            if ($checks -cnotcontains "test $case ... ok") { throw "Missing or skipped: $case" }
        }
        Write-Output "Passed $($cases.Count) additional approval, privacy, recovery and legacy checks."
    }
} finally {
    Pop-Location
}
