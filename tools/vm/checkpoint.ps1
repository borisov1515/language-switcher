# Снимок и восстановление ВМ.  .\checkpoint.ps1 -Save clean   |   .\checkpoint.ps1 -Restore clean
param([string]$Save, [string]$Restore)
. "$PSScriptRoot\common.ps1"
if ($Save)    { Checkpoint-VM -Name $VmName -SnapshotName $Save; "Снимок '$Save' сохранён" }
if ($Restore) { Restore-VMCheckpoint -VMName $VmName -Name $Restore -Confirm:$false
                if ((Get-VM $VmName).State -ne 'Running') { Start-VM $VmName }
                "Восстановлено '$Restore'" }
