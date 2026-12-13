#requires -Version 5.1
# Install the pinned Windows release without elevation or PATH changes.
[CmdletBinding()]
param(
    [ValidateNotNullOrEmpty()]
    [string] $InstallDir = (Join-Path $HOME '.onetool\bin'),
    [ValidateNotNullOrEmpty()]
    [string] $ReleaseDir,
    [switch] $Help
)

if ($Help) {
    @'
Usage: .\install.ps1 [-InstallDir DIR] [-ReleaseDir DIR] [-Help]

Install OneTool for x64 Windows. No administrator rights or PATH edits.
  -InstallDir  Destination outside PATH (default: $HOME\.onetool\bin).
  -ReleaseDir  Use a local binary and SHA256SUMS instead of GitHub.
  -Help        Print this help without downloading or installing anything.

The SHA-256 and version are checked before replacement. Re-run to reinstall.
Next: & "$HOME\.onetool\bin\onetool.exe" login
'@
    return
}

$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$version = '0.0.3'
$asset = 'onetool-windows-x86_64.exe'
$base = "https://github.com/ersinkoc/OneTool/releases/download/v$version"
$arch = [Runtime.InteropServices.RuntimeInformation]::OSArchitecture
if ([Environment]::OSVersion.Platform -ne 'Win32NT' -or $arch -ne 'X64') {
    throw 'This installer requires x64 Windows. See the README for source builds.'
}

$dir = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($InstallDir)
foreach ($entry in ($env:Path -split ';')) {
    $entry = [Environment]::ExpandEnvironmentVariables($entry.Trim().Trim('"'))
    if (!$entry) { continue }
    try {
        $searchDir = [IO.Path]::GetFullPath($entry)
    } catch [ArgumentException], [NotSupportedException] {
        continue # Not a valid filesystem path.
    }
    if ($dir.TrimEnd('\') -eq $searchDir.TrimEnd('\')) {
        throw "Directory already on PATH: $dir. Choose another -InstallDir."
    }
}
[void][IO.Directory]::CreateDirectory($dir)
$target = Join-Path $dir 'onetool.exe'
if (Test-Path -LiteralPath $target) {
    $existing = Get-Item -LiteralPath $target -Force
    if ($existing.PSIsContainer -or ($existing.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
        throw "Not a regular file: $target"
    }
}

# Stage alongside the target so a failed download never truncates an installed copy.
$stage = Join-Path $dir ('.onetool-' + [guid]::NewGuid().ToString('N') + '.exe')
try {
    if ($ReleaseDir) {
        $manifest = Get-Content -LiteralPath (Join-Path $ReleaseDir 'SHA256SUMS')
        Copy-Item -LiteralPath (Join-Path $ReleaseDir $asset) -Destination $stage
    } else {
        $response = Invoke-WebRequest -UseBasicParsing -Uri "$base/SHA256SUMS" -TimeoutSec 30
        $manifest = [Text.Encoding]::ASCII.GetString($response.RawContentStream.ToArray()) -split "`n"
        Invoke-WebRequest -UseBasicParsing -Uri "$base/$asset" -OutFile $stage -TimeoutSec 120
    }
    $hash = (Get-FileHash -LiteralPath $stage -Algorithm SHA256).Hash
    $entries = @($manifest | Where-Object { $_.TrimEnd().EndsWith("  $asset") })
    if ($entries.Count -ne 1 -or $entries[0].TrimEnd() -ne "$hash  $asset") {
        throw 'SHA-256 mismatch; existing installation unchanged.'
    }
    $result = & $stage --version
    if ($LASTEXITCODE -ne 0 -or $result -ne "onetool $version") {
        throw 'Unexpected binary version or startup failure.'
    }
    if ([IO.File]::Exists($target)) {
        # PowerShell coerces $null to an empty backup path for this overload.
        [IO.File]::Replace($stage, $target, [System.Management.Automation.Language.NullString]::Value)
    } else {
        [IO.File]::Move($stage, $target)
    }
} finally {
    if ([IO.File]::Exists($stage)) { [IO.File]::Delete($stage) }
}

Write-Output "Installed $result at $target"
$quoted = $target.Replace("'", "''")
Write-Output "Next: & '$quoted' login"
Write-Output "Help: & '$quoted' --help"
