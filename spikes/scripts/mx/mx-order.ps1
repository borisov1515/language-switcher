# Порядок запуска LibreOffice Writer и программы, 15 декабря (сборка 14aab07), не стенд: только ВМ LS-Test, снимок m4-apps.
# Вопрос: какое действие программы при запуске Writer портит ему доступность (UI Automation отдаёт окно без документа).
# Каждый опыт: Writer запускается с одним и тем же документом (w4-ru.odt, фразы стенда), через 12 с щелчок мышью Hyper-V по
# последней строке текста, затем mxq.ps1 count: сколько элементов отдаёт окно (весь сырой вид и как прежний счёт tree -Depth 4),
# есть ли документ (50030) и абзацы (50025), тип элемента с фокусом. Всё время рядом идёт mxw.ps1: время появления окон
# soffice.bin и переднего окна (только user32), а в опытах d — один заданный вызов при появлении каждого окна.
#   a      программа (--background --diag-log), настройки по умолчанию, запущена до Writer
#   b      то же, функция 2 выключена в настройках (chat_language=false)
#   c      то же, программа на паузе (paused=true)
#   e      Writer запущен, через 12 с запускается программа (ожидание не меньше 10 с), затем щелчок и счёт
#   n      без программы, mxw без вызовов (контроль для d)
#   <опыт>~splash  то же, но Writer запускается с заставкой (без --nologo)
#   d-<вызов>+<мс> то же, но вызов через столько мс после выхода окна вперёд
#   d-<вызов> без программы, mxw с вызовом: focus, client, caret, findall, probe, winevent, winevent-focus (см. mxw.ps1)
# Журналы программы: diag-ord-<опыт>.jsonl; записи опытов: ord-results.jsonl; журналы mxw: w-<опыт>.txt. Текста документа
# и снимков экрана нет: только коды, числа, классы окон и время.
param([string[]]$Modes = @('a'), [int]$Reps = 3, [string]$Out = '', [string]$WriterArgs = '--norestore --nologo', [string]$Interop = (Join-Path $PSScriptRoot 'Interop.UIA.dll'))
$ReqReps = $Reps   # mx-lib.ps1 sets $Reps = 3 for the stand functions
. "$PSScriptRoot\mx-lib.ps1"
$Tag = 'ord'
if (-not $Out) { $Out = Join-Path $PSScriptRoot '..\..\results\chat-vm\mx-writer-order' }
$ResChat = (New-Item -ItemType Directory -Force $Out).FullName
$Build = 'C:\Projects\Language Switcher\verified-builds\typoglot-14aab07.exe'
function MQ([string]$a) { & "$VmDir\guest-ui.ps1" -Exe 'powershell.exe' -Arguments "-NoProfile -ExecutionPolicy Bypass -File C:\ls\mx\q\mxq.ps1 $a" -Wait -TimeoutSec 120 }
function Rec2($o) { [IO.File]::AppendAllText((Join-Path $ResChat 'ord-results.jsonl'), (($o | ConvertTo-Json -Compress -Depth 5) + "`n"), (New-Object Text.UTF8Encoding($false))) }

Stop-LsAgent; Stop-Procs @('firefox', 'thunderbird', 'soffice.bin', 'soffice', 'QOwnNotes', 'msedge', 'chrome', 'KeePassXC'); Ensure-Other
$hostSha = (Get-FileHash $Build).Hash
if ((G { if (Test-Path C:\ls\app\typoglot.exe) { (Get-FileHash C:\ls\app\typoglot.exe).Hash } }) -ne $hostSha) {
  G { New-Item -ItemType Directory -Force C:\ls\app | Out-Null }; Copy-Item -ToSession (Sess) -Path $Build -Destination 'C:\ls\app\typoglot.exe' -Force
}
$guestSha = G { (Get-FileHash C:\ls\app\typoglot.exe).Hash }
"build: verified-builds\typoglot-14aab07.exe sha256 $hostSha; in the guest $guestSha; match $($hostSha -eq $guestSha)"
G { New-Item -ItemType Directory -Force C:\ls\mx\q | Out-Null }
foreach ($n in 'mxq.ps1', 'mxw.ps1') { Copy-Item -ToSession (Sess) -Path (Join-Path $PSScriptRoot $n) -Destination "C:\ls\mx\q\$n" -Force }
Copy-Item -ToSession (Sess) -Path $Interop -Destination 'C:\ls\mx\q\Interop.UIA.dll' -Force
"guest: $(G { "LibreOffice $((Get-Item 'C:\Program Files\LibreOffice\program\soffice.bin').VersionInfo.ProductVersion); Windows $((Get-CimInstance Win32_OperatingSystem).Version)" })"

# the document: stand phrases in Russian, twice, default paragraph style (as w4-ru.odt of 13 December)
if (-not (G { Test-Path C:\ls\mx\w4-ru.odt })) {
  $ps = @((@($DocText['ru'] -split "`n") * 2) | % { '<text:p>' + [Security.SecurityElement]::Escape($_) + '</text:p>' })
  $fodt = '<?xml version="1.0" encoding="UTF-8"?><office:document xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" office:version="1.3" office:mimetype="application/vnd.oasis.opendocument.text"><office:body><office:text>' + ($ps -join '') + '</office:text></office:body></office:document>'
  G { param($x) New-Item -ItemType Directory -Force C:\ls\mx | Out-Null; [IO.File]::WriteAllText('C:\ls\mx\w4-ru.fodt', $x, (New-Object Text.UTF8Encoding($false))) } @($fodt)
  G { $p = Start-Process 'C:\Program Files\LibreOffice\program\soffice.exe' -ArgumentList '--headless', '--norestore', '--convert-to', 'odt', '--outdir', 'C:\ls\mx', 'C:\ls\mx\w4-ru.fodt' -Wait -PassThru; "convert exit $($p.ExitCode)" }
  Start-Sleep 2; Stop-Procs @('soffice.bin', 'soffice')
}
"document: $(G { $f = Get-Item C:\ls\mx\w4-ru.odt; "$($f.Name) $($f.Length) bytes sha256 $((Get-FileHash $f.FullName).Hash.Substring(0,16))" })"

# settings of the program in the guest (read by the program at start)
$SetPath = G { Join-Path $env:LOCALAPPDATA 'Typoglot\settings.json' }
$SetOrig = G { param($p) if (Test-Path $p) { Get-Content $p -Raw } else { '' } } @($SetPath)
"guest settings $SetPath : $(if ($SetOrig) { 'present' } else { 'absent (defaults)' })"
function Set-Settings([bool]$chat, [bool]$paused) {
  G { param($p, $orig, $chat, $paused)
      $o = if ($orig) { $orig | ConvertFrom-Json } else { [pscustomobject]@{ version = 1 } }
      foreach ($k in @{ chat_language = $chat; paused = $paused }.GetEnumerator()) { if ($o.PSObject.Properties[$k.Key]) { $o.($k.Key) = $k.Value } else { $o | Add-Member -NotePropertyName $k.Key -NotePropertyValue $k.Value } }
      New-Item -ItemType Directory -Force (Split-Path $p) | Out-Null
      [IO.File]::WriteAllText($p, ($o | ConvertTo-Json -Depth 5), (New-Object Text.UTF8Encoding($false)))
      $r = Get-Content $p -Raw | ConvertFrom-Json; "chat_language=$($r.chat_language) paused=$($r.paused)" } @($SetPath, $SetOrig, $chat, $paused)
}
function Restore-Settings { G { param($p, $orig) if ($orig) { [IO.File]::WriteAllText($p, $orig, (New-Object Text.UTF8Encoding($false))) } else { Remove-Item $p -EA SilentlyContinue } } @($SetPath, $SetOrig) }

function Run-Trial([string]$mode, [int]$i) {
  $label = "$mode-$i"; $name = "ord-$label.odt"; $wargs = if ($mode -like '*~splash') { '--norestore' } else { $WriterArgs }; $mode = ($mode -split '~')[0]; $call = if ($mode -like 'd-*') { ($mode.Substring(2) -split '\+')[0] } else { 'none' }; $delay = if ($mode -match '\+(\d+)$') { [int]$Matches[1] } else { 0 }
  $prog = $mode -in 'a', 'b', 'c'
  "=== $label"
  Stop-LsAgent; Stop-Procs @('soffice.bin', 'soffice'); Ensure-Other
  G { param($n) Remove-Item 'C:\ls\mx\.~lock*' -Force -EA SilentlyContinue; Copy-Item C:\ls\mx\w4-ru.odt "C:\ls\mx\$n" -Force } @($name)
  $settings = switch ($mode) { 'b' { Set-Settings $false $false } 'c' { Set-Settings $true $true } default { Set-Settings $true $false } }
  "settings: $settings"
  if ($prog) { "program: $(Start-ChatAgent $label)" }
  $wlog = "C:\ls\mx\w-$label.txt"; G { param($p) Remove-Item $p -EA SilentlyContinue } @($wlog)
  & "$VmDir\guest-ui.ps1" -Exe 'powershell.exe' -Arguments "-NoProfile -ExecutionPolicy Bypass -File C:\ls\mx\q\mxw.ps1 -Call $call -DelayMs $delay -Seconds 32 -Out $wlog"
  Start-Sleep 5   # the watcher compiles its helper (Add-Type) before it starts watching; its first line tells when
  Guest-Start 'C:\Program Files\LibreOffice\program\swriter.exe' "$wargs C:\ls\mx\$name"
  Start-Sleep 12
  if ($mode -eq 'e') { "program (Writer has been up 12 s): $(Start-ChatAgent $label)" }
  $f = Activate $name 800; $fg = Fg-Line $f
  $rect = (MQ 'rect') -join ' '; $m = [regex]::Match($rect, 'window_rect=(-?\d+),(-?\d+),')
  $x = [int]$m.Groups[1].Value + 117; $y = [int]$m.Groups[2].Value + 391
  $count0 = ((MQ 'count') -join ' ').Trim(); $null = Activate $name 500
  Mouse-Click $x $y; Start-Sleep -Milliseconds 1000
  $count = ((MQ 'count') -join ' ').Trim()
  "front: $fg"; "$rect; click at $x,$y"; "before click: $count0"; "after click:  $count"
  # wait for the watcher to finish and take its log
  $w = ''; foreach ($k in 1..20) { $w = G { param($p) if (Test-Path $p) { Get-Content $p -Raw } } @($wlog); if ($w) { break }; Start-Sleep 2 }
  ($w -split "`r?`n" | ? { $_ }) | % { "   w: $_" }
  [IO.File]::WriteAllText((Join-Path $ResChat "w-$label.txt"), "$w", (New-Object Text.UTF8Encoding($false)))
  $null = Activate $name 500; Key-AltF4; Start-Sleep 3
  if ($prog -or $mode -eq 'e') { Stop-LsAgent; Save-Diag; $script:DiagName = '' }
  Stop-Procs @('soffice.bin', 'soffice')
  $cm = [regex]::Match($count, 'all=(\d+) depth4_printed=(\d+) documents_50030=(\d+) paragraphs_50025=(\d+) focus_type=(-?\d+) focus_is_window=(\w+)')
  Rec2 ([ordered]@{ trial = $label; mode = $mode; call = $call; delay_ms = $delay; program = $(if ($prog) { 'before Writer' } elseif ($mode -eq 'e') { 'after Writer (12 s)' } else { 'none' }); settings = $settings
    writer_args = $wargs; click = "$x,$y"; all = [int]$cm.Groups[1].Value; depth4 = [int]$cm.Groups[2].Value; documents = [int]$cm.Groups[3].Value; paragraphs = [int]$cm.Groups[4].Value
    focus_type = [int]$cm.Groups[5].Value; focus_is_window = $cm.Groups[6].Value; before_click = $count0; build_sha256 = $guestSha; writer = 'LibreOffice Writer 26.8.3.1'; input = 'Hyper-V Msvm_SyntheticMouse (click), ls-spike activate'
    confirmed = 'automatically, mxq.ps1 count (UI Automation, independent of the program)'; at = (Get-Date).ToString('s') })
}

foreach ($mode in $Modes) { foreach ($i in 1..$ReqReps) { Run-Trial $mode $i } }
Restore-Settings
"=== end"; End-Part @('soffice.bin', 'soffice')
