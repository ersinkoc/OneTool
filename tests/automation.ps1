#Requires -Version 7.4
# Validate redirected output from the CLI fixtures, without fetching schemas.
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
        if (($json | ConvertFrom-Json -AsHashtable).ContainsKey('event')) {
            if (!(Test-Json -Json $json -Schema $schema)) { throw 'Invalid session event' }
            $events++
        } else {
            if (!(Test-Json -Json $json -Schema $result)) { throw 'Invalid task result' }
            $results++
        }
    }
    if (!$results -or !$events) { throw 'Missing automation samples' }
    Write-Output "Validated $results JSON results and $events JSONL events."
} finally {
    Pop-Location
}
