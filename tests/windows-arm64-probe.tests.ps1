#requires -Version 7.3
# Offline: all machine observations are synthetic. No WSL, Docker or CIM calls.
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$probe = Join-Path $PSScriptRoot 'windows-arm64-probe.ps1'
. $probe

$context = @{
    GITHUB_EVENT_NAME = 'workflow_dispatch'; GITHUB_REPOSITORY = 'ersinkoc/OneTool'
    GITHUB_REF = 'refs/heads/main'; GITHUB_SHA = 'b' * 40
    RUNNER_ENVIRONMENT = 'github-hosted'; RUNNER_OS = 'Windows'; RUNNER_ARCH = 'ARM64'
}
$os = @{ ProductType = 1; BuildNumber = '26200'; TotalVisibleMemorySize = 16MB; FreePhysicalMemory = 6MB }
$cpu = @{ VirtualizationFirmwareEnabled = $false; VMMonitorModeExtensions = $true; SecondLevelAddressTranslationExtensions = $true }
$features = @(
    @{ Name = 'VirtualMachinePlatform'; InstallState = 1 }
    @{ Name = 'Microsoft-Windows-Subsystem-Linux'; InstallState = 2 }
)
function Get-ProbeSystem { $os }
function Get-ProbeFeatures { $features }
function Get-ProbeCpu { $cpu }
function Get-ProbeHypervisor { $true }
function Get-ProbeWslVersions { 1; 2 }
function Test-ProbeApplication($Name) { $Name -eq 'wsl.exe' }
function Test-ProbePipe($Name) { $Name -eq 'docker_engine' }
function Get-ProbeFreeBytes { 9GB + 1023 }
function Invoke-Fixture { Get-ArmReport $context 'Arm64' 4 }
function Require($Condition, $Message) { if (!$Condition) { throw $Message } }
function Reject([scriptblock]$Action) {
    try { $null = & $Action } catch {
        if ($_.Exception.Message -cne 'Unexpected dispatch or Windows ARM64 host.') { throw }
        return
    }
    throw 'An invalid job produced a capability report'
}

foreach ($key in $context.Keys) {
    $bad = $context.Clone()
    $bad[$key] = 'invalid'
    Reject { Get-ArmReport $bad 'Arm64' 4 }
}
Reject { Get-ArmReport $context 'X64' 4 }
& { $os = $os.Clone(); $os.BuildNumber = '21999'; Reject { Invoke-Fixture } }
& { $os = $os.Clone(); $os.ProductType = 3; Reject { Invoke-Fixture } }

$line = Invoke-Fixture
Require ($line -is [string] -and $line.Length -lt 2048 -and $line -notmatch '[\r\n]') 'Expected bounded single-line JSON'
$row = $line | ConvertFrom-Json -AsHashtable
Require ($row.fixture -ceq 'windows-arm64-probe/v1' -and $row.revision -ceq $context.GITHUB_SHA -and
    $row.build -eq 26200 -and $row.acceptance -ceq 'not_run') 'Missing diagnostic identity'
Require ($row.wsl.launcher -and $row.wsl.registered_v2 -and $row.wsl.virtual_machine_platform -and
    $row.wsl.optional_feature -eq $false) 'WSL registration and optional features are independent'
Require ($row.virtualization.hypervisor_present -and !$row.virtualization.firmware_enabled -and
    $row.virtualization.vm_monitor -and $row.virtualization.slat) 'Hypervisor must not imply exposed virtualization'
Require ($row.docker.cli -eq $false -and $row.docker.engine_pipe -and !$row.docker.desktop_linux_pipe) 'Pipe must not imply CLI'
Require ($row.capacity.cpu_count -eq 4 -and $row.capacity.total_memory_mib -eq 16384 -and
    $row.capacity.free_memory_mib -eq 6144 -and $row.capacity.free_disk_mib -eq 9216) 'Incorrect capacity or unit conversion'
& {
    function Get-ProbeWslVersions { 1 }
    function Test-ProbeApplication { $true }
    function Test-ProbePipe { $false }
    function Get-ProbeFreeBytes { 0 }
    $r = Invoke-Fixture | ConvertFrom-Json
    Require ($r.wsl.registered_v2 -eq $false -and $r.docker.cli -and !$r.docker.engine_pipe -and
        $r.capacity.free_disk_mib -eq 0) 'Launcher/CLI alone is not enough; zero free space is valid'
}
& {
    function Get-ProbeFeatures { @{ Name = 'VirtualMachinePlatform'; InstallState = 4 } }
    function Get-ProbeWslVersions { throw 'PRIVATE distribution name' }
    function Get-ProbeHypervisor { throw 'PRIVATE system info' }
    function Get-ProbeCpu { @{ VMMonitorModeExtensions = 'PRIVATE' } }
    function Get-ProbeFreeBytes { throw 'PRIVATE drive' }
    function Test-ProbePipe { throw 'PRIVATE pipe' }
    $wire = Invoke-Fixture
    Require ($wire -notmatch 'PRIVATE|native/v1|native_exit|::') 'Raw data reached the public report'
    $r = $wire | ConvertFrom-Json
    foreach ($value in @($r.wsl.registered_v2, $r.wsl.optional_feature, $r.wsl.virtual_machine_platform,
        $r.docker.engine_pipe, $r.docker.desktop_linux_pipe, $r.virtualization.hypervisor_present,
        $r.virtualization.vm_monitor, $r.capacity.free_disk_mib)) {
        Require ($null -eq $value) 'Missing or ambiguous data must be null'
    }
    Require ($r.capacity.cpu_count -eq 4) 'An optional query failure lost unrelated observations'
}

& {
    $features = @($features[0], $features[0])
    function Get-ProbeWslVersions { 2; throw 'Partial query' }
    function Get-ProbeCpu { $cpu; $cpu }
    $r = Invoke-Fixture | ConvertFrom-Json
    Require ($null -eq $r.wsl.virtual_machine_platform -and $null -eq $r.wsl.registered_v2 -and
        $null -eq $r.virtualization.slat) 'Ambiguous or partial observations must be unknown'
}
function Reject-Capacity([scriptblock]$Action) {
    try { $null = & $Action; throw 'Invalid capacity accepted' }
    catch { if ($_.Exception.Message -cne 'Invalid system capacity.') { throw } }
}
& {
    $os = $os.Clone()
    $os.FreePhysicalMemory = $os.TotalVisibleMemorySize + 1
    Reject-Capacity { Invoke-Fixture }
    # Comparing these as strings would put free memory below the total.
    $os.TotalVisibleMemorySize = '9000000'
    $os.FreePhysicalMemory = '10000000'
    Reject-Capacity { Invoke-Fixture }
}
Reject-Capacity { Get-ArmReport $context 'Arm64' 1.5 }
& {
    $os = $os.Clone()
    $os.TotalVisibleMemorySize = [uint64]16MB
    $os.FreePhysicalMemory = [uint64]0
    $features = @(@{ Name = 'VirtualMachinePlatform' }, $features[1])
    function Get-ProbeFreeBytes { 'unknown' }
    $r = Invoke-Fixture | ConvertFrom-Json
    Require ($null -eq $r.wsl.virtual_machine_platform -and $r.wsl.optional_feature -eq $false) 'Missing state lost an independent feature'
    Require ($null -eq $r.capacity.free_disk_mib -and $r.capacity.free_memory_mib -eq 0 -and
        $r.capacity.total_memory_mib -eq 16384) 'Invalid disk data lost valid CIM memory readings'
}

# Review any new capability before adding it. In particular, even a status
# invocation of a launcher can initialize a service on a fresh runner.
$tokens = $errors = $null
$ast = [Management.Automation.Language.Parser]::ParseFile($probe, [ref]$tokens, [ref]$errors)
Require (!$errors) 'Invalid probe syntax'
$commands = 'Get-CimInstance','Get-Command','Where-Object','ConvertTo-Json','Set-StrictMode',
    'Get-ProbeSystem','Get-ProbeFeatures','Get-ProbeCpu','Get-ProbeHypervisor','Get-ProbeFreeBytes',
    'Get-ProbeWslVersions','Test-ProbePipe','Test-ProbeApplication','Read-Feature','Read-Flag','Test-CapacityValue','Get-ArmReport'
foreach ($call in $ast.FindAll({ param($n) $n -is [Management.Automation.Language.CommandAst] }, $true)) {
    Require ($call.GetCommandName() -in $commands -or $call.Extent.Text -ceq '& $Query') 'Unexpected probe command'
}
foreach ($call in $ast.FindAll({ param($n) $n -is [Management.Automation.Language.InvokeMemberExpressionAst] }, $true)) {
    Require ($call.Member.Value -in 'Dispose','Floor','GetFiles','GetPathRoot','GetSubKeyNames','GetValue','OpenSubKey','ToString' -or
        $call.Extent.Text.StartsWith('[IO.DriveInfo]::new(')) 'Unexpected probe method'
}

$workflow = Get-Content -Raw -LiteralPath (Join-Path $PSScriptRoot '../.github/workflows/windows-arm64-probe.yml')
Require ($workflow -cmatch '(?m)^on: workflow_dispatch\s*$' -and $workflow -cmatch 'runs-on: windows-11-arm\s' -and
    $workflow.Contains("github.repository == 'ersinkoc/OneTool'") -and $workflow.Contains("github.ref == 'refs/heads/main'") -and
    $workflow.Contains('!github.event.repository.fork') -and $workflow.Contains('contents: read') -and
    $workflow.Contains('persist-credentials: false') -and $workflow.Contains('ref: ${{ github.sha }}') -and
    $workflow.Contains('tests/windows-arm64-probe.tests.ps1') -and $workflow.Contains('tests/windows-arm64-probe.ps1')) 'Unsafe workflow routing'
Require ($workflow -notmatch '(?i)pull_request|\bpush\b|schedule:|self-hosted|secrets\.|: write|continue-on-error|native-hosted' -and
    [regex]::Matches($workflow, 'uses:').Count -eq 1 -and $workflow -cmatch 'uses: actions/checkout@[a-f0-9]{40}\s') 'Unexpected workflow privileges or actions'
'Windows ARM64 capability contract passed.'
