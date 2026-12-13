# Разведка 13 декабря (сборка 14aab07), не стенд: написано под снимок m4-apps.
# Program matrix, step B1: Firefox with the stand's chat page (VM only).
. "$PSScriptRoot\mx-lib.ps1"
Stop-LsAgent; Stop-Procs @('firefox', 'thunderbird', 'soffice.bin', 'QOwnNotes', 'msedge', 'chrome', 'KeePassXC'); Ensure-Other
Guest-Start 'C:\Program Files\Mozilla Firefox\firefox.exe' '-no-remote -profile C:\ls\mx\ff-mx file:///C:/ls/pages/chat.html?stand=1'; Start-Sleep 10
$f = Activate $BrowserWin 800; "firefox: $(Fg-Line $f)"
"calibration: $(Calibrate-Geo)"
$f = Fg; "title after calibration clicks: [$($f.title)]"
"layout mode (agent off): $(Detect-LayoutMode $BrowserWin)"
"start: $(Start-ChatAgent 'firefox')"
"alive: $(Assert-ChatAlive $BrowserWin)"
"=== window entries (chat ru open, outside layout en; expected ru)"
$null = Open-Chat 'ru'; Start-Sleep -Milliseconds 900; "chat open: $(Title-Chat (Fg).title); layout now $($LangOf[[string](Fg).layout])"
foreach ($i in 1..3) { $e = Mx-Entry $BrowserWin 'en' "firefox-ru-$i"; $e | Out-Null; $r = Read-Inp 'inp'; "   probe read back from title: [$($r.text)]"; Start-Sleep 1 }
"=== window entries (chat en open, outside layout ru; expected en)"
$null = Open-Chat 'en'; Start-Sleep -Milliseconds 900
foreach ($i in 1..3) { $e = Mx-Entry $BrowserWin 'ru' "firefox-en-$i"; $e | Out-Null; $r = Read-Inp 'inp'; "   probe read back from title: [$($r.text)]"; Start-Sleep 1 }
"=== chat clicks (as part chats, pause 400 ms)"
foreach ($to in 'ru', 'uk', 'en', 'ru', 'uk', 'en', 'ru', 'uk', 'en') {
  Start-Sleep -Milliseconds 800
  $st = Ensure-WrongStart $to; $f0 = $st.fg; $xy = Geo-Point $to; $null = Diag-Take
  Mouse-Click $xy[0] $xy[1]; $sw = [Diagnostics.Stopwatch]::StartNew(); Wait-Until $sw 400
  Key-Probe; Start-Sleep -Milliseconds 350
  $r = Read-Inp 'inp'; $dg = Diag-Take; $now = Title-Chat $r.fg.title; $script:CurChat = $now
  "CLICK ->$to`: start $($LangOf[[string]$f0.layout]) (fixed $($st.fixed)), chat now '$now', layout $($LangOf[[string]$r.fg.layout]), char [$($r.text)], ok=$(($r.fg.layout -eq $Klid[$to]) -and ($r.text -ceq $Probe[$to]))"
  foreach ($c in @($dg.ctx)) { "   ctx: $(Cx-Line $c)" }
}
"=== end"; End-Part @('firefox')
$j = Join-Path $ResChat 'diag-mx-firefox.jsonl'; $t = @(Get-Content $j); "journal: $($t.Count) lines, non-ASCII $(@($t | ? { $_ -match '[^\x00-\x7F]' }).Count), context $(@($t | ? { $_ -match '""ev"":""context' }).Count), late/not_switched/stall $(@($t | ? { $_ -match '""why"":""(late|not_switched)""|""ev"":""stall' }).Count)"
