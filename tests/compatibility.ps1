#Requires -Version 7.4
# Compile the same acceptance module against both revisions. Only temporary
# copies get the test module; neither the checkout nor real sessions are used as fixtures.
param(
    # The published release whose sessions the checkout must read.
    [ValidateSet('v0.8.1', 'v0.8.0', 'v0.7.7', 'v0.7.6', 'v0.7.5', 'v0.7.4', 'v0.7.3', 'v0.7.2', 'v0.7.1', 'v0.7.0', 'v0.6.0', 'v0.5.0', 'v0.4.0', 'v0.3.0', 'v0.2.0', 'v0.1.0', 'v0.0.11')]
    [string]$Baseline = 'v0.8.1'
)
$ErrorActionPreference = 'Stop'
$release = @{
    'v0.8.1'  = '803889e246bfe532749bdec1418435ebdb909d51'
    'v0.8.0'  = '25832db2785662e9c4b6ad4762acff5d28f3bc55'
    'v0.7.7'  = '6f0936c552f61548cad2619a4dee5ba75525876f'
    'v0.7.6'  = 'b6c6d2dcc4da44a9e0bfa87d168fb2c563ec579a'
    'v0.7.5'  = 'd5da17de47a2ff00a69a6c3d576fad1a2812eecb'
    'v0.7.4'  = '64cc9ae55f814fed64037599aec1088d4b8b5276'
    'v0.7.3'  = '83b551d29e21c54e9dd4fb1a8c68525a8e1262ec'
    'v0.7.2'  = 'c8c2d41aa49c9c5c3e6453c6c793e3924eb7ebf1'
    'v0.7.1'  = '68eff7c18f5e7bec7aff5cf6ce78427a23477c3a'
    'v0.7.0'  = '52cd8acbc8344e02d9fb122ff677e7e7bfd0530d'
    'v0.6.0'  = '26e2c2e7b9b9171a50d23b88c93871deba43d0a2'
    'v0.5.0'  = '5a11b639e068eb1af1f897f6a39f3a5e530ca16f'
    'v0.4.0'  = 'd84928995aee83a91fdd59a52d48d087c2c3a063'
    'v0.3.0'  = '831d3ba4574f5741d46c80362b589b62f77f1ec4'
    'v0.2.0'  = 'aef849c7bea5114a8f3c37b594a4f4900ea515a9'
    'v0.1.0'  = '99941fb679cec09151d10419cad5060e8a659ce1'
    'v0.0.11' = 'df4d445db47e7d702ce2edcf969dc43fe330ed3f'
}[$Baseline]
# Files the release compiles in with include_str!, beyond src and the SSE fixtures.
$included = @{
    'v0.8.1'  = @('docs/cli.md', 'docs/compatibility.md', 'docs/workspace.md', 'tests/live')
    'v0.8.0'  = @('docs/cli.md', 'docs/compatibility.md', 'tests/live')
    'v0.7.7'  = @('docs/cli.md', 'docs/compatibility.md', 'tests/live')
    'v0.7.6'  = @('docs/cli.md', 'docs/compatibility.md', 'tests/live')
    'v0.7.5'  = @('docs/cli.md', 'docs/compatibility.md', 'tests/live')
    'v0.7.4'  = @('docs/cli.md', 'docs/compatibility.md', 'tests/live')
    'v0.7.3'  = @('docs/cli.md', 'docs/compatibility.md', 'tests/live')
    'v0.7.2'  = @('docs/cli.md', 'docs/compatibility.md', 'tests/live')
    'v0.7.1'  = @('docs/cli.md', 'docs/compatibility.md', 'tests/live')
    'v0.7.0'  = @('docs/cli.md', 'docs/compatibility.md', 'tests/live')
    'v0.6.0'  = @('docs/cli.md', 'docs/compatibility.md', 'tests/live')
    'v0.5.0'  = @('docs/cli.md', 'docs/compatibility.md', 'tests/live')
    'v0.4.0'  = @('docs/cli.md', 'docs/compatibility.md')
    'v0.3.0'  = @('docs/cli.md', 'docs/compatibility.md')
    'v0.2.0'  = @('docs/cli.md', 'docs/compatibility.md')
    'v0.1.0'  = @('docs/cli.md')
    'v0.0.11' = @()
}[$Baseline]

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
        git archive --format=zip "--output=$scratch/release.zip" $release -- Cargo.toml Cargo.lock README.md src tests/answer.sse tests/bash.sse @included
        if ($LASTEXITCODE) { throw "Local $Baseline source required" }
        [IO.Compression.ZipFile]::ExtractToDirectory("$scratch/release.zip", $old)
        $null = New-Item -ItemType Directory -Path $new, "$new/tests", "$new/docs"
        Copy-Item Cargo.toml, Cargo.lock, README.md, src -Destination $new -Recurse
        Copy-Item tests/answer.sse, tests/bash.sse -Destination "$new/tests"
        Copy-Item docs/cli.md, docs/compatibility.md, docs/workspace.md -Destination "$new/docs"
        Copy-Item tests/live -Destination "$new/tests" -Recurse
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
        Write-Output "Round trip passed against $Baseline ($release)"
    } finally {
        Remove-Item -LiteralPath $scratch -Recurse -Force
    }
} finally {
    Pop-Location
}
