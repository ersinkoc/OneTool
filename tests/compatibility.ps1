#Requires -Version 7.4
# Compile the same acceptance module against both revisions. Only temporary
# copies get the test module; neither the checkout nor real sessions are used as fixtures.
$ErrorActionPreference = 'Stop'
$release = 'df4d445db47e7d702ce2edcf969dc43fe330ed3f' # v0.0.11

function Invoke-Case($Tree, $Case) {
    $name = "acceptance::workflow::compatibility::$Case"
    $log = & cargo test --locked -j 1 --manifest-path "$Tree/Cargo.toml" --target-dir "$Tree/target" --bin onetool -- --exact $name --test-threads=1
    if ($LASTEXITCODE -or $log -cnotcontains "test $name ... ok") {
        $log
        throw "Failed or missing: $name"
    }
    Write-Output "Passed $name"
}

Push-Location (Join-Path $PSScriptRoot '..')
try {
    $scratch = Join-Path $PWD ".temp_files/compat-$([guid]::NewGuid())"
    $old = Join-Path $scratch 'release'
    $new = Join-Path $scratch 'candidate'
    $null = New-Item -ItemType Directory -Path $scratch
    try {
        git archive --format=zip "--output=$scratch/release.zip" $release -- Cargo.toml Cargo.lock README.md src tests/answer.sse tests/bash.sse
        if ($LASTEXITCODE) { throw 'Local v0.0.11 source required' }
        [IO.Compression.ZipFile]::ExtractToDirectory("$scratch/release.zip", $old)
        $null = New-Item -ItemType Directory -Path $new, "$new/tests", "$new/docs"
        Copy-Item Cargo.toml, Cargo.lock, README.md, src -Destination $new -Recurse
        Copy-Item tests/answer.sse, tests/bash.sse -Destination "$new/tests"
        Copy-Item docs/cli.md, docs/compatibility.md -Destination "$new/docs"
        foreach ($tree in $old, $new) {
            Copy-Item tests/compatibility/roundtrip.rs "$tree/src/acceptance/workflow/compatibility.rs"
            Add-Content -LiteralPath "$tree/src/acceptance/workflow.rs" -Value "`nmod compatibility;"
        }
        Invoke-Case $old 'seed'
        $sessions = "$scratch/case/.onetool/sessions"
        Move-Item -LiteralPath $sessions -Destination "$scratch/backup"
        Copy-Item -LiteralPath "$scratch/backup" -Destination $sessions -Recurse
        Invoke-Case $new 'upgrade'
        Move-Item -LiteralPath $sessions -Destination "$scratch/upgraded"
        Copy-Item -LiteralPath "$scratch/backup" -Destination $sessions -Recurse
        Invoke-Case $old 'rollback'
    } finally {
        Remove-Item -LiteralPath $scratch -Recurse -Force
    }
} finally {
    Pop-Location
}
