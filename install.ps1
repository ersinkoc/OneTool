#requires -Version 5.1
# Install the pinned Windows release without elevation or PATH changes.
[CmdletBinding()]
param(
    [ValidateNotNullOrEmpty()]
    [string] $InstallDir = (Join-Path $HOME '.local\bin'),
    [ValidateNotNullOrEmpty()]
    [string] $ReleaseDir
)

$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$version = '0.0.1'
$asset = 'onetool-windows-x86_64.exe'
$base = "https://github.com/ersinkoc/OneTool/releases/download/v$version"
$arch = [Runtime.InteropServices.RuntimeInformation]::OSArchitecture
if ([Environment]::OSVersion.Platform -ne 'Win32NT' -or $arch -ne 'X64') {
    throw 'This installer requires x64 Windows. See the README for source builds.'
}

$dir = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($InstallDir)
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
if (($env:Path -split ';') -contains $dir) {
    Write-Output 'Next: onetool login'
} else {
    Write-Output "Use the full path above or add $dir to PATH."
}
