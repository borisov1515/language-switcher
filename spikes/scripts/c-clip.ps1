# Служебный сценарий для ВМ: текст буфера обмена -> C:\ls\clip.txt (UTF-8). Запускать в интерактивной сессии: powershell -STA -File c-clip.ps1
Add-Type -AssemblyName PresentationCore
$t = ''; try { $t = [Windows.Clipboard]::GetText() } catch {}
[IO.File]::WriteAllText('C:\ls\clip.txt', $t, (New-Object Text.UTF8Encoding($false)))
