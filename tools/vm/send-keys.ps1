<#
.SYNOPSIS
  Подаёт нажатия в ВМ через синтетическую клавиатуру Hyper-V (Msvm_Keyboard).
  Для гостевой Windows это аппаратная клавиатура, а не SendInput.
.EXAMPLE
  .\send-keys.ps1 -Keys 'ghbdtn '      # по позициям клавиш US-раскладки, независимо от раскладки в гостe
  .\send-keys.ps1 -Scancodes 0x39       # пробел по скан-коду
  .\send-keys.ps1 -Keys 'hello' -DelayMs 120
#>
param([string]$Keys, [byte[]]$Scancodes, [int]$DelayMs = 60)
. "$PSScriptRoot\common.ps1"
$kb = Get-VmKeyboard

# Скан-коды набора 1 для позиций US-клавиатуры. Буквы ввода зависят от раскладки внутри ВМ — так и нужно.
$map = @{
 '1'=0x02;'2'=0x03;'3'=0x04;'4'=0x05;'5'=0x06;'6'=0x07;'7'=0x08;'8'=0x09;'9'=0x0A;'0'=0x0B;'-'=0x0C;'='=0x0D
 'q'=0x10;'w'=0x11;'e'=0x12;'r'=0x13;'t'=0x14;'y'=0x15;'u'=0x16;'i'=0x17;'o'=0x18;'p'=0x19;'['=0x1A;']'=0x1B
 'a'=0x1E;'s'=0x1F;'d'=0x20;'f'=0x21;'g'=0x22;'h'=0x23;'j'=0x24;'k'=0x25;'l'=0x26;';'=0x27;"'"=0x28;'`'=0x29
 '\'=0x2B;'z'=0x2C;'x'=0x2D;'c'=0x2E;'v'=0x2F;'b'=0x30;'n'=0x31;'m'=0x32;','=0x33;'.'=0x34;'/'=0x35;' '=0x39
}
$shifted = @{ '!'='1';'@'='2';'#'='3';'$'='4';'%'='5';'^'='6';'&'='7';'*'='8';'('='9';')'='0';'_'='-';'+'='='
 '{'='[';'}'=']';':'=';';'"'="'";'~'='`';'|'='\';'<'=',';'>'='.';'?'='/' }

function Send-Scan([byte[]]$codes) {
    Invoke-CimMethod -InputObject $kb -MethodName TypeScancodes -Arguments @{ scanCodes = $codes } | Out-Null
}

if ($Scancodes) { Send-Scan $Scancodes }
if ($Keys) {
    foreach ($ch in $Keys.ToCharArray()) {
        $s = [string]$ch; $shift = $false
        if ($s -cmatch '[A-Z]') { $shift = $true; $s = $s.ToLower() }
        elseif ($shifted.ContainsKey($s)) { $shift = $true; $s = $shifted[$s] }
        if ($s -eq "`n") { $code = 0x1C } elseif ($map.ContainsKey($s)) { $code = $map[$s] } else { throw "Нет скан-кода для '$ch'" }
        if ($shift) { Send-Scan ([byte[]](0x2A, $code, ($code -bor 0x80), 0xAA)) }
        else        { Send-Scan ([byte[]]($code, ($code -bor 0x80))) }
        Start-Sleep -Milliseconds $DelayMs
    }
}
