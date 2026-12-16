#requires -Version 7.3
# Passive metadata only. Never invoke a launcher, open a Docker pipe or infer readiness.
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

function Get-ProbeSystem {
    Get-CimInstance Win32_OperatingSystem -OperationTimeoutSec 5 -Property BuildNumber,ProductType,TotalVisibleMemorySize,FreePhysicalMemory
}

function Get-ProbeFeatures {
    Get-CimInstance Win32_OptionalFeature -OperationTimeoutSec 5 -Property Name,InstallState `
        -Filter "Name='Microsoft-Windows-Subsystem-Linux' OR Name='VirtualMachinePlatform'"
}

function Get-ProbeCpu {
    Get-CimInstance Win32_Processor -OperationTimeoutSec 5 `
        -Property VirtualizationFirmwareEnabled,VMMonitorModeExtensions,SecondLevelAddressTranslationExtensions
}

function Get-ProbeHypervisor {
    (Get-CimInstance Win32_ComputerSystem -OperationTimeoutSec 5 -Property HypervisorPresent).HypervisorPresent
}

function Get-ProbeFreeBytes {
    [IO.DriveInfo]::new([IO.Path]::GetPathRoot($PSScriptRoot)).AvailableFreeSpace
}

function Test-ProbeApplication($Name) {
    $null -ne (Get-Command -Name $Name -CommandType Application -ErrorAction Ignore)
}

function Test-ProbePipe($Name) {
    # Directory metadata only, independent of Docker contexts and DOCKER_HOST.
    [IO.Directory]::GetFiles('\\.\pipe\', $Name).Length -gt 0
}

function Get-ProbeWslVersions {
    # Read only per-user distribution version numbers, not names or locations.
    $key = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Software\Microsoft\Windows\CurrentVersion\Lxss')
    if (!$key) { return }
    try {
        foreach ($id in $key.GetSubKeyNames()) {
            if ($id -notmatch '^\{[a-f0-9-]{36}\}$') { continue }
            $registration = $key.OpenSubKey($id)
            try {
                $version = $registration.GetValue('Version')
                if ($version -isnot [int] -or $version -notin 1,2) { throw 'Unknown WSL registration' }
                $version
            } finally { if ($registration) { $registration.Dispose() } }
        }
    } finally { $key.Dispose() }
}

# Unknown data must not become false, nor can exception messages reach the log.
function Read-Flag([scriptblock]$Query) {
    try {
        $value = & $Query
        if ($value -is [bool]) { return $value }
    } catch { return $null }
}

function Read-Feature($Features, $Name) {
    Read-Flag {
        $matchesForName = @($Features | Where-Object Name -CEQ $Name)
        if ($matchesForName.Count -ne 1) { return $null }
        $state = $matchesForName[0].InstallState
        if ($state -is [int] -or $state -is [uint32]) {
            if ($state -in 1,2,3) { return $state -eq 1 }
        }
    }
}

function Test-CapacityValue($Value) {
    return ($Value -is [int] -or $Value -is [long] -or $Value -is [uint64]) -and $Value -ge 0
}

function Get-ArmReport($Context, $Architecture, $CpuCount) {
    if ($Context.GITHUB_EVENT_NAME -cne 'workflow_dispatch' -or $Context.GITHUB_REPOSITORY -cne 'ersinkoc/OneTool' -or
        $Context.GITHUB_REF -cne 'refs/heads/main' -or $Context.GITHUB_SHA -cnotmatch '\A[0-9a-f]{40}\z' -or
        $Context.RUNNER_ENVIRONMENT -cne 'github-hosted' -or $Context.RUNNER_OS -cne 'Windows' -or
        $Context.RUNNER_ARCH -cne 'ARM64' -or $Architecture -cne 'Arm64') {
        throw 'Unexpected dispatch or Windows ARM64 host.'
    }
    $system = Get-ProbeSystem
    if ($system.ProductType -ne 1 -or $system.BuildNumber -notmatch '\A[0-9]{5,6}\z' -or [int]$system.BuildNumber -lt 22000) {
        throw 'Unexpected dispatch or Windows ARM64 host.'
    }
    $total = $system.TotalVisibleMemorySize
    $free = $system.FreePhysicalMemory
    # Validate the numeric types before PowerShell can compare strings or round a count.
    if ($CpuCount -isnot [int] -or $CpuCount -lt 1 -or
        !(Test-CapacityValue $total) -or !(Test-CapacityValue $free) -or
        $total -eq 0 -or $free -gt $total) {
        throw 'Invalid system capacity.'
    }
    try { $optional = @(Get-ProbeFeatures) } catch { $optional = @() }
    try { $processor = Get-ProbeCpu } catch { $processor = $null }
    $disk = try { Get-ProbeFreeBytes } catch { $null }
    [ordered]@{
        fixture = 'windows-arm64-probe/v1'
        acceptance = 'not_run'
        revision = $Context.GITHUB_SHA
        host_arch = 'aarch64'
        build = [int]$system.BuildNumber
        wsl = @{
            launcher = Read-Flag { Test-ProbeApplication 'wsl.exe' }
            registered_v2 = Read-Flag { @(Get-ProbeWslVersions) -contains 2 }
            optional_feature = Read-Feature $optional 'Microsoft-Windows-Subsystem-Linux'
            virtual_machine_platform = Read-Feature $optional 'VirtualMachinePlatform'
        }
        virtualization = @{
            hypervisor_present = Read-Flag { Get-ProbeHypervisor }
            firmware_enabled = Read-Flag { $processor.VirtualizationFirmwareEnabled }
            vm_monitor = Read-Flag { $processor.VMMonitorModeExtensions }
            slat = Read-Flag { $processor.SecondLevelAddressTranslationExtensions }
        }
        docker = @{
            cli = Read-Flag { Test-ProbeApplication 'docker.exe' }
            engine_pipe = Read-Flag { Test-ProbePipe 'docker_engine' }
            desktop_linux_pipe = Read-Flag { Test-ProbePipe 'dockerDesktopLinuxEngine' }
        }
        capacity = @{
            cpu_count = [int]$CpuCount
            total_memory_mib = [math]::Floor($total / 1024)
            free_memory_mib = [math]::Floor($free / 1024)
            free_disk_mib = if (Test-CapacityValue $disk) { [math]::Floor($disk / 1MB) }
        }
    } | ConvertTo-Json -Compress -Depth 3
}

if ($MyInvocation.InvocationName -ne '.') {
    $dispatch = @{
        GITHUB_EVENT_NAME = $env:GITHUB_EVENT_NAME; GITHUB_REPOSITORY = $env:GITHUB_REPOSITORY
        GITHUB_REF = $env:GITHUB_REF; GITHUB_SHA = $env:GITHUB_SHA
        RUNNER_ENVIRONMENT = $env:RUNNER_ENVIRONMENT; RUNNER_OS = $env:RUNNER_OS; RUNNER_ARCH = $env:RUNNER_ARCH
    }
    try {
        if (!$IsWindows) { throw 'Wrong platform' }
        Get-ArmReport $dispatch ([Runtime.InteropServices.RuntimeInformation]::OSArchitecture.ToString()) ([Environment]::ProcessorCount)
    } catch {
        throw 'Windows ARM64 capability probe rejected this host or could not read required system data.'
    }
}
