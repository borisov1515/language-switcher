# Общие функции для опытов M2. Подключение: . .\spikes\scripts\m2-lib.ps1  (до этого: $env:LS_VM_ROOT)
# Всё исполняется в ВМ; нажатия — только через клавиатуру Hyper-V (tools\vm\send-keys.ps1 / TypeScancodes).
$ErrorActionPreference = 'Stop'
$Repo = (Resolve-Path "$PSScriptRoot\..\..").Path
$VmDir = Join-Path $Repo 'tools\vm'
. "$VmDir\common.ps1"
$script:Kb = Get-VmKeyboard
$InputSource = 'Hyper-V Msvm_Keyboard'

$ScanMap = @{
 '1'=0x02;'2'=0x03;'3'=0x04;'4'=0x05;'5'=0x06;'6'=0x07;'7'=0x08;'8'=0x09;'9'=0x0A;'0'=0x0B;'-'=0x0C;'='=0x0D
 'q'=0x10;'w'=0x11;'e'=0x12;'r'=0x13;'t'=0x14;'y'=0x15;'u'=0x16;'i'=0x17;'o'=0x18;'p'=0x19;'['=0x1A;']'=0x1B
 'a'=0x1E;'s'=0x1F;'d'=0x20;'f'=0x21;'g'=0x22;'h'=0x23;'j'=0x24;'k'=0x25;'l'=0x26;';'=0x27;"'"=0x28;'`'=0x29
 '\'=0x2B;'z'=0x2C;'x'=0x2D;'c'=0x2E;'v'=0x2F;'b'=0x30;'n'=0x31;'m'=0x32;','=0x33;'.'=0x34;'/'=0x35;' '=0x39
}
function Send-Scan([byte[]]$codes) { Invoke-CimMethod -InputObject $script:Kb -MethodName TypeScancodes -Arguments @{ scanCodes = $codes } | Out-Null }
function Scan-Of([string]$keys) {
    $l = New-Object System.Collections.Generic.List[byte]
    foreach ($ch in $keys.ToCharArray()) { $c = $ScanMap[[string]$ch]; if (-not $c) { throw "нет скан-кода '$ch'" }; $l.Add([byte]$c); $l.Add([byte]($c -bor 0x80)) }
    ,$l.ToArray()
}
# Печать по одной клавише с паузой DelayMs между ними (как tools\vm\send-keys.ps1)
function Type-Keys([string]$keys, [int]$DelayMs = 60) {
    foreach ($ch in $keys.ToCharArray()) { Send-Scan (Scan-Of ([string]$ch)); if ($DelayMs -gt 0) { Start-Sleep -Milliseconds $DelayMs } }
}
# Вся строка одним вызовом TypeScancodes (максимально быстро); возвращает затраченные мс
function Type-Burst([string]$keys) { $sw = [Diagnostics.Stopwatch]::StartNew(); Send-Scan (Scan-Of $keys); $sw.ElapsedMilliseconds }
function Key-Enter     { Send-Scan ([byte[]](0x1C,0x9C)) }
function Key-Backspace { Send-Scan ([byte[]](0x0E,0x8E)) }
function Key-Tab       { Send-Scan ([byte[]](0x0F,0x8F)) }
function Key-Esc       { Send-Scan ([byte[]](0x01,0x81)) }
function Key-Ctrl([string]$k) { Send-Scan ([byte[]](0x1D, $ScanMap[$k], ($ScanMap[$k] -bor 0x80), 0x9D)) }

# ls-spike в интерактивной сессии ВМ (без окна консоли)
function Spike([string]$a, [int]$t = 30) { & "$VmDir\guest-ui.ps1" -Exe C:\ls\ls-spike.exe -Arguments $a -Wait -TimeoutSec $t }
function SpikeJ([string]$a, [int]$t = 30) { $r = Spike $a $t; try { $r | ConvertFrom-Json } catch { throw "не JSON: [$r] для '$a'" } }
function Guest([scriptblock]$sb) { & "$VmDir\guest.ps1" -Command $sb }
function Shot([string]$name) { $d = Join-Path $Repo 'spikes\results\shots'; New-Item -ItemType Directory -Force $d | Out-Null; & "$VmDir\screenshot.ps1" -Out (Join-Path $d "$name.png") }
