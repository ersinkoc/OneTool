#requires -Version 7.3
# Synthetic protocol tests, never used as measurements.
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'scale.ps1')
$check = Join-Path $PSScriptRoot 'check-scale.ps1'
$dir = New-Item -ItemType Directory -Path ".temp_files/scale Ω $([guid]::NewGuid())"
$path = Join-Path $dir.FullName 'test.jsonl'
function New-ScaleReport([int]$Samples) {
    @{kind='environment'; suite='scale'; metric='total_ns'; model='none'; profile='cargo test'; optimized='0';
      debug_assertions=$true; binary_sha256='a'*64; workload_sha256='b'*64; samples=$Samples}
    foreach ($round in 0..$Samples) {
        foreach ($task in 'medium','large') {
            $files = if ($task -eq 'medium') { 1024 } else { 4096 }
            $total = if ($round) { 7000000000L + $round - 3 } else { 99999999999L }
            @{kind='attempt'; round=$round; task=$task; exit_code=0; ok=$true; data=@{
                task=$task; fixture='scale/v1'; image='rust@sha256:' + ('c'*64)
                project_files=$files; project_bytes=$files*2048; host_peak_bytes=48MB; container_peak_bytes=32MB
                snapshot_request_bytes=10; snapshot_response_bytes=20; import_ns=1; first_action_ns=2
                snapshot_ns=3; checkpoint_ns=4; reload_ns=1; restore_ns=1; resume_ns=2; total_ns=$total
                backup_bytes=3MB; checkpoint_bytes=7MB; retained_bytes=10MB; written_bytes=16MB
            }}
        }
    }
    @{kind='scale_summary'; attempts=2*($Samples+1); scenarios=@(
        @{task='medium'; complete=$true; warm=$Samples}, @{task='large'; complete=$true; warm=$Samples})}
}
function Measure-Report($Rows) {
    $Rows | ForEach-Object { ConvertTo-Json -InputObject $_ -Depth 5 -Compress } | Set-Content -LiteralPath $path
    & $check -Report $path | ConvertFrom-Json
}
function Reject($Rows, $Message) {
    try { $null = Measure-Report $Rows } catch { if ($_.Exception.Message.Contains($Message)) { return }; throw }
    throw "Expected rejection: $Message"
}
try {
    $rows = New-ScaleReport 5
    $result = Measure-Report $rows
    $times = $result.scenarios[0].metrics.total_ns
    if ($times.median -ne 7000000000L -or $null -ne $times.p95) { throw 'Warm median or p95 error' }
    $rows[7].data.total_ns++
    Reject $rows 'budget exceeded'
    foreach ($key in 'host_peak_bytes','container_peak_bytes','written_bytes') {
        $rows = New-ScaleReport 5
        $rows[1].data[$key]++
        Reject $rows 'budget exceeded'
    }
    foreach ($key in 'container_peak_bytes','project_bytes','project_files','checkpoint_ns','retained_bytes') {
        $rows = New-ScaleReport 5
        $rows[2].data[$key] = $null
        Reject $rows 'unavailable measurement'
    }
    $rows = New-ScaleReport 5
    $rows[1].ok = $false
    Reject $rows 'Failed or missing'
    Reject $rows[0..12] 'Incomplete'
    $rows = New-ScaleReport 20
    foreach ($row in $rows) { if ($row.task -eq 'medium') { $row.data.total_ns -= 100 } }
    $result = Measure-Report $rows
    if ($result.scenarios[0].metrics.total_ns.p95 -ne 6999999916L) { throw 'Incorrect nearest-rank p95' }
    foreach ($bad in @('SCALE {'), @('SCALE {}','SCALE {}')) {
        if (Read-ScaleRecord $bad 'medium') { throw 'Accepted corrupt or duplicate records' }
    }
    'Scale contract passed.'
} finally {
    if (Test-Path -LiteralPath $path) { Remove-Item -LiteralPath $path }
    [IO.Directory]::Delete($dir.FullName)
}
