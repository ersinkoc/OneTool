#requires -Version 7.3
# Deterministic contract checks for compare-timing.ps1, not performance samples.
$ErrorActionPreference = 'Stop'
$compare = Join-Path $PSScriptRoot 'compare-timing.ps1'
$dir = New-Item -ItemType Directory -Path ".temp_files/timing test Ω $([guid]::NewGuid())"
function New-Report {
    @{
        kind='environment'; suite='timing'; metric='scenario_ms'; model='scripted loopback'; samples=5
        profile='cargo test'; optimized='0'; debug_assertions=$true; cache='local'; dirty=$false
        platform='windows'; rust='rustc'; pwsh='7.7'; docker='linux'; engine_limits='4/8000000'
        revision='a'*40; binary_sha256='b'*64; workload_sha256='c'*64; run_id=[guid]::NewGuid().ToString()
    }
    foreach ($round in 0..5) {
        foreach ($task in 'inspect','build','stream','conflict','long') {
            # Warm median 100, MAD 2. First run must not affect either.
            @{
                kind='attempt'; round=$round; task=$task; ok=$true; exit_code=0
                data=@{
                    fixture='timing/v1'; task=$task; image='rust@sha256:' + ('a'*64)
                    project_files=1; project_bytes=10; scenario_ms=@(9000,96,98,100,102,104)[$round]
                }
            }
        }
    }
    @{kind='warm_summary'; attempts=25; failed_tests=0}
}
function Save-Report($Rows, $Path) {
    $Rows | ForEach-Object { ConvertTo-Json -InputObject $_ -Depth 4 -Compress } | Set-Content -LiteralPath $Path
}
function Expect-Rejection([scriptblock]$Run, $Message) {
    try { $null = & $Run }
    catch { if ($_.Exception.Message.Contains($Message)) { return }; throw }
    throw "Expected failure: $Message"
}
try {
    $base = 1..4 | ForEach-Object { Join-Path $dir.FullName "before$_.jsonl" }
    foreach ($path in $base) { Save-Report (New-Report) $path }
    $path = Join-Path $dir.FullName 'after.jsonl'
    $rows = New-Report
    $rows[0].binary_sha256 = 'f'*64
    $rows[0].revision = 'd'*40
    $build = @($rows | Where-Object { $_.task -eq 'build' -and $_.round -gt 0 })
    foreach ($row in $build) { $row.data.scenario_ms = 109 }
    Save-Report $rows $path
    $run = { & $compare -Baseline $base -Candidate $path }
    $result = & $run | ConvertFrom-Json
    $check = $result.scenarios | Where-Object task -eq build
    if ($result.scenarios.Count -ne 5 -or $result.baseline_samples -ne 20 -or $result.candidate_samples -ne 5 -or
        $check.baseline_ms -ne 100 -or $check.mad_ms -ne 2 -or $check.limit_ms -ne 109 -or
        $check.delta_pct -ne 9 -or $check.regression) { throw 'Incorrect variance budget or boundary' }
    foreach ($row in $build) { $row.data.scenario_ms = 110 }
    Save-Report $rows $path
    Expect-Rejection $run 'Timing regression'
    Expect-Rejection { & $compare -Baseline $base[0..2] -Candidate $path } 'four independent'
    Expect-Rejection { & $compare -Baseline $base -Candidate $base[0] } 'Duplicate'
    $rows = New-Report
    $rows[0].docker = 'different'
    Save-Report $rows $path
    Expect-Rejection $run 'field: docker'
    $rows = New-Report
    $rows[0].workload_sha256 = 'e'*64
    Save-Report $rows $path
    Expect-Rejection $run 'field: workload_sha256'
    $rows = New-Report
    $rows[8].data.project_bytes++
    Save-Report $rows $path
    Expect-Rejection $run 'Image or workload changed'
    $rows = New-Report
    $rows[1].ok = $false
    Save-Report $rows $path
    Expect-Rejection $run 'failed attempt'
    Save-Report $rows[0..30] $path
    Expect-Rejection $run 'Incomplete'
    Set-Content -LiteralPath $path -Value $null
    Expect-Rejection $run 'Expected a current timing report'
    'Timing comparison contract passed.'
} finally {
    foreach ($file in (Get-ChildItem -LiteralPath $dir.FullName -File -Filter '*.jsonl')) {
        Remove-Item -LiteralPath $file.FullName
    }
    [IO.Directory]::Delete($dir.FullName)
}
