# Функция 2 (язык до первой буквы; FR-14..FR-17, ADR-039): короткая проверка в ВМ LS-Test перед мерным прогоном.
# Ввод — только клавиатура и мышь Hyper-V (Msvm_Keyboard, Msvm_SyntheticMouse). Агент: ls-agent --chat --diag-log,
# без --accept-injected. Буква подтверждается независимо от агента: Блокнот — ls-spike read (UIA, без ввода),
# Edge — заголовок окна страницы chat.html (inp=…); раскладка — ls-spike fg. Снимков экрана нет.
#   chat-smoke.ps1 [-Parts baseline,notepad,edge,click] [-SwitchBy keys|spike] [-Reps 3] [-WaitMs 600] [-Out smoke.jsonl]
# Вход по Alt+Tab: окно-цель выводится вперёд (чтобы Alt+Tab из Проводника вёл в него), затем Проводник, в нём
# включается начальная раскладка, Alt+Tab, пауза WaitMs, клавиша 0x1F (S).
# -SwitchBy keys: раскладка в Проводнике меняется клавишами Win+Пробел (как человек; при общей раскладке Windows
#   переносит её в окно, в которое входят). -SwitchBy spike: ls-spike switch postfocus (меняется раскладка одного окна).
# Первый прогон (smoke-…-invalid-explorer-not-activated.jsonl) недействителен: «activate pages» находил окно Edge
# «Restore pages» вместо Проводника. Теперь Проводник ищется по «pages - File», а окно «Restore pages» не показывается.
param([string[]]$Parts = @('baseline','notepad','edge','click'), [ValidateSet('keys','spike')][string]$SwitchBy = 'keys', [int]$Reps = 3, [int]$WaitMs = 600, [string]$Out = 'smoke.jsonl', [string]$AgentArgs = '--chat', [string]$AgentCommit = '')
$env:LS_VM_ROOT = 'C:\Projects\Language Switcher\vm-data'
. "$PSScriptRoot\m2-lib.ps1"
$EN = '04090409'; $RU = '04190419'
$Edge = 'C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe'
$ResChat = Join-Path $Repo 'spikes\results\chat-vm'
New-Item -ItemType Directory -Force $ResChat | Out-Null
$Commit = if ($AgentCommit) { $AgentCommit } else { (& git -C $Repo rev-parse HEAD).Trim() }
$Diag = 'C:\ls\f2\diag.jsonl'
$DocName = 'f2-ru.txt'; $DocPath = "C:\ls\f2\$DocName"
$ExplWin = '"pages - File"'
# Свой текст стенда для Блокнота (четыре русских предложения).
$DocText = "Сегодня утром привезли новые столы для переговорной комнаты.`r`nПосле обеда нужно проверить расписание поездов на следующую неделю.`r`nБиблиотека закрывается раньше обычного, поэтому книги лучше вернуть заранее.`r`nВечером обещают сильный ветер и небольшой дождь."

function G([scriptblock]$sb, [object[]]$a = @()) { Invoke-Command -VMName $VmName -Credential (Get-GuestCredential) -ScriptBlock $sb -ArgumentList $a }
$script:AgentOn = $false
function Rec($o) {
  $o['commit'] = $Commit; $o['agent'] = $(if ($script:AgentOn) { "ls-agent.exe $AgentArgs --diag-log (sha256 $script:AgentSha)" } else { 'не запущен (контроль)' })
  $o['switch_by'] = $(if ($SwitchBy -eq 'keys') { 'Win+Пробел клавиатурой Hyper-V' } else { 'ls-spike switch postfocus' })
  $o['input'] = 'Hyper-V Msvm_Keyboard / Msvm_SyntheticMouse'; $o['confirmed'] = 'автоматически (стенд), не человек'
  ($o | ConvertTo-Json -Compress -Depth 8) | Add-Content (Join-Path $ResChat $Out) -Encoding UTF8
}
$script:Mouse = Get-CimAssociatedInstance -InputObject (Get-VmCim) -ResultClassName Msvm_SyntheticMouse
function Mouse-Click([int]$x, [int]$y) {
  Invoke-CimMethod -InputObject $script:Mouse -MethodName SetAbsolutePosition -Arguments @{ horizontalPosition = $x; verticalPosition = $y } | Out-Null
  Start-Sleep -Milliseconds 150
  Invoke-CimMethod -InputObject $script:Mouse -MethodName ClickButton -Arguments @{ buttonIndex = [uint32]1 } | Out-Null
}
function Key-AltTab { Send-Scan ([byte[]](0x38,0x0F,0x8F,0xB8)) }
function Key-WinSpace { Send-Scan ([byte[]](0xE0,0x5B,0x39,0xB9,0xE0,0xDB)) }
function Key-S { Send-Scan ([byte[]](0x1F,0x9F)) }
function Parse-Title($t, $f) { if ($t -match "$f=(`"(?:[^`"\\]|\\.)*`")") { $Matches[1] | ConvertFrom-Json } else { $null } }
function Stop-Procs([string[]]$names) { G { param($names) foreach ($n in $names) { Get-Process $n -EA SilentlyContinue | Stop-Process -Force } } @(,$names) }
# Раскладка окна с фокусом: клавишами (до 4 нажатий Win+Пробел, раскладок три) или ls-spike. Возвращает число нажатий.
function Set-Layout([string]$klid) {
  if ($SwitchBy -eq 'spike') { $null = SpikeJ "switch postfocus $klid"; Start-Sleep -Milliseconds 500; return 0 }
  foreach ($n in 0..3) { if ((SpikeJ 'fg').layout -eq $klid) { return $n }; Key-WinSpace; Start-Sleep -Milliseconds 900 }
  return 4
}

# --- журнал агента: только коды и числа (ADR-016)
$script:DiagPos = 0
function Diag-New { $all = @(G { param($p) if (Test-Path $p) { Get-Content $p -Encoding UTF8 } } @($Diag)); $new = @($all | Select-Object -Skip $script:DiagPos); $script:DiagPos = $all.Count; $new }
function Ctx($lines) { @($lines | ? { $_ -match '"ev":"context"' }) }
function Others($lines) { @($lines | ? { $_ -and $_ -notmatch '"ev":"context"' } | % { try { $x = $_ | ConvertFrom-Json; if ($x.PSObject.Properties['t']) { "$($x.ev):$($x.note)/$($x.app)" } else { "$($x.ev)" } } catch { 'bad_line' } }) }
function Stop-LsAgent { G { Get-Process ls-agent, typoglot -EA SilentlyContinue | Stop-Process -Force }; Start-Sleep -Milliseconds 500; $script:AgentOn = $false }
function Start-LsAgent {
  Stop-LsAgent; G { param($p) Remove-Item $p -EA SilentlyContinue } @($Diag); $script:DiagPos = 0
  & "$VmDir\guest-ui.ps1" -Exe C:\ls\ls-agent.exe -Arguments "$AgentArgs --diag-log $Diag"
  Start-Sleep 4
  if (-not (G { [bool](Get-Process ls-agent -EA SilentlyContinue) })) { throw 'ls-agent не запустился' }
  $script:AgentOn = $true
  "агент запущен: " + ((Diag-New) -join ' ')
}

# --- прямоугольники элементов страницы chat.html (UI Automation в сессии пользователя; масштаб 100 %)
$RectSrc = @'
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
$A = [System.Windows.Automation.AutomationElement]; $T = [System.Windows.Automation.TreeScope]; $C = [System.Windows.Automation.ControlType]
function Get-Mid($e) { $r = $e.Current.BoundingRectangle; "$([int]($r.X + $r.Width / 2)),$([int]($r.Y + $r.Height / 2))" }
$res = 'none'
foreach ($try in 1..8) {
  $win = $null
  foreach ($w in $A::RootElement.FindAll($T::Children, [System.Windows.Automation.Condition]::TrueCondition)) { if ($w.Current.Name -like '*LS-Spike Chat*') { $win = $w } }
  if ($win) {
    $doc = $win.FindFirst($T::Descendants, (New-Object System.Windows.Automation.PropertyCondition($A::ControlTypeProperty, $C::Document)))
    if ($doc) {
      $btn = @($doc.FindAll($T::Descendants, (New-Object System.Windows.Automation.PropertyCondition($A::ControlTypeProperty, $C::Button))))
      $ed = @($doc.FindAll($T::Descendants, (New-Object System.Windows.Automation.PropertyCondition($A::ControlTypeProperty, $C::Edit))))
      if ($btn.Count -ge 5 -and $ed.Count -ge 2) {
        $wr = $win.Current.BoundingRectangle
        $res = '{"win":"' + "$([int]$wr.X),$([int]$wr.Y),$([int]$wr.Width),$([int]$wr.Height)" + '","en":"' + (Get-Mid $btn[0]) + '","ru":"' + (Get-Mid $btn[1]) + '","uk":"' + (Get-Mid $btn[2]) + '","inp":"' + (Get-Mid $ed[$ed.Count - 1]) + '","buttons":' + $btn.Count + ',"edits":' + $ed.Count + ',"try":' + $try + '}'
        break
      }
    }
  }
  Start-Sleep -Milliseconds 700
}
$res
'@
function Page-Rects {
  G { param($src) [IO.File]::WriteAllText('C:\ls\f2\rects.ps1', $src, (New-Object Text.UTF8Encoding($true))) } @($RectSrc)
  $r = & "$VmDir\guest-ui.ps1" -Exe powershell.exe -Arguments '-NoProfile -ExecutionPolicy Bypass -File C:\ls\f2\rects.ps1' -Wait -TimeoutSec 60
  try { $j = "$r".Trim() | ConvertFrom-Json } catch { throw "прямоугольники страницы не получены: [$r]" }
  $o = @{}; foreach ($k in 'en','ru','uk','inp') { $xy = $j.$k -split ','; $o[$k] = @([int]$xy[0], [int]$xy[1]) }; $o['raw'] = "$r".Trim(); $o
}

# --- подготовка
Stop-LsAgent
Stop-Procs @('KeePassXC','notepad','msedge','chrome')
Start-Sleep 2
# Блокнот Windows 11 помнит несохранённые вкладки: после принудительного завершения он открывает прежний документ с
# пометкой «изменён» и ставит фокус не в текст (второй прогон: фокус InputSiteWindowClass, поле не читалось).
# Поэтому память вкладок стирается, а после запуска проверяется, что фокус в поле документа.
G { param($p, $t, $d) New-Item -ItemType Directory -Force C:\ls\f2 | Out-Null; [IO.File]::WriteAllText($p, $t, (New-Object Text.UTF8Encoding($false)))
    Remove-Item $d -EA SilentlyContinue
    Get-ChildItem 'C:\Users\*\AppData\Local\Packages\Microsoft.WindowsNotepad_*\LocalState' -Directory -EA SilentlyContinue | % { Remove-Item (Join-Path $_.FullName 'TabState\*'), (Join-Path $_.FullName 'WindowState\*') -Recurse -Force -EA SilentlyContinue } } @($DocPath, $DocText, $Diag)
$script:AgentSha = [string](G { (Get-FileHash C:\ls\ls-agent.exe).Hash })
"сборка: коммит $Commit; ls-agent.exe в ВМ sha256 $script:AgentSha; смена раскладки в Проводнике: $SwitchBy"
$t = SpikeJ "activate $ExplWin"
if (-not $t.ok) { & "$VmDir\guest-ui.ps1" -Exe explorer.exe -Arguments 'C:\ls\pages'; Start-Sleep 4; $t = SpikeJ "activate $ExplWin"; if (-not $t.ok) { throw 'окно Проводника pages не найдено' } }
& "$VmDir\guest-ui.ps1" -Exe notepad.exe -Arguments $DocPath; Start-Sleep 6
& "$VmDir\guest-ui.ps1" -Exe $Edge -Arguments "--user-data-dir=C:\ls\edge-prof --no-first-run --no-default-browser-check --hide-crash-restore-bubble file:///C:/ls/pages/chat.html?lang=en"; Start-Sleep 10
$rp = SpikeJ 'activate "Restore pages"'
if ($rp.ok) { Key-Esc; Start-Sleep 1; if ((SpikeJ 'activate "Restore pages"').ok) { throw 'окно Edge «Restore pages» не закрылось' } }
"окно Edge «Restore pages»: $(if ($rp.ok) { 'было, закрыто клавишей Esc' } else { 'нет' })"
$a = SpikeJ 'activate LS-Spike Chat'; "окно Edge: $($a.ok) [$($a.title)]"
$Rc = Page-Rects; "элементы страницы: $($Rc.raw)"
Mouse-Click $Rc.inp[0] $Rc.inp[1]; Start-Sleep -Milliseconds 500
$f = SpikeJ 'fg'; "Edge: $($f.exe) [$($f.title)] фокус $($f.focus_class) раскладка $($f.layout)"
$a = SpikeJ "activate $DocName"; Start-Sleep -Milliseconds 500
$f = SpikeJ 'fg'; $r0 = SpikeJ 'read'
"Блокнот: $($f.exe) [$($f.title)] фокус $($f.focus_class) раскладка $($f.layout); чтение UIA: $($r0.source), знаков $(([string]$r0.text).Length)"
$DocRead = ([string]$r0.text)
if ($f.focus_class -ne 'RichEditD2DPT' -or $DocRead.Length -lt 100) { throw "Блокнот: фокус не в поле документа ($($f.focus_class)), текст не читается" }

# Один вход по Alt+Tab. $target: 'notepad' | 'edge'; $start — раскладка, включённая в Проводнике перед входом.
function Enter-AltTab([string]$part, [string]$target, [string]$start, [string]$expLetter, [string]$expLay, [int]$rep) {
  $win = if ($target -eq 'notepad') { $DocName } else { 'LS-Spike Chat' }
  $null = SpikeJ "activate $win"; Start-Sleep -Milliseconds 1200     # чтобы Alt+Tab из Проводника вёл в это окно
  $tgt0 = SpikeJ 'fg'
  $null = SpikeJ "activate $ExplWin"; Start-Sleep -Milliseconds 500
  $presses = Set-Layout $start
  $before = SpikeJ 'fg'
  $dgPrep = Diag-New
  $sw = [Diagnostics.Stopwatch]::StartNew()
  Key-AltTab; $t1 = $sw.ElapsedMilliseconds
  Start-Sleep -Milliseconds $WaitMs; $t2 = $sw.ElapsedMilliseconds
  Key-S
  Start-Sleep -Milliseconds 1500
  $after = SpikeJ 'fg'
  if ($target -eq 'notepad') {
    $txt = [string](SpikeJ 'read').text
    # буква вставлена у каретки: ищем знак, которого нет в исходном тексте на этом месте
    $got = ''; if ($txt.Length -eq $DocRead.Length + 1) { for ($i = 0; $i -lt $txt.Length; $i++) { if ($i -ge $DocRead.Length -or $txt[$i] -ne $DocRead[$i]) { $got = [string]$txt[$i]; break } } } else { $got = "длина текста изменилась на $($txt.Length - $DocRead.Length)" }
  } else { $got = [string](Parse-Title $after.title 'inp') }
  $dg = Diag-New
  $setup = ($before.exe -match 'explorer') -and ($before.layout -eq $start) -and ($after.exe -match $(if ($target -eq 'notepad') { 'notepad' } else { 'msedge' }))
  $ok = $setup -and ($got -ceq $expLetter) -and ($after.layout -eq $expLay)
  Rec ([ordered]@{ step = $part; rep = $rep; app = $(if ($target -eq 'notepad') { 'Блокнот (Notepad)' } else { 'Microsoft Edge' }); field = $(if ($target -eq 'notepad') { "документ $DocName (RichEditD2DPT), четыре русских предложения" } else { 'textarea #inp страницы chat.html, открыт английский чат' })
    target_layout_before = $tgt0.layout; before_exe = $before.exe; before_layout = $before.layout; start_layout = $start; winspace_presses = $presses; alttab_ms = $t1; key_at_ms = $t2; after_exe = $after.exe; after_layout = $after.layout
    expected_letter = $expLetter; observed_letter = $got; expected_layout = $expLay; setup_ok = $setup; ok = $ok
    context_lines_prep = @(Ctx $dgPrep); other_events_prep = @(Others $dgPrep); context_lines = @(Ctx $dg); other_events = @(Others $dg)
    verified_by = $(if ($target -eq 'notepad') { 'ls-spike read (UIA) и ls-spike fg' } else { 'заголовок окна страницы (inp=…) и ls-spike fg' }) })
  "{0} #{1}: цель до [{2}]; Проводник [{3} {4}] (Win+Пробел ×{5}); после [{6} {7}] буква=[{8}] ждали [{9}] {10}{11}; клавиша через {12} мс" -f $part, $rep, $tgt0.layout, $before.exe, $before.layout, $presses, $after.exe, $after.layout, $got, $expLetter, $(if ($ok) { 'OK' } else { 'НЕ СОВПАЛО' }), $(if ($setup) { '' } else { ' (ПОСТАНОВКА НЕ ВЫПОЛНЕНА)' }), $t2
  foreach ($l in (Ctx $dgPrep)) { "    подготовка: $l" }
  "    события: " + ((Others $dg) -join ' ')
  foreach ($l in (Ctx $dg)) { "    $l" }
  Key-Backspace; Start-Sleep -Milliseconds 400      # убрать букву
}

if ('baseline' -in $Parts) {
  '--- без агента (контроль): что делает сама Windows с раскладкой при входе в окно'
  Enter-AltTab 'baseline-notepad' 'notepad' $EN 's' $EN 1
  Enter-AltTab 'baseline-edge' 'edge' $RU 'ы' $RU 1
}

if (@($Parts | ? { $_ -in 'notepad','edge','click' }).Count) { Start-LsAgent }
if ('notepad' -in $Parts) {
  '--- Alt+Tab в Блокнот с русским текстом, в Проводнике EN'
  foreach ($i in 1..$Reps) { Enter-AltTab 'alttab-notepad' 'notepad' $EN 'ы' $RU $i }
}
if ('edge' -in $Parts) {
  '--- Alt+Tab в Edge с английским чатом, в Проводнике RU'
  foreach ($i in 1..$Reps) { Enter-AltTab 'alttab-edge' 'edge' $RU 's' $EN $i }
}
if ('click' -in $Parts) {
  '--- щелчки по чатам в Edge'
  $null = SpikeJ 'activate LS-Spike Chat'; Start-Sleep -Milliseconds 1500
  foreach ($i in 1..$Reps) {
    foreach ($c in @(@{ k = 'ru'; let = 'ы'; lay = $RU }, @{ k = 'en'; let = 's'; lay = $EN })) {
      $before = SpikeJ 'fg'; $null = Diag-New
      $sw = [Diagnostics.Stopwatch]::StartNew()
      Mouse-Click $Rc[$c.k][0] $Rc[$c.k][1]; $t1 = $sw.ElapsedMilliseconds
      Start-Sleep -Milliseconds $WaitMs; $t2 = $sw.ElapsedMilliseconds
      Key-S
      Start-Sleep -Milliseconds 1500
      $after = SpikeJ 'fg'; $got = [string](Parse-Title $after.title 'inp'); $dg = Diag-New
      $ok = ($after.exe -match 'msedge') -and ($got -ceq $c.let) -and ($after.layout -eq $c.lay)
      Rec ([ordered]@{ step = 'chat-click'; rep = $i; chat = $c.k; app = 'Microsoft Edge'; field = "textarea #inp страницы chat.html после щелчка по чату $($c.k)"
        before_exe = $before.exe; before_layout = $before.layout; click_ms = $t1; key_at_ms = $t2; after_exe = $after.exe; after_layout = $after.layout
        expected_letter = $c.let; observed_letter = $got; expected_layout = $c.lay; ok = $ok; context_lines = @(Ctx $dg); other_events = @(Others $dg)
        verified_by = 'заголовок окна страницы (inp=…) и ls-spike fg' })
      "chat-click #{0} {1}: до [{2} {3}] после [{4} {5}] буква=[{6}] ждали [{7}] {8}; клавиша через {9} мс" -f $i, $c.k, $before.exe, $before.layout, $after.exe, $after.layout, $got, $c.let, $(if ($ok) { 'OK' } else { 'НЕ СОВПАЛО' }), $t2
      "    события: " + ((Others $dg) -join ' ')
      foreach ($l in (Ctx $dg)) { "    $l" }
    }
  }
}
Start-Sleep 1
if ($script:AgentOn) { '--- остаток журнала'; foreach ($l in (Ctx (Diag-New))) { "    $l" } }
Stop-LsAgent
'агент остановлен; ВМ оставлена включённой'
