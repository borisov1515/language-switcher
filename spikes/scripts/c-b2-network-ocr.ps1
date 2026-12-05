# Раунд 3, B2: сеть ВМ на время установки компонентов распознавания текста (Language.OCR) и сразу отключение.
# Разрешение владельца: «Качай и ставь программы в тестовую машину, сеть ей на время разрешаю». Ничего, кроме Add-WindowsCapability, в сети не делается.
# Начало: восстановить контрольную точку apps-base (без сети) и скопировать в ВМ exe/страницы. Конец: адаптер удалён, сети нет.
$env:LS_VM_ROOT = 'C:\Projects\Language Switcher\vm-data'
$ErrorActionPreference = 'Stop'
$Repo = (Resolve-Path "$PSScriptRoot\..\..").Path; $VmDir = Join-Path $Repo 'tools\vm'
. "$VmDir\common.ps1"
$out = Join-Path $Repo 'spikes\results\c-b2.jsonl'
function Guest([scriptblock]$sb) { & "$VmDir\guest.ps1" -Command $sb }
function Rec($step, $data) { $o = [ordered]@{ step=$step; at=(Get-Date).ToString('s') }; foreach ($k in $data.Keys) { $o[$k] = $data[$k] }; ($o | ConvertTo-Json -Compress -Depth 6) | Add-Content $out -Encoding UTF8; "$step : $(($o | ConvertTo-Json -Compress -Depth 4).Substring(0, [Math]::Min(400, ($o | ConvertTo-Json -Compress -Depth 4).Length)))" }
$ver = { $np = (Get-AppxPackage Microsoft.WindowsNotepad -EA SilentlyContinue | select -First 1).Version
  @{ notepad=$np; edge=(Get-Item 'C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe').VersionInfo.ProductVersion; chrome=(Get-Item 'C:\Program Files\Google\Chrome\Application\chrome.exe').VersionInfo.ProductVersion
     windows=(Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion' | % { "$($_.CurrentBuild).$($_.UBR)" }); hotfixes=@(Get-HotFix | % { $_.HotFixID }); wu_service=(Get-Service wuauserv).Status.ToString()
     free_c_gb=[math]::Round((Get-PSDrive C).Free/1GB,1); uptime_min=[math]::Round(((Get-Date) - (Get-CimInstance Win32_OperatingSystem).LastBootUpTime).TotalMinutes,1) } }

# 0. чистая точка и exe
& "$VmDir\checkpoint.ps1" -Restore apps-base | Out-Null
Start-Sleep 40
$null = & "$VmDir\guest.ps1" -CopyFrom (Join-Path $Repo 'spikes\ls-spike\target\release\ls-spike.exe') -CopyTo C:\ls\
$null = & "$VmDir\guest.ps1" -CopyFrom (Join-Path $Repo 'spikes\pages') -CopyTo C:\ls\
$null = & "$VmDir\guest.ps1" -CopyFrom (Join-Path $Repo 'spikes\scripts\c-seed-server.ps1') -CopyTo C:\ls\
$before = Guest $ver
Rec 'before' @{ versions=$before; adapters_before=@(Get-VMNetworkAdapter -VMName $VmName | % { "$($_.Name) switch=$($_.SwitchName)" }) }

# 1. подключить сеть (Default Switch)
$t0 = Get-Date
$na = Add-VMNetworkAdapter -VMName $VmName -Name 'LS-Temp' -SwitchName 'Default Switch' -Passthru
Rec 'net-on' @{ adapter='LS-Temp'; switch='Default Switch' }
$ip = $null
foreach ($i in 1..40) { Start-Sleep 3; $ip = Guest { Get-NetIPAddress -AddressFamily IPv4 -EA SilentlyContinue | ? { $_.IPAddress -notlike '127.*' -and $_.IPAddress -notlike '169.254.*' } | % { $_.IPAddress } }; if ($ip) { break } }
Rec 'net-ip' @{ ip_guest_present=[bool]$ip; waited_s=[int]((Get-Date) - $t0).TotalSeconds }

# 2. список компонентов Language.OCR
$caps = Guest { Get-WindowsCapability -Online -Name 'Language.OCR*' | % { [pscustomobject]@{ name=$_.Name; state="$($_.State)" } } }
$caps = @($caps | % { @{ name=$_.name; state=$_.state } })
Rec 'ocr-list' @{ count=$caps.Count; capabilities=$caps }

# 3. установка ru-RU, uk-UA, en-US
foreach ($l in 'ru-RU','uk-UA','en-US') {
  $name = "Language.OCR~~~$l~0.0.1.0"; $s = Get-Date
  try { $r = Guest { param() Add-WindowsCapability -Online -Name $using:name | % { @{ online=$_.Online; restart_needed=$_.RestartNeeded } } }; $err = $null } catch { $err = "$_" }
  $st = Guest { (Get-WindowsCapability -Online -Name $using:name).State.ToString() }
  Rec "ocr-install-$l" @{ name=$name; seconds=[int]((Get-Date) - $s).TotalSeconds; result=$r; error=$err; state_after=$st }
}

# 4. сразу убрать сеть
Remove-VMNetworkAdapter -VMName $VmName -Name 'LS-Temp'
$t1 = Get-Date
Start-Sleep 5
$chk = Guest { @{ adapters_up=@(Get-NetAdapter -EA SilentlyContinue | ? Status -eq 'Up' | % { $_.Name }); ipv4=@(Get-NetIPAddress -AddressFamily IPv4 -EA SilentlyContinue | % { $_.IPAddress }); default_route=@(Get-NetRoute -DestinationPrefix '0.0.0.0/0' -EA SilentlyContinue).Count
   dns_google=(Test-Connection 8.8.8.8 -Count 1 -Quiet -EA SilentlyContinue) } }
Rec 'net-off' @{ network_connected_seconds=[int]($t1 - $t0).TotalSeconds; host_side_adapters=@(Get-VMNetworkAdapter -VMName $VmName | % { "$($_.Name) switch=$($_.SwitchName)" }); guest_check=$chk }
$after = Guest $ver
Rec 'after' @{ versions=$after; notepad_changed=($before.notepad -ne $after.notepad); edge_changed=($before.edge -ne $after.edge); chrome_changed=($before.chrome -ne $after.chrome); windows_changed=($before.windows -ne $after.windows) }
