# Снимок экрана ВМ средствами Hyper-V (без агента в госте). Сохраняет PNG.
param([string]$Out = (Join-Path $env:LOCALAPPDATA "ls-vm\shot-$(Get-Date -Format yyyyMMdd-HHmmss).png"), [int]$Width = 1280, [int]$Height = 800)
. "$PSScriptRoot\common.ps1"
Add-Type -AssemblyName System.Drawing
$vm  = Get-VmCim
$svc = Get-CimInstance -Namespace $Ns -ClassName Msvm_VirtualSystemManagementService
$vssd = Get-CimAssociatedInstance -InputObject $vm -ResultClassName Msvm_VirtualSystemSettingData | Where-Object VirtualSystemType -eq 'Microsoft:Hyper-V:System:Realized'
$r = Invoke-CimMethod -InputObject $svc -MethodName GetVirtualSystemThumbnailImage -Arguments @{ TargetSystem = $vssd; WidthPixels = [uint16]$Width; HeightPixels = [uint16]$Height }
$bytes = $r.ImageData
$bmp = New-Object Drawing.Bitmap($Width, $Height, [Drawing.Imaging.PixelFormat]::Format16bppRgb565)
$rect = New-Object Drawing.Rectangle(0, 0, $Width, $Height)
$data = $bmp.LockBits($rect, [Drawing.Imaging.ImageLockMode]::WriteOnly, $bmp.PixelFormat)
[Runtime.InteropServices.Marshal]::Copy([byte[]]$bytes, 0, $data.Scan0, $bytes.Length)
$bmp.UnlockBits($data)
$bmp.Save($Out, [Drawing.Imaging.ImageFormat]::Png)
$Out
