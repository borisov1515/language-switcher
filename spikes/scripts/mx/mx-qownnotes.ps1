# Разведка 13 декабря (сборка 14aab07), не стенд: написано под снимок m4-apps.
# Program matrix, step B4: QOwnNotes (Qt 6 Widgets), portable mode (VM only). Notes: stand phrases, one note in the folder.
. "$PSScriptRoot\mx-lib.ps1"
function Spike-Read { $o = & "$VmDir\guest-ui.ps1" -Exe 'C:\ls\ls-spike.exe' -Arguments 'read' -Wait; try { "$o" | ConvertFrom-Json } catch { $null } }
function Read-Line($j) { if (-not $j) { return 'read failed' }; $t = ([string]$j.text) -replace '\s+$', ''; "control_type=$($j.control_type) class=$($j.class) name_len=$("$($j.name)".Length) source=$($j.source) text_len=$($t.Length) tail=[$($t.Substring([Math]::Max(0, $t.Length - 6)))] ms=$($j.ms)" }
function Note-Tail([string]$l) { G { param($l) $p = "C:\ls\apps\qownnotes\Data\notes-ru\stand-$l.md"; if (Test-Path $p) { $t = ([IO.File]::ReadAllText($p, [Text.Encoding]::UTF8)) -replace '\s+$', ''; "length $($t.Length), tail [" + $t.Substring([Math]::Max(0, $t.Length - 10)) + "]" } else { 'no file' } } @($l) }
function Start-Qon([string]$l) {
  Stop-Procs @('QOwnNotes'); Start-Sleep 2
  G { param($l) Remove-Item C:\ls\apps\qownnotes\Data\notes-ru\*.md -Force -EA SilentlyContinue; Copy-Item "C:\ls\mx\notes-$l\stand-$l.md" C:\ls\apps\qownnotes\Data\notes-ru\ -Force } @($l)
  Guest-Start 'C:\ls\apps\qownnotes\QOwnNotes.exe' '--portable'; Start-Sleep 12
}
Stop-LsAgent; Stop-Procs @('firefox', 'thunderbird', 'soffice.bin', 'soffice', 'QOwnNotes', 'msedge', 'chrome', 'KeePassXC'); Ensure-Other
$win = 'QOwnNotes'; $first = $true
foreach ($case in @(@{ lang = 'ru'; wrong = 'en' }, @{ lang = 'en'; wrong = 'ru' })) {
  "=== QOwnNotes, note text $($case.lang), entered with $($case.wrong)"
  Start-Qon $case.lang
  $f = Activate $win 800; "window: $(Fg-Line $f)"
  if ($f.exe -notlike 'QOwnNotes*') { "QOwnNotes window is not in front, case skipped"; continue }
  "focus on open: $(Read-Line (Spike-Read))"; $null = Activate $win 500
  # editor: click in the middle of the window, check what took focus; other points if it is not a text editor
  $ok = $false
  foreach ($pt in @(@(520, 420), @(430, 360), @(620, 480))) {
    Mouse-Click $pt[0] $pt[1]; Start-Sleep -Milliseconds 600; $j = Spike-Read; "click $($pt -join ','): $(Read-Line $j)"; $null = Activate $win 400
    if ($j -and "$($j.class)" -match 'TextEdit|MarkdownTextEdit|QOwnNotes' -and $j.control_type -in 50004, 50030) { $ok = $true; break }
  }
  Key-CtrlEnd; Start-Sleep -Milliseconds 300; "editor focused: $ok; before entries: $(Read-Line (Spike-Read))"; $null = Activate $win 500
  if ($first) { "start: $(Start-ChatAgent 'qownnotes')"; "alive: $(Assert-ChatAlive $win)"; $first = $false }
  foreach ($i in 1..3) { $null = Mx-Entry $win $case.wrong "qownnotes-$($case.lang)-$i"; Start-Sleep 1 }
  $null = Activate $win 500; "focus after entries: $(Read-Line (Spike-Read))"
  Start-Sleep 14; "note file after 14 s: $(Note-Tail $case.lang)"
}
"=== QOwnNotes, focus on the note list (note text en, entered with ru)"
Start-Qon 'en'; $f = Activate $win 800; "window: $(Fg-Line $f)"
$j = Spike-Read; "focus on open: $(Read-Line $j)"; $tries = 0
while ($j -and $j.control_type -notin 50007, 50023, 50024, 50008 -and $tries -lt 6) { $null = Activate $win 400; Key-Tab; Start-Sleep -Milliseconds 400; $j = Spike-Read; $tries++; "after Tab $tries`: $(Read-Line $j)" }
$null = Activate $win 500
$null = Mx-Entry $win 'ru' 'qownnotes-list-1'
$null = Activate $win 500; "focus after entry: $(Read-Line (Spike-Read))"
"=== end"; End-Part @('QOwnNotes')
$j = Join-Path $ResChat 'diag-mx-qownnotes.jsonl'; $t = @(Get-Content $j); "journal: $($t.Count) lines, non-ASCII $(@($t | ? { $_ -match '[^\x00-\x7F]' }).Count), context $(@($t | ? { $_ -match '""ev"":""context' }).Count), late/not_switched/stall $(@($t | ? { $_ -match '""why"":""(late|not_switched)""|""ev"":""stall' }).Count)"
