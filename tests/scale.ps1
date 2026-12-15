#requires -Version 7.3
# Helpers for quality.ps1 -Suite scale. Never forward test logs or unknown fields.
function Invoke-ScaleProbe($Exe, $Task) {
    $start = [Diagnostics.ProcessStartInfo]::new($Exe)
    $start.UseShellExecute = $false
    $start.RedirectStandardOutput = $true
    $start.RedirectStandardError = $true
    foreach ($arg in '--exact', "session::tests::phases::scale::$Task", '--test-threads=1', '--nocapture') {
        $start.ArgumentList.Add($arg)
    }
    $child = [Diagnostics.Process]::Start($start)
    try {
        # Drain separately: harness stdout can interleave with a SCALE stderr line.
        $out = $child.StandardOutput.ReadToEndAsync()
        $err = $child.StandardError.ReadToEndAsync()
        $peak = 0L
        $timer = [Diagnostics.Stopwatch]::StartNew()
        while (!$child.WaitForExit(50)) {
            if ($timer.Elapsed.TotalMinutes -gt 10) {
                $child.Kill($true)
                if (!$child.WaitForExit(5000)) { throw 'Scale test did not stop' }
                return [ordered]@{exit_code=$null; data=$null; ok=$false}
            }
            $child.Refresh()
            try { $peak = [math]::Max($peak, $child.PeakWorkingSet64) }
            catch [InvalidOperationException] { if (!$child.HasExited) { throw } }
        }
        $log = $err.GetAwaiter().GetResult() -split '\r?\n'
        $passed = $out.GetAwaiter().GetResult() -cmatch 'test result: ok\. 1 passed; 0 failed; 0 ignored;'
        $data = Read-ScaleRecord $log $Task
        if ($data) { $data.host_peak_bytes = $peak }
        [ordered]@{
            exit_code = $child.ExitCode; data = $data
            ok = ($passed -and $child.ExitCode -eq 0 -and $peak -gt 0 -and $null -ne $data -and $null -ne $data.container_peak_bytes)
        }
    } finally { $child.Dispose() }
}

function Read-ScaleRecord($Log, $Task) {
    $records = @($Log -cmatch '^SCALE ')
    if ($records.Count -ne 1) { return }
    try { $row = $records[0].Substring(6) | ConvertFrom-Json -AsHashtable -ErrorAction Stop }
    catch { return }
    $files = @{ medium = 1024; large = 4096 }[$Task]
    if (!$files -or $row -isnot [Collections.IDictionary] -or $row.fixture -cne 'scale/v1' -or
        $row.task -cne $Task -or $row.image -cnotmatch '^rust@sha256:[0-9a-f]{64}$') { return }
    $metrics = 'project_files','project_bytes','snapshot_request_bytes','snapshot_response_bytes',
        'backup_bytes','checkpoint_bytes','retained_bytes','written_bytes','container_peak_bytes',
        'import_ns','first_action_ns','snapshot_ns','checkpoint_ns','reload_ns','restore_ns','resume_ns','total_ns'
    if ($row.Count -ne ($metrics.Count + 3)) { return }
    foreach ($key in $metrics) {
        if (!$row.Contains($key)) { return }
        if ($key -eq 'container_peak_bytes' -and $null -eq $row[$key]) { continue }
        if ($row[$key] -isnot [long] -or $row[$key] -le 0) { return }
    }
    if ($row.project_files -ne $files -or $row.project_bytes -ne $files * 2048 -or
        $row.import_ns -gt $row.first_action_ns -or $row.reload_ns + $row.restore_ns -gt $row.resume_ns -or
        $row.first_action_ns + $row.snapshot_ns + $row.checkpoint_ns + $row.resume_ns -gt $row.total_ns -or
        $row.retained_bytes -ne $row.checkpoint_bytes + $row.backup_bytes -or
        $row.written_bytes -le $row.retained_bytes) { return }
    return $row
}

function Get-ScaleSummary($Rows, $Samples) {
    foreach ($task in 'medium','large') {
        $all = @($Rows | Where-Object task -CEQ $task)
        $warm = @($all | Where-Object { $_.round -gt 0 -and $_.ok })
        $valid = $all.Count -eq ($Samples + 1) -and $warm.Count -eq $Samples -and $all[0].ok
        foreach ($i in 0..$Samples) {
            if (!$valid -or $all[$i].round -ne $i -or $all[$i].exit_code -ne 0 -or
                $all[$i].data.image -cne $Rows[0].data.image) { $valid = $false; break }
        }
        $metrics = [ordered]@{}
        if ($valid) {
            foreach ($key in 'first_action_ns','snapshot_ns','checkpoint_ns','resume_ns','total_ns') {
                $sorted = @($warm | ForEach-Object { $_.data[$key] } | Sort-Object)
                $metrics[$key] = [ordered]@{
                    min = $sorted[0]; max = $sorted[-1]
                    median = ($sorted[[math]::Floor(($Samples-1)/2)] + $sorted[[math]::Floor($Samples/2)]) / 2
                    p95 = if ($Samples -ge 20) { $sorted[[math]::Ceiling($Samples * 0.95) - 1] }
                }
            }
            foreach ($key in 'container_peak_bytes','host_peak_bytes','retained_bytes','written_bytes','checkpoint_bytes') {
                $metrics[$key] = ($all | ForEach-Object { $_.data[$key] } | Measure-Object -Maximum).Maximum
            }
        }
        [ordered]@{task=$task; complete=$valid; warm=$warm.Count; metrics=$metrics}
    }
}
