<#
.SYNOPSIS
  Запускает программу в интерактивной сессии пользователя ВМ (PowerShell Direct работает в сессии 0 и окон не видит).
  С -Wait ждёт завершения и возвращает вывод программы.
.EXAMPLE
  .\guest-ui.ps1 -Exe C:\ls\ls-spike.exe -Arguments 'fg' -Wait
  .\guest-ui.ps1 -Exe notepad.exe -Arguments 'C:\ls\a.txt'
#>
param([Parameter(Mandatory)][string]$Exe, [string]$Arguments = '', [switch]$Wait, [int]$TimeoutSec = 30)
. "$PSScriptRoot\common.ps1"
$cred = Get-GuestCredential
Invoke-Command -VMName $VmName -Credential $cred -ArgumentList $Exe, $Arguments, ([bool]$Wait), $TimeoutSec -ScriptBlock {
    param($Exe, $Arguments, $Wait, $TimeoutSec)
    $id  = [guid]::NewGuid().ToString('N').Substring(0, 8)
    $out = "C:\ls\out-$id.txt"
    New-Item -ItemType Directory -Force -Path C:\ls | Out-Null
    if ($Wait) { $act = New-ScheduledTaskAction -Execute 'conhost.exe' -Argument "--headless cmd.exe /c `"`"$Exe`" $Arguments > `"$out`" 2>&1`"" }
    else       { $act = New-ScheduledTaskAction -Execute 'conhost.exe' -Argument "--headless `"$Exe`" $Arguments" }  # без окна консоли: оно крало бы фокус
    $prin = New-ScheduledTaskPrincipal -UserId 'tester' -LogonType Interactive -RunLevel Limited
    Register-ScheduledTask -TaskName "ls-$id" -Action $act -Principal $prin -Force | Out-Null
    Start-ScheduledTask -TaskName "ls-$id"
    if ($Wait) {
        $t0 = Get-Date
        Start-Sleep -Milliseconds 300
        while ((Get-ScheduledTask -TaskName "ls-$id").State -eq 'Running' -and ((Get-Date) - $t0).TotalSeconds -lt $TimeoutSec) { Start-Sleep -Milliseconds 200 }
        if (Test-Path $out) { Get-Content $out -Raw -Encoding UTF8; Remove-Item $out -Force }
    }
    Unregister-ScheduledTask -TaskName "ls-$id" -Confirm:$false
}
