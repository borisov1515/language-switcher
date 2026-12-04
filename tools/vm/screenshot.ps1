# Снимок экрана ВМ средствами Hyper-V (без агента в госте). Сохраняет PNG.
# Hyper-V отдаёт снимок не больше ~1,5 МБ: 1280x800 отклоняется (ReturnValue 32775), 1024x640 проходит.
param([string]$Out, [int]$Width = 1024, [int]$Height = 640)
. "$PSScriptRoot\common.ps1"
if (-not $Out) { $Out = Join-Path $VmRoot "shot-$(Get-Date -Format yyyyMMdd-HHmmss).png" }
Add-Type -AssemblyName System.Drawing
$vm  = Get-VmCim
$svc = Get-CimInstance -Namespace $Ns -ClassName Msvm_VirtualSystemManagementService
$vssd = Get-CimAssociatedInstance -InputObject $vm -ResultClassName Msvm_VirtualSystemSettingData | Where-Object VirtualSystemType -eq 'Microsoft:Hyper-V:System:Realized'
$r = Invoke-CimMethod -InputObject $svc -MethodName GetVirtualSystemThumbnailImage -Arguments @{ TargetSystem = $vssd; WidthPixels = [uint16]$Width; HeightPixels = [uint16]$Height }
$bytes = $r.ImageData
if ($r.ReturnValue -ne 0 -or -not $bytes) { throw "GetVirtualSystemThumbnailImage: ReturnValue=$($r.ReturnValue), нет данных (${Width}x${Height})" }
# В начале данных 4 байта длины (big-endian), за ними пиксели RGB565.
$px  = $Width * $Height * 2
$off = $bytes.Length - $px
if ($off -lt 0) { throw "Мало данных: $($bytes.Length) байт, нужно $px" }
$bmp = New-Object Drawing.Bitmap($Width, $Height, [Drawing.Imaging.PixelFormat]::Format16bppRgb565)
$rect = New-Object Drawing.Rectangle(0, 0, $Width, $Height)
$data = $bmp.LockBits($rect, [Drawing.Imaging.ImageLockMode]::WriteOnly, $bmp.PixelFormat)
[Runtime.InteropServices.Marshal]::Copy([byte[]]$bytes, $off, $data.Scan0, $px)
$bmp.UnlockBits($data)
$bmp.Save($Out, [Drawing.Imaging.ImageFormat]::Png)
$Out
