<#
.SYNOPSIS
  Создаёт тестовую ВМ LS-Test из ISO Windows 11 с автоматической установкой.
.PARAMETER IsoPath
  Путь к ISO Windows 11 Enterprise Evaluation.
.NOTES
  Нужно: Hyper-V включён, пользователь в группе «Администраторы Hyper-V».
  У ВМ нет сетевого адаптера: всё обслуживание идёт через PowerShell Direct.
#>
param(
    [Parameter(Mandatory)] [string] $IsoPath,
    # Обычный ISO с microsoft.com/software-download/windows11 (без активации, для тестов достаточно)
    # или Enterprise Evaluation. Имя редакции — как в install.wim (Get-WindowsImage).
    [string] $Edition = 'Windows 11 Pro',
    # Общедоступный ключ установки Microsoft для выбора редакции (не активирует систему).
    # Для Enterprise Evaluation передайте пустую строку.
    [string] $ProductKey = 'VK7JG-NPHTM-C97JM-9MPGT-3V66T',
    [int] $Cpu = 4,
    [long] $MemoryStartup = 6GB,
    [long] $DiskSize = 80GB
)
. "$PSScriptRoot\common.ps1"

if (Get-VM -Name $VmName -ErrorAction SilentlyContinue) { throw "ВМ $VmName уже существует. Удалите её: remove-vm.ps1" }

# Пароль гостя: случайный, хранится только локально (DPAPI текущего пользователя).
$plain = -join ((48..57)+(65..90)+(97..122) | Get-Random -Count 20 | ForEach-Object {[char]$_})
$cred  = New-Object pscredential('tester', (ConvertTo-SecureString $plain -AsPlainText -Force))
$cred | Export-Clixml $CredFile

# Файл ответов для автоматической установки.
$xml = Get-Content "$PSScriptRoot\autounattend.template.xml" -Raw -Encoding UTF8
$xml = $xml.Replace('__PASSWORD__', [Security.SecurityElement]::Escape($plain)).Replace('__EDITION__', $Edition)
if ($ProductKey) { $xml = $xml.Replace('__PRODUCTKEY__', $ProductKey) }
else { $xml = $xml -replace '<ProductKey>.*?</ProductKey>', '' }
$ansDir = Join-Path $VmRoot 'answer'
Remove-Item $ansDir -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Path $ansDir | Out-Null
Set-Content -Path (Join-Path $ansDir 'autounattend.xml') -Value $xml -Encoding UTF8
$ansIso = Join-Path $VmRoot 'answer.iso'
& "$PSScriptRoot\new-iso.ps1" -SourceDir $ansDir -IsoPath $ansIso

$vhd = Join-Path $VmRoot "$VmName.vhdx"
New-VM -Name $VmName -Generation 2 -MemoryStartupBytes $MemoryStartup -NewVHDPath $vhd -NewVHDSizeBytes $DiskSize -Path $VmRoot | Out-Null
Set-VM -Name $VmName -ProcessorCount $Cpu -DynamicMemory -MemoryMinimumBytes 2GB -MemoryMaximumBytes $MemoryStartup -AutomaticCheckpointsEnabled $false
Get-VMNetworkAdapter -VMName $VmName | Remove-VMNetworkAdapter
Set-VMKeyProtector -VMName $VmName -NewLocalKeyProtector
Enable-VMTPM -VMName $VmName
Enable-VMIntegrationService -VMName $VmName -Name 'Guest Service Interface'
Add-VMDvdDrive -VMName $VmName -Path $IsoPath
Add-VMDvdDrive -VMName $VmName -Path $ansIso
$dvd = (Get-VMDvdDrive -VMName $VmName)[0]
Set-VMFirmware -VMName $VmName -FirstBootDevice $dvd
Start-VM -Name $VmName
Write-Host "ВМ запущена, установка Windows идёт автоматически (20–40 минут). Затем: provision-vm.ps1"
Write-Host "Если установщик просит нажать клавишу для загрузки с DVD: send-keys.ps1 -Scancodes 0x39"
