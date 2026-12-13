[CmdletBinding(DefaultParameterSetName='Preview')]
param(
  [Parameter(ParameterSetName='Preview')][switch]$DryRun,
  [Parameter(ParameterSetName='Apply',Mandatory)][switch]$Apply,
  [switch]$ProtectMain
)
$ErrorActionPreference = 'Stop'
$arguments = @((Join-Path $PSScriptRoot 'setup.py'))
if ($Apply) { $arguments += '--apply' } else { $arguments += '--dry-run' }
if ($ProtectMain) { $arguments += '--protect-main' }
if (Get-Command py -ErrorAction SilentlyContinue) { & py -3 @arguments }
else { & python @arguments }
if ($LASTEXITCODE -ne 0) { throw "OneTool setup failed ($LASTEXITCODE)" }
