<#
.SYNOPSIS
  Выполняет команду внутри ВМ через PowerShell Direct (без сети) или копирует файл в ВМ.
.EXAMPLE
  .\guest.ps1 -Command { Get-WinUserLanguageList }
  .\guest.ps1 -CopyFrom .\target\release\language-switcher.exe -CopyTo C:\ls\
#>
param([scriptblock]$Command, [string]$CopyFrom, [string]$CopyTo)
. "$PSScriptRoot\common.ps1"
$cred = Get-GuestCredential
if ($CopyFrom) {
    $s = New-PSSession -VMName $VmName -Credential $cred
    Invoke-Command -Session $s { param($d) New-Item -ItemType Directory -Force -Path $d | Out-Null } -ArgumentList $CopyTo
    Copy-Item -ToSession $s -Path $CopyFrom -Destination $CopyTo -Recurse -Force
    Remove-PSSession $s
}
if ($Command) { Invoke-Command -VMName $VmName -Credential $cred -ScriptBlock $Command }
