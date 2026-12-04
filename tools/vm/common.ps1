# Общие настройки и функции тестовой ВМ. Подключается из остальных скриптов: . "$PSScriptRoot\common.ps1"
$ErrorActionPreference = 'Stop'
$VmName    = 'LS-Test'
# Только латиница (урок прошлой попытки). LS_VM_ROOT переопределяет папку: процессы MSIX-приложений
# (например, Claude Desktop) пишут в %LOCALAPPDATA% через перенаправление в Packages\...\LocalCache,
# и служба Hyper-V таких файлов не видит.
$VmRoot    = if ($env:LS_VM_ROOT) { $env:LS_VM_ROOT } else { Join-Path $env:LOCALAPPDATA 'ls-vm' }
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
