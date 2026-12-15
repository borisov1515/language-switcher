# Отчёт прогона chat-vm.ps1 (функция 2 «язык до первой буквы»): сводка по частям, журнал агента, сбои.
#   chat-vm-report.ps1 [-Tag run1] [-Date 2026-12-09] [-PauseMs 400] [-AllRuns] [-Out <файл>]   -> spikes/results/<дата>-chat-vm.md
#   chat-vm-report.ps1 -Tag run1 -SummaryOnly   -> только сводка: в стандартный вывод и в spikes/results/chat-vm/<Tag>-summary.md
# Читает spikes/results/chat-vm/<Tag>-<часть>.jsonl. Если часть запускали несколько раз, для каждой программы берётся
# последний прогон (поле run); -AllRuns берёт все записи. -PauseMs — пауза, по которой считаются ворота FR-14.
# ЧЕРНОВИК: написан без запуска, вместе со стендом; при первом прогоне сверить таблицы с сырыми записями.
param([string]$Tag = 'run1', [string]$Date = (Get-Date -Format 'yyyy-MM-dd'), [int]$PauseMs = 400, [switch]$AllRuns, [switch]$SummaryOnly, [string]$Out = '')
$ErrorActionPreference = 'Stop'
$Root = (Resolve-Path "$PSScriptRoot\..\..").Path
$Dir = Join-Path $Root 'spikes\results\chat-vm'
$Utf8 = New-Object Text.UTF8Encoding($false)
$Lang = @{ '04090409'='EN'; '04190419'='RU'; '04220422'='UK' }

# Записи части; по умолчанию — последний прогон для каждой программы (для load — для каждой программы и фазы)
function Load([string]$part) {
  $f = Join-Path $Dir "$Tag-$part.jsonl"
  if (-not (Test-Path $f)) { return @() }
  $all = @(Get-Content $f -Encoding UTF8 | ? { $_.Trim() } | % { $_ | ConvertFrom-Json })
  if ($AllRuns) { return $all }
  $res = @()
  foreach ($g in ($all | Group-Object { "$($_.app)|$($_.phase)" })) {
    $last = ($g.Group | % { [string]$_.run } | Sort-Object | Select-Object -Last 1)
    $res += @($g.Group | ? { [string]$_.run -eq $last })
  }
  $res
}
function Valid($recs) { @($recs | ? { $_.valid }) }
function Passed($recs) { @($recs | ? { $_.valid -and $_.ok }) }
# Внимание (Windows PowerShell 5.1): у одиночного объекта из JSON нет .Count, поэтому результаты Valid и Passed считаются только через @(…).Count
function Ratio($recs) { "$(@(Passed $recs).Count) из $(@(Valid $recs).Count)" }
function Ctx($recs) { @($recs | % { $_.context } | ? { $_ }) }
function Whys($recs) { $w = ((Ctx $recs) | Group-Object why | Sort-Object Count -Descending | % { "$($_.Name) $($_.Count)" }) -join ', '; if ($w) { $w } else { '—' } }
function Median($xs) {
  $a = @($xs | Sort-Object); if (-not $a.Count) { return $null }
  $m = [int][math]::Floor($a.Count / 2)
  if ($a.Count % 2) { $a[$m] } else { [int][math]::Round(($a[$m - 1] + $a[$m]) / 2) }
}
function MedMax($xs) { $a = @($xs); if (-not $a.Count) { '—' } else { "$(Median $a) / $(($a | Measure-Object -Maximum).Maximum)" } }
function LayoutName($k) { $n = $Lang[[string]$k]; if ($n) { $n } else { [string]$k } }
function Verdict($ok) { if ($null -eq $ok) { 'нет данных' } elseif ($ok) { 'пройдены' } else { '**НЕ пройдены**' } }
# Времена чтения в сводке — по всем записям журнала со status=read: ms (чтение целиком) и screen_ms (распознавание с экрана).
# Решения why=switch: wait_ms (от запроса чтения до решения, со сменой раскладки), ms (само чтение) и оценка времени от
# действия человека: пауза агента перед чтением (--chat-enter, по умолчанию 50 мс, после входа в окно; --chat-recheck,
# по умолчанию 250 мс, после щелчка) + wait_ms. Оценка снизу: повторные чтения (через 300 и 600 мс) в неё не входят.
function Decisions($recs) {
  foreach ($x in $recs) {
    $enter = 50; $recheck = 250
    if ([string]$x.agent_args -match '--chat-enter (\d+)') { $enter = [int]$Matches[1] }
    if ([string]$x.agent_args -match '--chat-recheck (\d+)') { $recheck = [int]$Matches[1] }
    foreach ($c in @($x.context)) {
      if (-not $c -or $c.why -ne 'switch') { continue }
      $lead = if ($c.cause -eq 'recheck') { $recheck } else { $enter }
      [pscustomobject]@{ total = $lead + [int]$c.wait_ms; wait = [int]$c.wait_ms; ms = [int]$c.ms; src = [string]$c.src; limit = $(if ($c.src -eq 'screen') { 600 } else { 300 }) }
    }
  }
}

$chats = @(Load 'chats'); $imm = @(Load 'immediate'); $wins = @(Load 'windows'); $man = @(Load 'manual')
$pw = @(Load 'password'); $ed = @(Load 'editor'); $load = @(Load 'load')
# Части, добавленные после первого прогона: страницы чата с текстом только на экране (те же записи, что у chats),
# controls (элементы, в которые не набирают), memory (память чата главнее чтения) и word (функция 1, коротко)
$like = [ordered]@{ canvas = @(Load 'canvas'); listbox = @(Load 'listbox'); tall = @(Load 'tall'); hidden = @(Load 'hidden') }
$ctl = @(Load 'controls'); $mem = @(Load 'memory'); $word = @(Load 'word')
$tested = @($chats + $imm + $wins + $man + $pw + $ed + $ctl + $mem + $word); foreach ($k in $like.Keys) { $tested += @($like[$k]) }
if (-not ($tested.Count + $load.Count)) { throw "нет записей с меткой $Tag в $Dir" }

# --- ворота
# chats (FR-14, FR-15): пауза -PauseMs, без холодных запусков: по каждому переходу в каждой программе не меньше 9 из 10
$main = @($chats | ? { -not $_.cold -and [int]$_.pause_ms -eq $PauseMs })
$gChats = $null; $chatWorst = @()
if (@(Valid $main).Count) {
  $gChats = $true
  foreach ($g in ((Valid $main) | Group-Object { "$($_.app), $($_.from_chat)→$($_.to_chat)" })) {
    $p = @($g.Group | ? { $_.ok }).Count
    if ($p * 10 -lt $g.Count * 9) { $gChats = $false; $chatWorst += "$($g.Name): $p из $($g.Count)" }
  }
}
# immediate (FR-16): ни одного слова со знаками из разных раскладок
$immMixed = @((Valid $imm) | ? { $_.word_kind -eq 'mixed' }).Count; $immDamaged = @((Valid $imm) | ? { $_.word_kind -eq 'damaged' }).Count
$gImm = $null; if (@(Valid $imm).Count) { $gImm = ($immMixed -eq 0) }
# windows: та же мера, что у FR-14, — не меньше 9 из 10 на каждое окно
$gWins = $null; $winWorst = @()
if (@(Valid $wins).Count) {
  $gWins = $true
  foreach ($g in ((Valid $wins) | Group-Object window)) { $p = @($g.Group | ? { $_.ok }).Count; if ($p * 10 -lt $g.Count * 9) { $gWins = $false; $winWorst += "$($g.Name): $p из $($g.Count)" } }
}
# manual (FR-17) и password (FR-08): без единого сбоя
$gMan = $null; if (@(Valid $man).Count) { $gMan = (@(Passed $man).Count -eq @(Valid $man).Count) }
$gPw = $null; if (@(Valid $pw).Count) { $gPw = (@(Passed $pw).Count -eq @(Valid $pw).Count) }
# controls и memory (ADR-039): без единого сбоя
$gCtl = $null; if (@(Valid $ctl).Count) { $gCtl = (@(Passed $ctl).Count -eq @(Valid $ctl).Count) }
$gMem = $null; if (@(Valid $mem).Count) { $gMem = (@(Passed $mem).Count -eq @(Valid $mem).Count) }
$edSkipped = @($ed | ? { $_.skipped }).Count -gt 0
$edRun = @($ed | ? { -not $_.skipped })

# --- сводка
$sum = @()
$sum += "### Итог по частям (метка $Tag)"; $sum += ''
$sum += '| Часть | Требование | Ворота | Прошло | Недействительных попыток | Итог |'
$sum += '|---|---|---|---|---|---|'
if ($chats.Count) {
  $sum += "| chats, пауза $PauseMs мс | FR-14, FR-15 | первая буква верна не меньше чем в 9 из 10 по каждому переходу | $(Ratio $main) | $($main.Count - @(Valid $main).Count) | $(Verdict $gChats)$(if ($chatWorst.Count) { ' (' + ($chatWorst -join '; ') + ')' }) |"
  foreach ($g in ($chats | ? { -not $_.cold -and [int]$_.pause_ms -ne $PauseMs } | Group-Object { [int]$_.pause_ms } | Sort-Object { [int]$_.Name })) { $sum += "| chats, пауза $($g.Name) мс | справочно | — | $(Ratio $g.Group) | $($g.Count - @(Valid $g.Group).Count) | — |" }
  $cold = @($chats | ? { $_.cold })
  if ($cold.Count) { $sum += "| chats, первая попытка после запуска браузера | справочно (холодный запуск) | — | $(Ratio $cold) | $($cold.Count - @(Valid $cold).Count) | — |" }
}
if ($imm.Count) { $sum += "| immediate | FR-16 | ни одного слова в смеси раскладок | $(Ratio $imm); смесь $immMixed, повреждено $immDamaged | $($imm.Count - @(Valid $imm).Count) | $(Verdict $gImm) |" }
if ($wins.Count) { $sum += "| windows | FR-14 для окон (жалоба владельца) | не меньше 9 из 10 на каждое окно | $(Ratio $wins) | $($wins.Count - @(Valid $wins).Count) | $(Verdict $gWins)$(if ($winWorst.Count) { ' (' + ($winWorst -join '; ') + ')' }) |" }
if ($man.Count) { $sum += "| manual | FR-17 | все шаги без сбоев | $(Ratio $man) | $($man.Count - @(Valid $man).Count) | $(Verdict $gMan) |" }
if ($mem.Count) {
  $memBack = @($mem | ? { $_.step -in 'back', 'window' })
  $sum += "| memory | ADR-039, память чата главнее чтения | все шаги без сбоев | $(Ratio $mem); возврат после трёх слов $(Ratio @($memBack | ? { [int]$_.words -ge 3 })), контроль с двумя словами $(Ratio @($memBack | ? { [int]$_.words -lt 3 })) | $($mem.Count - @(Valid $mem).Count) | $(Verdict $gMem) |"
}
if ($ctl.Count) { $sum += "| controls | ADR-039, элементы, в которые не набирают | все попытки без сбоев | $(Ratio $ctl) | $($ctl.Count - @(Valid $ctl).Count) | $(Verdict $gCtl) |" }
foreach ($k in $like.Keys) {
  $recs = @($like[$k]); if (-not $recs.Count) { continue }
  $warm = @($recs | ? { -not $_.cold -and [int]$_.pause_ms -eq $PauseMs }); $rest = @($recs | ? { $_.cold -or [int]$_.pause_ms -ne $PauseMs })
  $sum += "| $k, пауза $PauseMs мс | FR-14 (страница стенда $k) | справочно | $(Ratio $warm)$(if ($rest.Count) { "; холодные запуски и другие паузы $(Ratio $rest)" }) | $($recs.Count - @(Valid $recs).Count) | — |"
}
if ($word.Count) { $sum += "| word | функция 1, коротко | справочно | $(Ratio $word) | $($word.Count - @(Valid $word).Count) | — |" }
if ($pw.Count) { $sum += "| password | FR-08 | раскладка не меняется, причина password, чтений нет | $(Ratio $pw) | $($pw.Count - @(Valid $pw).Count) | $(Verdict $gPw) |" }
if ($edSkipped -and -not $edRun.Count) { $sum += '| editor | распознавание с экрана (ADR-011) | — | skipped: no recognizer | — | не проверялось |' }
elseif ($edRun.Count) { $sum += "| editor | распознавание с экрана (ADR-011) | справочно; ждём src=screen | $(Ratio $edRun); src=screen в $(@($edRun | ? { $_.src_screen }).Count) из $($edRun.Count) | $($edRun.Count - @(Valid $edRun).Count) | — |" }
$sum += ''
$sum += '### Журнал агента: решения функции 2 за время попыток'; $sum += ''
$sum += '| Часть | Причины (why) | Чтений (status=read) | Чтение ms, медиана / максимум | Из них с экрана: число; screen_ms, медиана / максимум | switch: wait_ms, медиана / максимум | От действия до решения (оценка), медиана / максимум | Дольше нормы NFR-03 (300 мс, с экрана 600 мс) |'
$sum += '|---|---|---|---|---|---|---|---|'
foreach ($pair in @(@('chats', $chats), @('canvas', $like['canvas']), @('listbox', $like['listbox']), @('tall', $like['tall']), @('hidden', $like['hidden']), @('controls', $ctl), @('immediate', $imm), @('windows', $wins), @('manual', $man), @('memory', $mem), @('password', $pw), @('editor', $edRun))) {
  $recs = @($pair[1]); if (-not $recs.Count) { continue }
  $dc = @(Decisions (Valid $recs))
  $over = @($dc | ? { $_.total -gt $_.limit }).Count
  $rd = @((Ctx (Valid $recs)) | ? { $_.status -eq 'read' })
  $scr = @($rd | ? { [int]$_.screen_ms -gt 0 } | % { [int]$_.screen_ms })
  $sum += "| $($pair[0]) | $(Whys (Valid $recs)) | $($rd.Count) | $(MedMax @($rd | % { [int]$_.ms })) | $($scr.Count); $(MedMax $scr) | $(MedMax @($dc | % { $_.wait })) | $(MedMax @($dc | % { $_.total })) | $(if ($dc.Count) { "$over из $($dc.Count)" } else { '—' }) |"
}
$sum += ''
$sum += 'Чтение ms — время одного чтения целиком (дерево элементов и, если понадобилось, распознавание с экрана), по всем записям журнала со status=read; screen_ms — доля распознавания с экрана в этом чтении. Для сравнения, на машине сборки: чтение дерева 21–27 мс, первое распознавание с экрана 280 мс.'
$sum += ''

if ($SummaryOnly) {
  $sum
  [IO.File]::WriteAllText((Join-Path $Dir "$Tag-summary.md"), (($sum -join "`n") + "`n"), $Utf8)
  return
}

# --- полный отчёт
$rep = @()
$any = @($tested + $load)
$commits = @($any | % { [string]$_.commit } | ? { $_ } | Select-Object -Unique)
$shas = @($any | % { [string]$_.agent_sha256 } | ? { $_ } | Select-Object -Unique)
$agentArgs = @($tested | % { [string]$_.agent_args } | ? { $_ } | Select-Object -Unique)
$modes = @($any | % { [string]$_.layout_mode } | ? { $_ } | Select-Object -Unique)
$days = @($any | % { if ($_.at -is [datetime]) { $_.at.ToString('yyyy-MM-dd') } else { ([string]$_.at).Substring(0, 10) } } | Sort-Object -Unique)
$rep += "# Функция 2 «язык до первой буквы»: прогон в ВМ LS-Test (метка $Tag)"; $rep += ''
$rep += "Дата прогона: $($days -join ', '). Сборка: коммит $(($commits | % { '`' + $_ + '`' }) -join ', ')."
$rep += "``ls-agent.exe`` sha256 $(($shas | % { '`' + $_ + '`' }) -join ', '); запуск: $(($agentArgs | % { '`ls-agent ' + $_ + ' --diag-log <файл>`' }) -join ', '), без ``--accept-injected``."
$rep += 'Источник ввода: клавиатура Hyper-V (`Msvm_Keyboard.TypeScancodes`) и мышь Hyper-V (`Msvm_SyntheticMouse`); для гостя это аппаратный ввод.'
$rep += 'Кто подтвердил: автоматически, стендом; чтение независимо от программы. Раскладка — `ls-spike fg` (окно с фокусом); знак пробной клавиши 0x1F (`s` в EN, `ы` в RU, `і` в UK) — заголовок окна страницы `chat.html` (`inp=`, `pw=`, `chat=`) или файл после Ctrl+S (Блокнот, VS Code). Причины решений — журнал диагностики агента (только коды и числа).'
$rep += "Раскладка окон в ВМ: $($modes -join ', ') (global — общая для всех окон; чужая начальная раскладка включалась, пока фокус был в Проводнике). Снимков экрана нет."
$rep += ''
$rep += 'Программы и поля:'; $rep += ''
$rep += '| Программа | Версия | Поле | Части |'; $rep += '|---|---|---|---|'
foreach ($g in ($tested | Group-Object { "$($_.app)|$($_.version)|$($_.field)" })) { $x = $g.Group[0]; $rep += "| $($x.app) | $($x.version) | $($x.field) | $((@($g.Group | % { $_.part } | Select-Object -Unique)) -join ', ') |" }
$rep += ''
$rep += $sum

if ($chats.Count) {
  $rep += '## chats: щелчок по другому чату, пауза, первая буква (FR-14, FR-15)'; $rep += ''
  $rep += 'Интерфейс страницы английский, переписка на языке чата. Начальная раскладка — та, что осталась от прежнего чата.'; $rep += ''
  $rep += '| Программа | Пауза, мс | Переход | Первая буква верна | Недействительных | Причины в журнале |'; $rep += '|---|---|---|---|---|---|'
  foreach ($g in ($chats | ? { -not $_.cold } | Group-Object { "$($_.app)|$([int]$_.pause_ms)|$($_.from_chat)→$($_.to_chat)" } | Sort-Object Name)) {
    $x = $g.Group[0]; $rep += "| $($x.app) | $($x.pause_ms) | $($x.from_chat)→$($x.to_chat) | $(Ratio $g.Group) | $($g.Count - @(Valid $g.Group).Count) | $(Whys (Valid $g.Group)) |"
  }
  $rep += ''
  $cold = @($chats | ? { $_.cold })
  if ($cold.Count) {
    $rep += 'Первая попытка после запуска браузера (агент уже работал; только что запущенный Chromium на первое обращение отдаёт почти пустое дерево элементов):'; $rep += ''
    $rep += '| Программа | Попытка | Чат | Начало | Стало | Знак | Итог | Журнал (причина/источник/язык/wait_ms) |'; $rep += '|---|---|---|---|---|---|---|---|'
    foreach ($x in $cold) { $rep += "| $($x.app) | $($x.id) | $($x.to_chat) | $(LayoutName $x.start_layout) | $(LayoutName $x.observed_layout) | ``$($x.observed_char)`` | $(if (-not $x.valid) { 'недействительна: ' + $x.invalid_why } elseif ($x.ok) { 'верно' } else { '**сбой**' }) | $((@($x.context) | ? { $_ } | % { "$($_.cause)/$($_.why)/$($_.src)/$($_.lang)/$($_.wait_ms)" }) -join ' ') |" }
    $rep += ''
  }
}
if ($imm.Count) {
  $rep += '## immediate: щелчок по чату и сразу слово (FR-16)'; $rep += ''
  $rep += 'Шесть клавиш `ghbdtn` (EN `ghbdtn`, RU и UK `привет`: по этому слову смесь RU и UK не видна) и `ghbdsn` (EN `ghbdsn`, RU `привыт`, UK `привіт`). Вариант — пауза до первой клавиши / между клавишами, мс. Слово должно быть целиком в одной раскладке.'; $rep += ''
  $rep += '| Программа | Вариант | В одной раскладке | Смесь раскладок | Потеря или лишний знак | Недействительных | Слово в раскладке нового чата | Причины в журнале |'; $rep += '|---|---|---|---|---|---|---|---|'
  foreach ($g in ($imm | Group-Object { "$($_.app)|$($_.variant)" })) {
    $x = $g.Group[0]; $v = @(Valid $g.Group)
    $inNew = @($v | ? { $_.word_kind -eq 'single' -and ("|$($_.word_layouts)|" -like "*|$($_.expected_lang)|*") }).Count
    $rep += "| $($x.app) | $($x.variant) | $(@($v | ? { $_.word_kind -eq 'single' }).Count) из $($v.Count) | $(@($v | ? { $_.word_kind -eq 'mixed' }).Count) | $(@($v | ? { $_.word_kind -eq 'damaged' }).Count) | $($g.Count - $v.Count) | $inNew | $(Whys $v) |"
  }
  $rep += ''
}
if ($wins.Count) {
  $rep += '## windows: переход в другое окно (Alt+Tab), пауза, первая буква'; $rep += ''
  $rep += 'Перед входом в окно включалась чужая раскладка (пока фокус в Проводнике); ожидается раскладка языка текста в окне.'; $rep += ''
  $rep += '| Окно | Программа | Поле | Язык текста | Первая буква верна | Недействительных | Источник языка (src) в решениях switch | Причины в журнале |'; $rep += '|---|---|---|---|---|---|---|---|'
  foreach ($g in ($wins | Group-Object window)) {
    $x = $g.Group[0]; $v = @(Valid $g.Group)
    $src = ((Ctx $v) | ? { $_.why -eq 'switch' } | Group-Object src | % { "$($_.Name) $($_.Count)" }) -join ', '
    $rep += "| $($x.window) | $($x.app) | $($x.field) | $($x.expected_lang) | $(Ratio $g.Group) | $($g.Count - $v.Count) | $src | $(Whys $v) |"
  }
  $rep += ''
}
if ($man.Count) {
  $rep += '## manual: раскладка, выбранная человеком (FR-17)'; $rep += ''
  $rep += 'Шаги: hand — в русском чате раскладка сменена горячей клавишей и набрано слово; same_click — щелчок в том же чате; return — уход в другое окно (там включена третья раскладка) и возврат; other_chat — открыт другой чат (ждём язык его переписки).'; $rep += ''
  $rep += '| Программа | Шаг | Верно | Недействительных | Причины в журнале |'; $rep += '|---|---|---|---|---|'
  foreach ($g in ($man | Group-Object { "$($_.app)|$($_.step)" })) { $x = $g.Group[0]; $rep += "| $($x.app) | $($x.step) | $(Ratio $g.Group) | $($g.Count - @(Valid $g.Group).Count) | $(Whys (Valid $g.Group)) |" }
  $hk = @($man | % { [string]$_.hotkey } | ? { $_ } | Select-Object -Unique)
  $rep += ''; $rep += "Горячая клавиша смены раскладки в ВМ: $($hk -join ', ')."; $rep += ''
}
if ($pw.Count) {
  $rep += '## password: поле пароля под перепиской (FR-08)'; $rep += ''
  $rep += '| Программа | Раскладка не изменилась, причина password, чтений нет | Недействительных | Записей с причиной password | Попыток с чтением текста | Причины в журнале |'; $rep += '|---|---|---|---|---|---|'
  foreach ($g in ($pw | Group-Object app)) { $v = @(Valid $g.Group); $rep += "| $($g.Name) | $(Ratio $g.Group) | $($g.Count - $v.Count) | $(@($v | ? { $_.journal_password }).Count) из $($v.Count) | $(@($v | ? { [int]$_.journal_reads -gt 0 }).Count) | $(Whys $v) |" }
  $rep += ''
}
if ($ed.Count) {
  $rep += '## editor: VS Code без текста в UI Automation, язык с экрана'; $rep += ''
  if ($edSkipped -and -not $edRun.Count) { $rep += "skipped: no recognizer — в ВМ нет распознавателя с кириллицей (установлены: $((@($ed[0].recognizers)) -join ', ')). Часть не проверялась." }
  else {
    $dc = @(Decisions (Valid $edRun)); $scr = @((Ctx (Valid $edRun)) | ? { $_.why -eq 'switch' -and [int]$_.screen_ms -gt 0 } | % { [int]$_.screen_ms })
    $rep += "Первая буква верна: $(Ratio $edRun); решение с источником screen в $(@($edRun | ? { $_.src_screen }).Count) из $($edRun.Count) попыток; распознавание screen_ms, медиана / максимум: $(MedMax $scr); от входа до решения (оценка): $(MedMax @($dc | % { $_.total })) мс. Причины в журнале: $(Whys (Valid $edRun)). Распознаватели в ВМ: $((@($edRun[0].recognizers)) -join ', ')."
  }
  $rep += ''
}
if ($load.Count) {
  $rep += '## load: цена чтения дерева элементов (NFR-04, справочно)'; $rep += ''
  $rep += '| Программа | Фаза | Агент | Щелчков | Секунд | Процессор браузера, с | Процессор агента, с | Агент, % одного ядра |'; $rep += '|---|---|---|---|---|---|---|---|'
  foreach ($x in $load) { $share = if ([double]$x.seconds -gt 0) { [math]::Round(100 * [double]$x.agent_cpu_s / [double]$x.seconds, 2) } else { 0 }; $rep += "| $($x.app) | $($x.phase) | $($x.agent) | $($x.clicks) | $($x.seconds) | $($x.browser_cpu_s) | $($x.agent_cpu_s) | $share |" }
  $rep += ''; $rep += 'Фазы: no_agent — щелчки по чатам без агента в только что запущенном браузере; agent — те же щелчки с агентом; idle — 30 с без ввода; chats — вся серия части chats.'; $rep += ''
}

# --- сбои и недействительные попытки
# Справочные серии chats (пауза не -PauseMs) в таблицу не идут: их десятки одинаковых строк, и они вытесняли остальные
# сбои за предел в 60 строк. Они считаются отдельной строкой под таблицей.
$infoFails = @($chats | ? { $_.valid -and -not $_.ok -and -not $_.cold -and [int]$_.pause_ms -ne $PauseMs })
$fails = @($tested | ? { $_.valid -and -not $_.ok -and -not ($_.part -eq 'chats' -and -not $_.cold -and [int]$_.pause_ms -ne $PauseMs) })
$rep += "## Сбои ($($fails.Count); справочные серии chats отдельно: $($infoFails.Count))"; $rep += ''
if ($fails.Count) {
  $rep += '| Часть | Попытка | Программа | Начало | Ждали | Стало (fg) | Знак или текст | Журнал (причина/источник/язык/wait_ms/kind/trace/err) |'; $rep += '|---|---|---|---|---|---|---|---|'
  foreach ($x in ($fails | Select-Object -First 60)) {
    $seen = if ($null -ne $x.observed_text) { "$($x.observed_text) ($($x.word_kind))" } else { [string]$x.observed_char }
    $rep += "| $($x.part) | $($x.id) | $($x.app) | $(LayoutName $x.start_layout) | $(LayoutName $x.expected_layout) | $(LayoutName $x.observed_layout) | ``$seen`` | $((@($x.context) | ? { $_ } | % { "$($_.cause)/$($_.why)/$($_.src)/$($_.lang)/$($_.wait_ms)/k$($_.kind)/t$($_.trace)/e$($_.err)" }) -join ' ') |"
  }
  if ($fails.Count -gt 60) { $rep += ''; $rep += "Показаны первые 60 из $($fails.Count); остальные — в файлах записей." }
} else { $rep += 'Сбоев нет.' }
$rep += ''
foreach ($g in ($infoFails | Group-Object { "$($_.app), пауза $([int]$_.pause_ms) мс" })) {
  $noLine = @($g.Group | ? { -not @($_.context | ? { $_ }).Count }).Count
  $rep += "- chats, справочно — $($g.Name): первая буква в прежней раскладке в $($g.Count) попытках; без единой записи ev=context за попытку — $noLine; причины в остальных: $(Whys $g.Group)."
}
if ($infoFails.Count) { $rep += '' }
$inv = @($tested | ? { -not $_.valid -and -not $_.skipped })
if ($inv.Count) {
  $rep += "## Недействительные попытки ($($inv.Count))"; $rep += ''
  $rep += 'Это сбои стенда, а не программы; в итог они не входят.'; $rep += ''
  foreach ($g in ($inv | Group-Object { "$($_.part): $($_.invalid_why)" })) { $rep += "- $($g.Name) — $($g.Count)" }
  $rep += ''
}
$rep += '## Файлы'; $rep += ''
$rep += "``spikes/results/chat-vm/``: ``$Tag-<часть>.jsonl`` (строка на попытку, с записями журнала за попытку), ``diag-$Tag-<часть>.jsonl`` (журнал агента целиком), ``$Tag-summary.md``. Стенд: ``spikes/scripts/chat-vm.ps1``, отчёт: ``spikes/scripts/chat-vm-report.ps1``, страница: ``spikes/pages/chat.html?stand=…``."

if (-not $Out) { $Out = Join-Path $Root "spikes\results\$Date-chat-vm.md" }
[IO.File]::WriteAllText($Out, (($rep -join "`n") + "`n"), $Utf8)
"отчёт: $Out"
