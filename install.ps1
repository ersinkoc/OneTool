#requires -Version 5.1
# Bind parameters in a child scope even when piped to Invoke-Expression.
# Only the intended PATH update should affect the calling shell.
& {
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

Install the x64 OneTool binary on 64-bit Windows and add it to your PATH.
Windows on Arm requires x64 emulation. No administrator required.
  -InstallDir  Destination (default: $HOME\.onetool\bin).
  -ReleaseDir  Use a local binary and SHA256SUMS instead of GitHub.
  -Help        Print this help without downloading or installing anything.

Downloads also require gh attestation verify. Local directories must be trusted.
The SHA-256 and version are checked before replacement. Re-run to reinstall.
Next: onetool login
'@
    return
}

$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$version = '0.0.11'
$asset = 'onetool-windows-x86_64.exe'
$base = "https://github.com/ersinkoc/OneTool/releases/download/v$version"
if ([Environment]::OSVersion.Platform -ne 'Win32NT' -or ![Environment]::Is64BitOperatingSystem) {
    throw 'The Windows release requires 64-bit Windows. See the README for source builds.'
}

$dir = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($InstallDir)
if ($dir.Contains(';')) { throw 'The install directory cannot contain a PATH separator (;).' }
function Add-PathEntry([string] $Current, [string] $Directory) {
    if (!$Current) { return $Directory }
    # Compare normalized paths, but preserve all unrelated entries verbatim.
    $entries = [Collections.Generic.List[string]]::new()
    $entries.Add($Directory)
    foreach ($raw in ($Current -split ';')) {
        $entry = [Environment]::ExpandEnvironmentVariables($raw.Trim().Trim('"'))
        # A relative entry may resolve differently in the next terminal.
        if ($entry -match '^(?:[A-Za-z]:[\\/]|[\\/]{2})') {
            try {
                $entry = [IO.Path]::GetFullPath($entry)
            } catch [ArgumentException], [NotSupportedException] {
                # Preserve unrecognized PATH entries instead of dropping them.
                $entries.Add($raw)
                continue
            }
            if ($Directory.TrimEnd('\') -eq $entry.TrimEnd('\')) { continue }
        }
        $entries.Add($raw)
    }
    return $entries -join ';'
}
# Windows can keep an executable mapped briefly after --version exits. Retry
# only the failed filesystem operation, never the download or binary launch.
function Invoke-StageOperation([scriptblock] $Operation) {
    $delay = 50
    for ($attempt = 0; ; $attempt++) {
        try {
            & $Operation
            return
        } catch {
            $cause = $_.Exception.GetBaseException()
            if ($attempt -ge 10 -or ($cause -isnot [IO.IOException] -and
                $cause -isnot [UnauthorizedAccessException]) -or
                ($cause.HResult -band 0xffff) -notin 5, 32, 33) { throw }
            Start-Sleep -Milliseconds $delay
            $delay = [Math]::Min(500, $delay * 2)
        }
    }
}
[void][IO.Directory]::CreateDirectory($dir)
$target = Join-Path $dir 'onetool.exe'
$replace = Test-Path -LiteralPath $target
if ($replace) {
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
    if (!$ReleaseDir) {
        gh attestation verify $stage --repo ersinkoc/OneTool `
            --signer-workflow ersinkoc/OneTool/.github/workflows/release.yml `
            --source-ref "refs/tags/v$version" --deny-self-hosted-runners
        if ($LASTEXITCODE -ne 0) {
            throw "Release attestation verification failed; existing installation unchanged. If v$version predates attestations, use its tag-pinned installer from the README."
        }
    }
    # The OS architecture label alone cannot tell us whether x64 emulation works.
    try {
        $result = & $stage --version
    } catch {
        throw "Could not start the verified x64 binary. Windows on Arm needs x64 emulation. See the README for source builds. $($_.Exception.Message)"
    }
    if ($LASTEXITCODE -ne 0 -or $result -ne "onetool $version") {
        throw 'Unexpected binary version or startup failure.'
    }
    Invoke-StageOperation {
        # A retry must not publish different bytes or turn a first install into
        # an overwrite if another process created the destination meanwhile.
        if (([IO.File]::GetAttributes($stage) -band [IO.FileAttributes]::ReparsePoint) -or
            (Get-FileHash -LiteralPath $stage -Algorithm SHA256).Hash -ne $hash) {
            throw 'Staged binary changed after verification.'
        }
        if ($replace) {
            if ([IO.File]::GetAttributes($target) -band [IO.FileAttributes]::ReparsePoint) {
                throw 'Install target changed to a link.'
            }
            # PowerShell coerces $null to an empty backup path for this overload.
            [IO.File]::Replace($stage, $target, [System.Management.Automation.Language.NullString]::Value)
        } else {
            [IO.File]::Move($stage, $target)
        }
    }
} catch {
    # A cleanup error must not hide the original install failure.
    if ([IO.File]::Exists($stage)) {
        try { Invoke-StageOperation { [IO.File]::Delete($stage) } }
        catch { Write-Warning "Could not remove staging file: $stage" }
    }
    throw
}

# Never persist the combined machine and process PATH as the user's PATH.
try {
    $userPath = [Environment]::GetEnvironmentVariable('Path', 'User')
    $updated = Add-PathEntry $userPath $dir
    if ($updated -cne $userPath) {
        [Environment]::SetEnvironmentVariable('Path', $updated, 'User')
    }
    $env:Path = Add-PathEntry $env:Path $dir
} catch {
    throw "Binary saved at $target but PATH setup failed. Add $dir to your user PATH. $($_.Exception.Message)"
}
Write-Output "Installed $result at $target"
Write-Output 'Next: onetool login'
} @args
