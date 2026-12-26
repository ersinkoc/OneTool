# Run with the Windows release asset as the only argument. No network or account required.
param([Parameter(Mandatory)][string] $Binary)
$ErrorActionPreference = 'Stop'
# Windows PowerShell launched from pwsh may inherit incompatible module paths.
if ($PSVersionTable.PSVersion.Major -eq 5) {
    Import-Module "$PSHOME\Modules\Microsoft.PowerShell.Utility\Microsoft.PowerShell.Utility.psd1"
}
$installer = Join-Path $PSScriptRoot '..\install.ps1'
$root = Join-Path $PSScriptRoot ('..\.temp_files\install-' + [guid]::NewGuid().ToString('N'))
$dir = [IO.Path]::GetFullPath((Join-Path $root ('test path ' + [char]0x03a9)))
$exe = Join-Path $dir 'onetool.exe'
$check = @{ phase = 'setup' }
$beforePath = $env:Path
try {
    [void](New-Item -ItemType Directory -Path $root -Force)
    $asset = Split-Path -Leaf $Binary
    Copy-Item -LiteralPath $Binary -Destination $root
    $hash = (Get-FileHash -LiteralPath $Binary).Hash.ToLowerInvariant()
    Set-Content -LiteralPath (Join-Path $root 'SHA256SUMS') -Value "$hash  $asset" -Encoding ASCII

    # Redirect only the persistent PATH boundary. Never touch the runner's user PATH.
    $source = [IO.File]::ReadAllText($installer)
    $source = $source.Replace("[Environment]::GetEnvironmentVariable('Path', 'User')", '$store.Path')
    $source = $source.Replace("[Environment]::SetEnvironmentVariable('Path', `$updated, 'User')", '$store.Path = $updated')
    if ($source -match 'SetEnvironmentVariable\(') { throw 'Unmocked persistent PATH write' }
    $install = [scriptblock]::Create($source)
    $store = @{ Path = 'C:\Existing' }

    $check.phase = 'quick-start'
    # Exercise the documented pipeline with a temporary home and local downloads.
    & {
        $url = 'https://github.com/ersinkoc/OneTool/releases/latest/download/install.ps1'
        $line = "irm $url | iex"
        if ((Get-Content (Join-Path $PSScriptRoot '..\README.md')) -cnotcontains $line) {
            throw 'Windows quick start no longer matches the tested pipeline'
        }
        $payload = $source.Replace('Join-Path $HOME', 'Join-Path $root')
        if ($payload -ceq $source) { throw 'Test home not redirected' }
        # Simulate the OS label on Windows on Arm. The real x64 release must still run.
        $payload = $payload.Replace('[Runtime.InteropServices.RuntimeInformation]::OSArchitecture', "'Arm64'")
        function Invoke-RestMethod($Uri) {
            if ($Uri -cne $url) { throw 'Unexpected installer URL' }
            $payload
        }
        function Invoke-WebRequest([switch]$UseBasicParsing, $Uri, $OutFile, $TimeoutSec) {
            $base = 'https://github.com/ersinkoc/OneTool/releases/download/v0.7.6'
            if ($Uri -ceq "$base/SHA256SUMS") {
                $bytes = [IO.File]::ReadAllBytes((Join-Path $root 'SHA256SUMS'))
                return @{ RawContentStream = [IO.MemoryStream]::new($bytes) }
            }
            if ($Uri -cne "$base/$asset") { throw 'Unexpected release URL' }
            Copy-Item -LiteralPath $Binary -Destination $OutFile
        }
        function gh {
            if ($args[0..1] -join ' ' -cne 'attestation verify' -or
                (Get-FileHash -LiteralPath $args[2]).Hash -ne $hash -or
                $args[3..9] -join ' ' -cne '--repo ersinkoc/OneTool --signer-workflow ersinkoc/OneTool/.github/workflows/release.yml --source-ref refs/tags/v0.7.6 --deny-self-hosted-runners') {
                throw 'Unexpected attestation parameters'
            }
            Set-Variable LASTEXITCODE $verifyStatus -Scope 1
        }
        $verifyStatus = 1
        try {
            & ([scriptblock]::Create($payload))
            throw 'Unsigned release accepted'
        } catch {
            if ($_.Exception.Message -notlike '*attestation verification failed*') { throw }
        }
        if (Test-Path (Join-Path $root '.onetool\bin\onetool.exe')) { throw 'Unsigned installation published' }
        $verifyStatus = 0
        $ProgressPreference = 'Continue'
        irm https://github.com/ersinkoc/OneTool/releases/latest/download/install.ps1 | iex
        $bin = [IO.Path]::GetFullPath((Join-Path $root '.onetool\bin'))
        if ((Get-Command onetool).Source -ne "$bin\onetool.exe" -or $store.Path -cne "$bin;C:\Existing") {
            throw 'Quick start did not install on PATH'
        }
        if ($ProgressPreference -ne 'Continue' -or (Test-Path function:Add-PathEntry)) {
            throw 'Installer leaked into the caller scope'
        }
    }
    $env:Path = $beforePath
    $store.Path = 'C:\Existing'
    $check.phase = 'preflight'
    $help = & $install -Help | Out-String
    if ($help -notmatch 'PATH' -or $help -notmatch 'ReleaseDir') { throw 'Incomplete help' }
    if ($store.Path -cne 'C:\Existing' -or $env:Path -cne $beforePath) { throw 'Help changed PATH' }
    # An unsupported OS must fail before creating the destination or touching PATH.
    $win32 = [scriptblock]::Create($source.Replace('[Environment]::Is64BitOperatingSystem', '$false'))
    try {
        & $win32 -InstallDir $dir -ReleaseDir $root
        throw '32-bit Windows accepted'
    } catch {
        if ($_.Exception.Message -notlike '*requires 64-bit Windows*') { throw }
    }
    if ((Test-Path -LiteralPath $dir) -or $store.Path -cne 'C:\Existing' -or $env:Path -cne $beforePath) {
        throw 'Unsupported OS changed installation state'
    }

    function Assert-ChangedDirectory([string]$Directory, [hashtable]$State, [scriptblock]$Wait,
                                     [hashtable]$Identity) {
        # NTFS may list a delete-pending image until the last external reader
        # closes. An open error is NOT proof of deletion. Only a fresh, complete
        # listing can pass. Never delete, rename or filter out extra entries.
        $pending = $null
        $share = [IO.FileShare]::ReadWrite -bor [IO.FileShare]::Delete
        $invalid = [IO.FileAttributes]::Directory -bor [IO.FileAttributes]::ReparsePoint
        for ($attempt = 0; ; $attempt++) {
            $State.phase = 'lock-changed-enumeration'
            $entries = [IO.DirectoryInfo]::new($Directory).GetFileSystemInfos()
            $original = @($entries | Where-Object Name -CEQ 'onetool.exe')
            $State.phase = 'lock-changed-destination'
            if ($original.Count -ne 1 -or ($original[0].Attributes -band $invalid) -or
                $original[0].Length -ne 8 -or [IO.File]::ReadAllText($original[0].FullName) -cne 'previous') {
                throw 'Expected the unchanged original executable'
            }
            if ($entries.Length -eq 1) { return }

            $State.phase = 'lock-changed-unexpected-entry'
            $extra = @($entries | Where-Object Name -CNE 'onetool.exe')
            if ($extra.Count -ne 1 -or ($extra[0].Attributes -band $invalid) -or
                ($pending -and $pending -cne $extra[0].Name)) { throw 'Unexpected staging entries' }
            $pending = $extra[0].Name
            try {
                $stream = [IO.File]::Open($extra[0].FullName, 'Open', 'Read', $share)
            } catch {
                # Disappeared between listing and open, access denied, sharing
                # violation, lock violation, or ERROR_DELETE_PENDING.
                $cause = $_.Exception.GetBaseException()
                if (($cause -isnot [IO.IOException] -and $cause -isnot [UnauthorizedAccessException]) -or
                    ($cause.HResult -band 0xffff) -notin 2, 5, 32, 33, 303) { throw }
                if ($attempt -ge 20) {
                    $State.phase = 'lock-changed-pending-timeout'
                    throw 'Inaccessible staging entry did not disappear'
                }
                & $Wait
                continue
            }
            # Classify only the already opened file. No filename or digest leaves
            # the fixture, and a matching image is still a failure.
            $State.phase = 'lock-changed-leftover'
            try {
                if ($Identity) {
                    $origin = 'other'
                    if ($pending -ceq $Identity.stage) { $origin = 'stage' }
                    elseif ($pending -ceq $Identity.swap) { $origin = 'swap' }
                    elseif ($stream.Length -eq $Identity.size -and
                            (Get-FileHash -InputStream $stream -Algorithm SHA256).Hash -eq $Identity.digest) {
                        $origin = 'image'
                    }
                    $State.phase = "lock-changed-leftover-$origin"
                }
            } finally { $stream.Dispose() }
            throw 'Readable staging residue'
        }
    }

    # Exercise the observer separately: never remove anything from the actual
    # installer directory to make an assertion pass. Release on observation,
    # not after a timer that could race the first directory scan.
    $check.phase = 'residue-control'
    & {
        $probe = Join-Path $root 'residue control'
        [void][IO.Directory]::CreateDirectory($probe)
        $target = Join-Path $probe 'onetool.exe'
        [IO.File]::WriteAllText($target, 'previous')
        $extra = Join-Path $probe 'pending.tmp'
        $state = @{}
        $held = [IO.FileStream]::new($extra, [IO.FileMode]::CreateNew, [IO.FileAccess]::ReadWrite,
            [IO.FileShare]::None, 4096, [IO.FileOptions]::DeleteOnClose)
        try {
            try {
                Assert-ChangedDirectory $probe $state {}
                throw 'Accepted an entry that remained locked'
            } catch {
                if ($state.phase -ne 'lock-changed-pending-timeout') { throw }
            }
            Assert-ChangedDirectory $probe $state { $held.Dispose() }
            if ($held.CanRead) { throw 'Passed without observing pending deletion' }
        } finally { $held.Dispose() }

        [IO.File]::WriteAllText($extra, 'leftover')
        [IO.File]::SetAttributes($extra, [IO.FileAttributes]::Hidden)
        try {
            Assert-ChangedDirectory $probe $state { throw 'Waited for a readable leftover' }
            throw 'Accepted a hidden leftover'
        } catch {
            if ($state.phase -ne 'lock-changed-leftover' -or $_.Exception.Message -cne 'Readable staging residue') { throw }
        }
        if ([IO.File]::ReadAllText($extra) -cne 'leftover') { throw 'Observer modified residue' }

        # All origins must fail, even an exact copy of the verified executable.
        $identity = @{ stage = 'stage.exe'; swap = 'different.tmp'; digest = $hash; size = (Get-Item -LiteralPath $Binary).Length }
        foreach ($origin in 'stage', 'swap', 'other', 'image') {
            $name = if ($origin -in 'stage', 'swap') { $identity[$origin] } else { "$origin.tmp" }
            $next = Join-Path $probe $name
            [IO.File]::Move($extra, $next)
            $extra = $next
            if ($origin -eq 'image') {
                [IO.File]::SetAttributes($extra, [IO.FileAttributes]::Normal)
                [IO.File]::Copy((Join-Path $root $asset), $extra, $true)
            }
            try {
                Assert-ChangedDirectory $probe $state { throw 'Unexpected wait' } $identity
                throw 'Accepted readable staging residue'
            } catch {
                if ($state.phase -cne "lock-changed-leftover-$origin" -or
                    $_.Exception.Message -cne 'Readable staging residue') { throw }
            }
        }
    }

    # Hold a real read handle until the first failed rename. Coordinate the
    # release through the backoff point, not through a racing timer.
    & {
        $probe = '$result = & $stage --version'
        $locked = [scriptblock]::Create($source.Replace($probe, @'
$result = & $stage --version
$fixture.launches++
$fixture.handle = [IO.File]::OpenRead($stage)
if ($case -eq 'changed') {
    # This additional reader permits rename/delete but not in-place writes.
    $fixture.reader = [IO.File]::Open($stage, 'Open', 'Read', ([IO.FileShare]::Read -bor [IO.FileShare]::Delete))
}
'@))
        function Start-Sleep([int]$Milliseconds) {
            $fixture.pauses++
            if ($case -eq 'permanent') { return }
            if ($fixture.handle) {
                $fixture.handle.Dispose()
                $fixture.handle = $null
                if ($case -eq 'changed') {
                    # Swap a sibling into the verified path. Never truncate the
                    # executable that Windows may still have mapped after launch.
                    $check.phase = 'lock-swap'
                    $swap = Join-Path $dest 'different.tmp'
                    [IO.File]::WriteAllText($swap, 'changed')
                    # A null backup can leave a renamed image beside the stage
                    # while the executable is mapped. Give the fixture its own
                    # backup in the private test root, removed by teardown.
                    $displaced = Join-Path $root 'displaced.tmp'
                    $fixture.identity = @{
                        stage = [IO.Path]::GetFileName($stage)
                        swap = [IO.Path]::GetFileName($swap)
                        digest = $hash
                        size = $fixture.reader.Length
                    }
                    [IO.File]::Replace($swap, $stage, $displaced)
                    if ([IO.File]::ReadAllText($stage) -cne 'changed') { throw 'Fixture swap failed' }
                    $check.phase = 'lock-displaced'
                    if (([IO.File]::GetAttributes($displaced) -band [IO.FileAttributes]::ReparsePoint) -or
                        (Get-FileHash -LiteralPath $displaced -Algorithm SHA256).Hash -ne $hash) {
                        throw 'Expected the original verified image in fixture storage'
                    }
                    $fixture.swapped = $true
                    $check.phase = 'lock-changed-reader'
                    $fixture.reader.Dispose()
                    $check.phase = 'lock-changed'
                }
                if ($case -eq 'appeared') { [IO.File]::WriteAllText($file, 'other') }
            } else {
                # Allow genuine OS contention after the test lock is gone.
                Microsoft.PowerShell.Utility\Start-Sleep -Milliseconds $Milliseconds
            }
        }
        function Fail-LockCheck([string]$Reason, $FailureDetail) {
            if ($case -eq 'changed') { $check.phase = "lock-changed-$Reason" }
            throw $FailureDetail
        }
        foreach ($case in 'first', 'replace', 'changed', 'appeared', 'permanent') {
            $check.phase = "lock-$case"
            $fixture = @{ handle = $null; pauses = 0; launches = 0 }
            $dest = Join-Path $root "lock $case"
            $file = Join-Path $dest 'onetool.exe'
            [void][IO.Directory]::CreateDirectory($dest)
            if ($case -in 'replace', 'changed', 'permanent') { [IO.File]::WriteAllText($file, 'previous') }
            $failure = $null
            $messages = @()
            try {
                try {
                    & $locked -InstallDir $dest -ReleaseDir $root 3>&1 | ForEach-Object { $messages += $_ }
                } catch { $failure = $_ }
                if ($failure -and $check.phase -in 'lock-swap', 'lock-displaced', 'lock-changed-reader') { throw $failure }
                if ($fixture.launches -ne 1) { Fail-LockCheck 'launch' "Expected one launch: $case" }
                if ($fixture.pauses -lt 1) { Fail-LockCheck 'retry' "Lock not exercised: $case" }
                if ($case -in 'first', 'replace') {
                    if ($failure) { throw $failure }
                    if ((Get-FileHash -LiteralPath $file).Hash -ne $hash) { throw "Wrong binary: $case" }
                } else {
                    if ($case -eq 'changed' -and !$fixture.swapped) { Fail-LockCheck 'swap' 'Missing fixture swap' }
                    if (!$failure) { Fail-LockCheck 'accepted' "Unexpected install success: $case" }
                    if ($messages -match 'Installed|Next:') { Fail-LockCheck 'output' "False success message: $case" }
                    if ($store.Path -cne 'C:\Existing') { Fail-LockCheck 'user-path' "User PATH changed: $case" }
                    if ($env:Path -cne $beforePath) { Fail-LockCheck 'process-path' "Process PATH changed: $case" }
                    $expected = if ($case -eq 'appeared') { 'other' } else { 'previous' }
                    if ($case -eq 'changed') { $check.phase = 'lock-changed-destination' }
                    if ([IO.File]::ReadAllText($file) -cne $expected) { throw "Overwrote destination: $case" }
                    if ($case -eq 'changed' -and $failure.Exception.Message -cne 'Staged binary changed after verification.') {
                        Fail-LockCheck 'rejection' $failure
                    }
                    if ($case -eq 'permanent' -and ($failure.Exception.Message -notlike '*Replace*' -or
                        !($messages -match 'Could not remove staging file') -or $fixture.pauses -gt 20)) {
                        throw "Cleanup obscured the original error: $failure"
                    }
                }
                if ($case -eq 'changed') {
                    if (!$fixture.reader -or $fixture.reader.CanRead) {
                        Fail-LockCheck 'reader' 'Expected a closed fixture reader at residue check'
                    }
                    $check.phase = 'lock-changed-residue'
                    if ($messages -match 'Could not remove staging file') { throw 'Installer cleanup failed' }
                    Assert-ChangedDirectory $dest $check {
                        Microsoft.PowerShell.Utility\Start-Sleep -Milliseconds 100
                    } $fixture.identity
                } elseif ($case -ne 'permanent' -and @(Get-ChildItem -LiteralPath $dest -Force).Count -ne 1) {
                    throw "Unexpected staging residue: $case"
                }
            } finally {
                if ($fixture.handle) { $fixture.handle.Dispose() }
                if ($fixture.reader -and $fixture.reader.CanRead) { $fixture.reader.Dispose() }
                $env:Path = $beforePath
                $store.Path = 'C:\Existing'
            }
        }
    }
    $check.phase = 'install'
    $message = & $install -InstallDir $dir -ReleaseDir $root | Out-String
    if (!$message.Contains($exe) -or $message -notmatch 'onetool login') { throw 'Missing next command' }
    if ($store.Path -cne "$dir;C:\Existing" -or $env:Path -cne "$dir;$beforePath") { throw 'Incorrect PATH' }
    if ((Get-Command onetool.exe).Source -ne $exe) { throw 'Not discoverable' }
    $version = & onetool.exe --version
    if ($LASTEXITCODE -ne 0 -or $version -ne 'onetool 0.7.6') { throw 'Incorrect release version' }
    $check.phase = 'reinstall'
    # A previous installation wins unless we move (not just find) the new entry.
    $old = Join-Path $root 'old'
    [void][IO.Directory]::CreateDirectory($old)
    Copy-Item -LiteralPath $exe -Destination $old
    $variant = $dir.ToUpperInvariant() + '\'
    $relative = '.\' + (Split-Path -Leaf $dir)
    $store.Path = "$old;$variant;C:\Existing;$dir;$relative"
    $previousDir = [Environment]::CurrentDirectory
    try {
        [Environment]::CurrentDirectory = [IO.Path]::GetDirectoryName($dir)
        $env:Path = "$old;$variant;$beforePath"
        & $install -InstallDir $dir -ReleaseDir $root
        & $install -InstallDir $dir -ReleaseDir $root
    } finally {
        [Environment]::CurrentDirectory = $previousDir
    }
    if ($store.Path -cne "$dir;$old;C:\Existing;$relative" -or $env:Path -cne "$dir;$old;$beforePath") {
        throw 'New installation must be first and unique on both PATHs'
    }
    if ((Get-Command onetool.exe).Source -ne $exe) { throw 'Old copy wins' }

    $store.Path = ''
    $env:Path = $beforePath
    $check.phase = 'path-denied'
    $blocked = [scriptblock]::Create($source.Replace('$store.Path = $updated', "throw 'PATH write denied'"))
    $messages = @()
    try {
        & $blocked -InstallDir $dir -ReleaseDir $root | ForEach-Object { $messages += $_ }
        throw 'Missing PATH failure'
    } catch {
        if ($_.Exception.Message -notlike '*PATH write denied*') { throw }
    }
    if ($messages -match 'Installed|Next:' -or $env:Path -cne $beforePath) { throw 'False success on PATH failure' }
    $check.phase = 'checksum'
    $before = (Get-FileHash -LiteralPath $exe).Hash
    $env:Path = $beforePath
    $store.Path = ''
    try {
        Set-Content -LiteralPath (Join-Path $root $asset) -Value 'damaged'
        & $install -InstallDir $dir -ReleaseDir $root
        throw 'Corrupt asset accepted'
    } catch {
        if ($_.Exception.Message -notlike '*SHA-256 mismatch*') { throw }
    }
    if ($store.Path -or $env:Path -cne $beforePath) { throw 'Failed installation changed PATH' }
    if ((Get-FileHash -LiteralPath $exe).Hash -ne $before) { throw 'Original file changed' }
    if (@(Get-ChildItem -LiteralPath $dir -Force).Count -ne 1) { throw 'Staging file left behind' }
} catch {
    $check.failure = $_
} finally {
    $env:Path = $beforePath
    try {
        if (Test-Path -LiteralPath $root) { Remove-Item -LiteralPath $root -Recurse -Force }
    } catch {
        if (!$check.failure) {
            $check.phase = 'cleanup'
            $check.failure = $_
        } else {
            Write-Warning 'Installer fixture cleanup also failed.'
        }
    }
}
if ($check.failure) {
    # The hosted driver only forwards known phases, never paths or raw errors.
    [Console]::Error.WriteLine("ONETOOL_INSTALL_PHASE=$($check.phase)")
    throw $check.failure
}
Write-Output 'Windows installer checks passed.'
