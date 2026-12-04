# Ворота M0: «hello» в Блокноте ВМ через клавиатуру Hyper-V и чтение результата.
. "$PSScriptRoot\common.ps1"
& "$PSScriptRoot\guest.ps1" -Command {
    Remove-Item C:\ls-smoke.txt -ErrorAction SilentlyContinue
    Set-Content C:\ls-smoke.txt '' -Encoding UTF8
    # Блокнот должен открыться в интерактивной сессии пользователя: через планировщик
    $a = New-ScheduledTaskAction -Execute 'notepad.exe' -Argument 'C:\ls-smoke.txt'
    Register-ScheduledTask -TaskName ls-smoke -Action $a -User tester -RunLevel Highest -Force | Out-Null
    Start-ScheduledTask -TaskName ls-smoke
}
Start-Sleep 3
& "$PSScriptRoot\send-keys.ps1" -Keys 'hello'
& "$PSScriptRoot\send-keys.ps1" -Scancodes ([byte[]](0x1D, 0x1F, 0x9F, 0x9D))   # Ctrl+S
Start-Sleep 2
$text = & "$PSScriptRoot\guest.ps1" -Command { (Get-Content C:\ls-smoke.txt -Raw).Trim(); Stop-Process -Name notepad -ErrorAction SilentlyContinue; Unregister-ScheduledTask ls-smoke -Confirm:$false }
$shot = & "$PSScriptRoot\screenshot.ps1"
[pscustomobject]@{ Ожидалось = 'hello'; Получено = $text; ИсточникВвода = 'Hyper-V Msvm_Keyboard'; Снимок = $shot; Итог = $(if ($text -eq 'hello') {'ПРОЙДЕН'} else {'ПРОВАЛЕН'}) }
