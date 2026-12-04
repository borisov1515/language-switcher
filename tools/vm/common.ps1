# Общие настройки и функции тестовой ВМ. Подключается из остальных скриптов: . "$PSScriptRoot\common.ps1"
$ErrorActionPreference = 'Stop'
$VmName    = 'LS-Test'
$VmRoot    = Join-Path $env:LOCALAPPDATA 'ls-vm'          # только латиница (урок прошлой попытки)
$CredFile  = Join-Path $VmRoot 'guest-cred.xml'           # пароль гостя хранится локально, не в репозитории
$Ns        = 'root\virtualization\v2'
New-Item -ItemType Directory -Force -Path $VmRoot | Out-Null

function Get-GuestCredential {
    if (-not (Test-Path $CredFile)) { throw "Нет $CredFile. Сначала запустите new-vm.ps1." }
    Import-Clixml $CredFile
}

function Get-VmCim {
    $vm = Get-CimInstance -Namespace $Ns -ClassName Msvm_ComputerSystem -Filter "ElementName='$VmName'"
    if (-not $vm) { throw "ВМ $VmName не найдена" }
    $vm
}

function Get-VmKeyboard {
    $vm = Get-VmCim
    Get-CimAssociatedInstance -InputObject $vm -ResultClassName Msvm_Keyboard
}
