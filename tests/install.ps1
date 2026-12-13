# Run with the Windows release asset as the only argument. No network or account required.
param([Parameter(Mandatory)][string] $Binary)
$ErrorActionPreference = 'Stop'
$installer = Join-Path $PSScriptRoot '..\install.ps1'
$root = Join-Path $PSScriptRoot ('..\.temp_files\install-' + [guid]::NewGuid().ToString('N'))
$dir = Join-Path $root ('test path ' + [char]0x03a9)
$exe = [IO.Path]::GetFullPath((Join-Path $dir 'onetool.exe'))
try {
    [void](New-Item -ItemType Directory -Path $root -Force)
    $asset = Split-Path -Leaf $Binary
    Copy-Item -LiteralPath $Binary -Destination $root
    $hash = (Get-FileHash -LiteralPath $Binary).Hash.ToLowerInvariant()
    Set-Content -LiteralPath (Join-Path $root 'SHA256SUMS') -Value "$hash  $asset" -Encoding ASCII
    $help = & $installer -Help | Out-String
    if ($help -notmatch 'PATH' -or $help -notmatch 'ReleaseDir') { throw 'Incomplete help' }
    # Only the test process sees this temporary search directory.
    $beforePath = $env:Path
    try {
        $env:Path = "$beforePath;$dir\"
        & $installer -InstallDir $dir -ReleaseDir $root
        throw 'Search directory accepted'
    } catch {
        if ($_.Exception.Message -notlike '*already on PATH*') { throw }
    } finally {
        $env:Path = $beforePath
    }
    if (Test-Path -LiteralPath $exe) { throw 'Unexpected installation' }
    $message = & $installer -InstallDir $dir -ReleaseDir $root | Out-String
    if (!$message.Contains($exe) -or $message -notmatch 'login') { throw 'Missing next command' }
    & $installer -InstallDir $dir -ReleaseDir $root
    if ($env:Path -cne $beforePath) { throw 'Installer changed PATH' }
    $version = & $exe --version
    if ($LASTEXITCODE -ne 0 -or $version -ne 'onetool 0.0.1') { throw 'Incorrect release version' }
    $before = (Get-FileHash -LiteralPath $exe).Hash
    try {
        Set-Content -LiteralPath (Join-Path $root $asset) -Value 'damaged'
        & $installer -InstallDir $dir -ReleaseDir $root
        throw 'Corrupt asset accepted'
    } catch {
        if ($_.Exception.Message -notlike '*SHA-256 mismatch*') { throw }
    }
    if ((Get-FileHash -LiteralPath $exe).Hash -ne $before) { throw 'Original file changed' }
    if (@(Get-ChildItem -LiteralPath $dir -Force).Count -ne 1) { throw 'Staging file left behind' }
    Write-Output 'Windows installer checks passed.'
} finally {
    if (Test-Path -LiteralPath $root) { Remove-Item -LiteralPath $root -Recurse -Force }
}
