# Разведка 13 декабря (сборка 14aab07), не стенд: написано под снимок m4-apps.
# Program matrix, step B3: Thunderbird compose window (VM only). Message text: stand phrases from C:\ls\mx\tb-ru.eml / tb-en.eml.
. "$PSScriptRoot\mx-lib.ps1"
function Spike-Read { $o = & "$VmDir\guest-ui.ps1" -Exe 'C:\ls\ls-spike.exe' -Arguments 'read' -Wait; try { "$o" | ConvertFrom-Json } catch { $null } }
function Read-Line($j) { if (-not $j) { return 'read failed' }; $t = [string]$j.text; "control_type=$($j.control_type) class=$($j.class) name_len=$("$($j.name)".Length) source=$($j.source) text_len=$($t.Length) tail=[$(($t -replace '\s+$', '').Substring([Math]::Max(0, ($t -replace '\s+$', '').Length - 6)))] ms=$($j.ms)" }
Stop-LsAgent; Stop-Procs @('firefox', 'thunderbird', 'soffice.bin', 'soffice', 'QOwnNotes', 'msedge', 'chrome', 'KeePassXC'); Ensure-Other
$first = $true
foreach ($case in @(@{ lang = 'ru'; wrong = 'en' }, @{ lang = 'en'; wrong = 'ru' })) {
  "=== Thunderbird compose, text $($case.lang), entered with $($case.wrong)"
  Stop-Procs @('thunderbird'); Start-Sleep 2
  Guest-Start 'C:\Program Files\Mozilla Thunderbird\thunderbird.exe' '-no-remote -profile C:\ls\mx\tb-mx'; Start-Sleep 18
  "main: $(Fg-Line (Fg))"
  Guest-Start 'C:\Program Files\Mozilla Thunderbird\thunderbird.exe' "-no-remote -profile C:\ls\mx\tb-mx C:\ls\mx\tb-$($case.lang).eml"; Start-Sleep 10
  $win = 'Write:'; $f = Activate $win 800; "compose: $(Fg-Line $f)"
  if ($f.title -notlike 'Write:*') { "compose window is not in front, case skipped"; continue }
  "focus on open: $(Read-Line (Spike-Read))"; $null = Activate $win 500
  # body: Ctrl+End does nothing in address fields, so first make sure the focused element is the message document
  $j = Spike-Read; $tries = 0
  while ($j -and $j.control_type -ne 50030 -and $tries -lt 6) { $null = Activate $win 400; Key-Tab; Start-Sleep -Milliseconds 400; $j = Spike-Read; $tries++ }
  $null = Activate $win 500; Key-CtrlEnd; Start-Sleep -Milliseconds 300
  "focus before entries (after $tries Tab): $(Read-Line (Spike-Read))"; $null = Activate $win 500
  if ($first) { "start: $(Start-ChatAgent 'thunderbird')"; "alive: $(Assert-ChatAlive $win)"; $first = $false }
  foreach ($i in 1..3) { $null = Mx-Entry $win $case.wrong "thunderbird-$($case.lang)-$i"; Start-Sleep 1 }
  $null = Activate $win 500; "focus after entries: $(Read-Line (Spike-Read))"
}
"=== end"; End-Part @('thunderbird')
$j = Join-Path $ResChat 'diag-mx-thunderbird.jsonl'; $t = @(Get-Content $j); "journal: $($t.Count) lines, non-ASCII $(@($t | ? { $_ -match '[^\x00-\x7F]' }).Count), context $(@($t | ? { $_ -match '""ev"":""context' }).Count), late/not_switched/stall $(@($t | ? { $_ -match '""why"":""(late|not_switched)""|""ev"":""stall' }).Count)"
