# Стенд функции 2 «язык до первой буквы» (FR-14..FR-17, FR-08, NFR-03, NFR-04; ADR-039) в ВМ LS-Test.
# ЧЕРНОВИК: написан без запуска (в среде автора нет PowerShell и Hyper-V). Что проверить при первом прогоне —
# в конце этого заголовка, пункты «Проверить».
#
#   chat-vm.ps1 -Parts chats,canvas,listbox,tall,hidden,controls,immediate,windows,manual,memory,password,editor,load,word [-Browsers edge,chrome[,firefox]] [-Reps 10]
#               [-Tag run1] [-PauseMs 400] [-InfoPauses 200,800] [-Cycle ru,uk,en] [-ColdStarts 3]
#               [-ImmVariants 0/0,0/30,0/60,0/120,250/60,300/60] [-WinSet nru,ven,buk] [-Hotkey auto|altshift|winspace]
#               [-EditorPauseMs 800] [-LoadClicks 30] [-Seed 20261209] [-ExtraAgentArgs '--chat-recheck 200']
#               [-AgentCommit <хеш>] [-CopyAgent <путь к ls-agent.exe на хосте>] [-Restore] [-Finish] [-Snapshot m3-pre]
# Файлы: spikes/results/chat-vm/<Tag>-<часть>.jsonl (строка на попытку), diag-<Tag>-<часть>[-<браузер>].jsonl (журнал
# агента целиком: в нём только коды и числа), <Tag>-summary.md (сводка; её и отчёт делает chat-vm-report.ps1).
#
# Ввод — только «аппаратный» для гостя: клавиатура Hyper-V (Msvm_Keyboard.TypeScancodes) и мышь Hyper-V
# (Msvm_SyntheticMouse). Агент: C:\ls\ls-agent.exe --chat --diag-log <файл>, без --accept-injected.
# Другие ключи агента передаются через -ExtraAgentArgs: --chat-no-screen (без распознавания с экрана), --chat-enter <мс>
# и --chat-recheck <мс> (паузы перед чтением после входа в окно и после щелчка; по умолчанию 50 и 250).
# Снимков экрана стенд не делает. В записи идут только собственные тестовые тексты стенда.
#
# Раскладка подтверждается независимо от агента двумя способами:
#   1) ls-spike fg — раскладка окна с фокусом;
#   2) пробная клавиша со скан-кодом 0x1F («S»): s в EN, ы в RU, і в UK (таблица — crates/core/src/layouts.rs).
#      Знак читается из заголовка окна страницы (inp=…, pw=…) или из файла после Ctrl+S (Блокнот, VS Code).
#
# Чужая начальная раскладка. Старые стенды (Set-StartLayout в m3-vm.ps1 и accuracy-vm.ps1) меняли раскладку в самом
# окне и затем уводили и возвращали фокус. Для функции 2 так нельзя по двум причинам: смену раскладки в окне агент
# считает ручным выбором человека и при возврате в тот же чат вернёт именно её (FR-17, причина manual), а возврат
# фокуса сам является входом в окно, то есть тем действием, которое проверяется. Поэтому:
#   * чужая раскладка включается, пока фокус в постороннем окне (Проводник с папкой C:\ls\pages): ls-spike switch там;
#   * в проверяемое окно фокус переносит само проверяемое действие — настоящий Alt+Tab с клавиатуры Hyper-V
#     (перед этим стенд активирует проверяемое окно и затем Проводник, чтобы Alt+Tab вернул именно его);
#   * это работает, когда раскладка в Windows общая для всех окон (так по умолчанию и так считает программа).
#     Стенд проверяет это в начале каждой части при остановленном агенте (Detect-LayoutMode) и пишет в каждую запись
#     layout_mode. Если раскладка у каждого окна своя (per_window), включается запасной путь: агент останавливается,
#     раскладка меняется в самом окне, фокус уходит в Проводник, агент запускается заново (память о ручном выборе
#     пуста). Запасной путь медленный и на практике не проверялся.
#   * в частях со щелчками по чатам (chats, immediate) начальная раскладка — та, что осталась от прежнего чата (так и
#     в жизни: человек писал в одном чате и щёлкнул другой). Перед щелчком стенд читает её через fg; если она совпала
#     с ожидаемой для нового чата (прошлая попытка не удалась), стенд уводит фокус в Проводник, включает там раскладку
#     текущего чата и возвращается (start_fixed=true). Если и после этого совпадает — попытка недействительна.
#
# Холодный запуск Chromium. Только что запущенный браузер на первое обращение UI Automation отдаёт почти пустое
# дерево (опыты S4, B5). Стенд поэтому сам к UI Automation не обращается вовсе (ни sel, ни read, ни context: старые
# стенды «прогревали» ими браузер) и первую попытку после каждого запуска браузера пишет с пометкой cold=true.
#
# Координаты щелчков. Страница chat.html в режиме стенда (?stand=…) после щелчка в области сообщений пишет в заголовок
# geo=…: координаты этого щелчка и центров кнопок в своих единицах. Стенд делает два таких щелчка в известных точках
# мыши Hyper-V и по ним пересчитывает координаты кнопок (масштаб и сдвиг), ничего не зная о рамке браузера и масштабе
# экрана. Попал ли щелчок в нужную кнопку, видно по chat=… в заголовке; промах — недействительная попытка и новая калибровка.
#
# Проверить при первом прогоне (всё это написано по коду и отчётам, а не по опыту):
#   1. Калибровка: точки $CalSets попадают в область сообщений (экран гостя 1024x768, окно браузера развёрнуто).
#   2. Общая раскладка: layout_mode=global в записях. Иначе пойдёт запасной путь.
#   3. Горячая клавиша смены раскладки в ВМ (часть manual): стенд пробует Alt+Shift, затем Win+Space.
#   4. Заголовки окон: «f2-ru.txt», «f2-code-en.txt» (Блокнот и VS Code показывают имя файла), Проводник — «pages».
#   5. Блокнот открывает второй файл вкладкой, а не окном: набор окон nen рядом с nru может не сработать (стенд скажет).
#   6. Распознаватель с кириллицей в ВМ (часть editor): если его нет, часть пишет skipped и не считается сбоем.
#   7. Восстановление снимка и выключение ВМ (-Restore, -Finish): в репозитории такого кода раньше не было, прежние
#      прогоны делали это руками; здесь те же действия через tools\vm\checkpoint.ps1 и Stop-VM -TurnOff.
param([string[]]$Parts = @('chats'), [string[]]$Browsers = @('edge','chrome'), [int]$Reps = 10, [string]$Tag = 'run1',
  [int]$PauseMs = 400, [int[]]$InfoPauses = @(200, 800), [string[]]$Cycle = @('ru','uk','en'), [int]$ColdStarts = 3,
  [string[]]$ImmVariants = @('0/0','0/30','0/60','0/120','250/60','300/60'), [string[]]$WinSet = @('nru','ven','buk'),
  [string]$Hotkey = 'auto', [int]$EditorPauseMs = 800, [int]$LoadClicks = 30, [int]$Seed = 20261209,
  [string]$ExtraAgentArgs = '', [string]$AgentCommit = '', [string]$CopyAgent = '',
  [switch]$Restore, [switch]$Finish, [string]$Snapshot = 'm3-pre', [switch]$CloseVscToast, [switch]$VscExplorer,
  [string]$App = '', [string]$CopyApp = '', [int]$WordReps = 3)
$ErrorActionPreference = 'Stop'

# --- снимок ВМ перед прогоном (по желанию): как в прежних прогонах, tools\vm\checkpoint.ps1 -Restore m3-pre
if ($Restore) {
  $env:LS_VM_ROOT = 'C:\Projects\Language Switcher\vm-data'   # то же значение, что в c-lib.ps1
  & "$PSScriptRoot\..\..\tools\vm\checkpoint.ps1" -Restore $Snapshot
  . "$PSScriptRoot\..\..\tools\vm\common.ps1"
  $ready = $false; $t0 = Get-Date
  while (-not $ready -and ((Get-Date) - $t0).TotalSeconds -lt 300) {
    try { $ready = [bool](Invoke-Command -VMName $VmName -Credential (Get-GuestCredential) -ErrorAction Stop -ScriptBlock { [bool](Get-Process explorer -ErrorAction SilentlyContinue) }) } catch { $ready = $false }
    if (-not $ready) { Start-Sleep 5 }
  }
  if (-not $ready) { throw "стенд: ВМ после восстановления снимка $Snapshot не ответила за 300 с (нет сессии пользователя)" }
  Start-Sleep 10
}

# Общие функции прежних стендов: постоянное соединение (Sess, G), помощник в сессии пользователя (Start-Helper, Ui),
# журнал агента приращениями (Diag-New, Diag-Code), Stop-LsAgent, Start-LsAgent, FileText, Ensure-Other; из c-lib.ps1 и
# m2-lib.ps1 — Send-Scan, Scan-Of, Type-Keys, Key-*, Stop-Procs, Start-Browser, Parse-Title, раскладки $EN $RU $UK.
# Внимание: имена переменных PowerShell не различают регистр, а эти файлы заводят $Apps, $Sets, $Max, $From, $Suffix,
# $Repeat, $Commit, $Klid, $Edge, $Chrome, $EN, $RU, $UK, $Repo, $S (соединение) и другие: здесь их не переопределять.
. "$PSScriptRoot\accuracy-vm.ps1" -NoRun -Tag $Tag -AgentCommit $AgentCommit -NoShots

$ResChat = Join-Path $ResDir 'chat-vm'
New-Item -ItemType Directory -Force $ResChat | Out-Null
$RunId = Get-Date -Format 'yyyyMMdd-HHmmss'
$InputSrc = 'Hyper-V Msvm_Keyboard.TypeScancodes / Msvm_SyntheticMouse'
$ChatUrl = 'file:///C:/ls/pages/chat.html'
$BrowserWin = 'LS-Spike'          # одно слово: ls-spike activate берёт только первое слово аргумента
$OutsideWin = '"pages - File"'    # окно Проводника с папкой C:\ls\pages («pages - File Explorer»). Просто «pages» нельзя:
                                  # так же находится окно браузера «Restore pages» (появляется после принудительного закрытия),
                                  # и «Проводником» становится оно (первый прогон chat-smoke.ps1). Кавычки нужны из-за пробелов.
# Ensure-Other из accuracy-vm.ps1 ищет окно по слову «pages»; здесь — по тому же заголовку, что и весь стенд.
function Ensure-Other { $t = (Ui @("activate $OutsideWin"))[0]; if (-not $t.ok) { & "$VmDir\guest-ui.ps1" -Exe explorer.exe -Arguments 'C:\ls\pages'; Start-Sleep 4; if (-not (Ui @("activate $OutsideWin"))[0].ok) { throw 'стенд: окно Проводника с папкой C:\ls\pages не найдено' } } }
# Ключи браузера: окно развёрнуто; без окна «Restore pages» (браузеры стенд закрывает принудительно).
$BrowserArgs = @('--start-maximized', '--hide-crash-restore-bubble')
$Confirmed = 'автоматически, стендом; чтение независимо от программы'
$LangOf = @{}; foreach ($l in 'en','ru','uk') { $LangOf[[string]$Klid[$l]] = $l }
$AppName = @{ edge='Microsoft Edge'; chrome='Google Chrome'; firefox='Mozilla Firefox'; notepad='Блокнот (Notepad)'; vscode='VS Code' }
$script:LayoutMode = 'unknown'; $script:CurChat = ''; $script:Geo = $null; $script:DiagName = ''; $script:AgentExtra = ''

# --- таблица «клавиша -> знак» из ядра (crates/core/src/layouts.rs: [en, EN, ru, RU, uk, UK]); разбор как в accuracy-vm-report.ps1
$KeyMap = @{ en=@{}; ru=@{}; uk=@{} }
foreach ($line in (Get-Content (Join-Path $Repo 'crates\core\src\layouts.rs') -Encoding UTF8)) {
  if ($line -notmatch '^\s*\((0x[0-9A-Fa-f]{2}), \[(.+)\]\),') { continue }
  $sc = [Convert]::ToInt32($Matches[1], 16)
  $ch = @([regex]::Matches($Matches[2], "'(\\.|[^'\\])'") | % { $v = $_.Groups[1].Value; if ($v.Length -eq 2) { $v.Substring(1) } else { $v } })
  if ($ch.Count -ne 6) { continue }
  $i = 0; foreach ($l in 'en','ru','uk') { $KeyMap[$l][$sc] = [string]$ch[$i]; $i += 2 }
}
# Что дадут клавиши (по позициям US-раскладки) в раскладке языка $lang
function Render([string]$keys, [string]$lang) { -join ($keys.ToCharArray() | % { $c = $KeyMap[$lang][[int]$ScanMap[[string]$_]]; if ($c) { $c } else { '?' } }) }
# Пробная клавиша 0x1F: s / ы / і — различает все три раскладки
$Probe = @{}; foreach ($l in 'en','ru','uk') { $Probe[$l] = Render 's' $l }
if ($Probe['en'] -cne 's' -or $Probe['ru'] -cne 'ы' -or $Probe['uk'] -cne 'і') { throw "стенд: таблица раскладок ядра прочитана неверно (пробная клавиша: $($Probe['en']) $($Probe['ru']) $($Probe['uk']))" }
# Слова части immediate. ghbdtn: EN «ghbdtn», RU «привет», UK тоже «привет» (все шесть клавиш в RU и UK дают одни
# буквы), поэтому смесь RU/UK по нему не видна. ghbdsn: EN «ghbdsn», RU «привыт», UK «привіт» — различает все три.
$ImmWords = @('ghbdtn', 'ghbdsn')
# Слово, которое человек набирает после ручной смены раскладки (часть manual): настоящее слово в этой раскладке
$HandWord = @{ en='hello'; ru='ghbdtn'; uk='ghbdsn' }
# Тексты документов для Блокнота и VS Code (вымышленные, те же фразы, что на странице chat.html, и ещё одна строка)
$DocText = @{
  ru = "Привет! Завтра встречаемся в офисе, как договаривались?`nДа, я принесу документы и ноутбук, обсудим всё подробно.`nОтлично, тогда увидимся около десяти.`nСпасибо за помощь, всё получилось."
  en = "Hi! Are we still meeting tomorrow at the office?`nYes, I will bring the documents and the laptop with me.`nGreat, see you around ten then.`nThanks for the help, everything worked out."
}
# Окна части windows (и editor): n — Блокнот, v — VS Code, b — браузер со страницей чата
$WinDef = @{
  nru = @{ kind='file'; app='notepad'; lang='ru'; win='f2-ru.txt'; file='C:\ls\f2-ru.txt'; field='документ f2-ru.txt (RichEditD2DPT)'; how='файл после Ctrl+S' }
  nen = @{ kind='file'; app='notepad'; lang='en'; win='f2-en.txt'; file='C:\ls\f2-en.txt'; field='документ f2-en.txt (RichEditD2DPT)'; how='файл после Ctrl+S' }
  ven = @{ kind='file'; app='vscode'; lang='en'; win='f2-code-en.txt'; file='C:\ls\f2-code-en.txt'; field='редактор файла f2-code-en.txt (Plain Text), editor.accessibilitySupport=off'; how='файл после Ctrl+S' }
  vru = @{ kind='file'; app='vscode'; lang='ru'; win='f2-code-ru.txt'; file='C:\ls\f2-code-ru.txt'; field='редактор файла f2-code-ru.txt (Plain Text), editor.accessibilitySupport=off'; how='файл после Ctrl+S' }
  buk = @{ kind='web'; app=$Browsers[0]; lang='uk'; win=$BrowserWin; file=''; field='textarea #inp (chat.html, открыт чат uk, интерфейс английский)'; how='заголовок окна страницы (inp=…), читается ls-spike fg' }
}

# --- запись результата: одна строка JSON на попытку
function Rec([string]$part, $o) {
  $o['run'] = $RunId; $o['commit'] = $Commit; $o['agent_sha256'] = $AgentSha; $o['agent_args'] = $AgentArgs
  if ($script:VscToast -and $part -in 'windows', 'editor') { $o['vsc_toast'] = $script:VscToast; $o['vsc_explorer'] = $script:VscExplorerState }
  $o['layout_mode'] = $script:LayoutMode; $o['input'] = $InputSrc; $o['confirmed'] = $Confirmed; $o['at'] = (Get-Date).ToString('s')
  [IO.File]::AppendAllText((Join-Path $ResChat "$Tag-$part.jsonl"), (($o | ConvertTo-Json -Compress -Depth 6) + "`n"), $Utf8)
}

# --- мышь Hyper-V (координаты — пиксели экрана гостя 1024x768), как в m3-vm.ps1
$script:Mouse = Get-CimAssociatedInstance -InputObject (Get-VmCim) -ResultClassName Msvm_SyntheticMouse
function Mouse-Click([int]$x, [int]$y) {
  Invoke-CimMethod -InputObject $script:Mouse -MethodName SetAbsolutePosition -Arguments @{ horizontalPosition = $x; verticalPosition = $y } | Out-Null
  Start-Sleep -Milliseconds 150
  Invoke-CimMethod -InputObject $script:Mouse -MethodName ClickButton -Arguments @{ buttonIndex = [uint32]1 } | Out-Null
}

# --- клавиши и точные паузы
function Key-Probe    { Send-Scan ([byte[]](0x1F,0x9F)) }
function Key-AltTab   { Send-Scan ([byte[]](0x38,0x0F,0x8F,0xB8)) }
function Key-CtrlEnd  { Send-Scan ([byte[]](0x1D,0xE0,0x4F,0xE0,0xCF,0x9D)) }
function Key-AltShift { Send-Scan ([byte[]](0x38,0x2A,0xAA,0xB8)) }
function Key-WinSpace { Send-Scan ([byte[]](0xE0,0x5B,0x39,0xB9,0xE0,0xDB)) }
# Ждать до отметки $ms по секундомеру: Start-Sleep в Windows округляет до ~15 мс, поэтому грубая пауза и точное ожидание
function Wait-Until([Diagnostics.Stopwatch]$sw, [double]$ms) {
  $rest = $ms - $sw.Elapsed.TotalMilliseconds; if ($rest -gt 20) { Start-Sleep -Milliseconds ([int]($rest - 18)) }
  while ($sw.Elapsed.TotalMilliseconds -lt $ms) { [Threading.Thread]::SpinWait(100) }
}
# Клавиши слова с паузой $gap между ними; 0 — все одним вызовом TypeScancodes. Возвращает затраченные мс.
function Type-Paced([string]$keys, [int]$gap) {
  $sw = [Diagnostics.Stopwatch]::StartNew()
  if ($gap -le 0) { Send-Scan (Scan-Of $keys) }
  else { $n = 0; foreach ($k in $keys.ToCharArray()) { Wait-Until $sw ($n * $gap); Send-Scan (Scan-Of ([string]$k)); $n++ } }
  [int]$sw.Elapsed.TotalMilliseconds
}

# --- журнал агента: строки функции 2 (ev=context) разбираются, остальные — короткими кодами
function Diag-Take {
  $ctx = @(); $other = @()
  foreach ($line in @(Diag-New)) {
    if ($line -like '*"ev":"context"*') { try { $ctx += ($line | ConvertFrom-Json) } catch { $other += 'bad_line' } }
    else { $c = Diag-Code $line; if ($c -ne 'stats') { $other += $c } }
  }
  [pscustomobject]@{ ctx = @($ctx); other = @($other) }
}
# Со сборки 3ba24e9 в строке ev=context есть kind (тип элемента с фокусом), trace (биты хода чтения) и err (HRESULT):
# в короткую запись они попадают как /k…/t…/e… (e — только если не 0).
function Ctx-Sum($ctx) { (@($ctx) | % { $line = "$($_.cause)/$($_.why)/$($_.src)/$($_.lang)/$($_.wait_ms)ms"; if ($_.PSObject.Properties['trace']) { $line += "/k$($_.kind)/t$($_.trace)"; if ([long]$_.err -ne 0) { $line += "/e$($_.err)" } }; $line }) -join ' ' }
function Has-Why($ctx, [string]$why) { @(@($ctx) | ? { $_.why -eq $why }).Count -gt 0 }
# Агент с функцией 2. Журнал — отдельный файл на часть; -Keep не стирает его (перезапуск внутри части).
function Start-ChatAgent([string]$name, [string]$extra = '', [switch]$Keep) {
  Stop-LsAgent
  $script:DiagName = $name; $script:Diag = "C:\ls\diag-chat-$Tag-$name.jsonl"
  if (-not $Keep) { $script:DiagPos = [long]0; G { param($p) Remove-Item $p -ErrorAction SilentlyContinue } @($script:Diag) }
  if ($App) { $script:AgentArgs = '--background'; return (Start-App) }
  $script:AgentArgs = ("--chat $extra $ExtraAgentArgs").Trim() -replace '\s+', ' '
  Start-LsAgent
}
# С ключом -App <путь в госте> вместо ls-agent запускается сама программа: typoglot.exe --background --diag-log <файл>.
# --background — запуск как при входе в систему: без окна настроек, программа сидит в трее. Функции 1 и 2 включены
# настройками по умолчанию (ключа --chat у программы нет). Меняется только запуск; остановка общая (Stop-LsAgent).
function Start-App {
  Stop-LsAgent; $null = Diag-New
  & "$VmDir\guest-ui.ps1" -Exe $App -Arguments "--background --diag-log $($script:Diag)"
  Start-Sleep 6
  $alive = [bool](G { [bool](Get-Process typoglot -EA SilentlyContinue) })
  if (-not $alive) { throw "программа $App не запустилась" }
  $st = Diag-New
  "программа запущена ($App --background); журнал: " + (($st | % { Diag-Code $_ }) -join ' ')
}
function Save-Diag {
  if (-not $script:DiagName) { return }
  $all = [string](G { param($p) if (Test-Path $p) { [IO.File]::ReadAllText($p, [Text.Encoding]::UTF8) } else { '' } } @($script:Diag))
  [IO.File]::WriteAllText((Join-Path $ResChat "diag-$Tag-$($script:DiagName).jsonl"), ($all -replace "`r", ''), $Utf8)
}
function End-Part([string[]]$procs) { Stop-LsAgent; Save-Diag; $script:DiagName = ''; Stop-Procs $procs }

# --- окна и раскладка
# Перевести фокус в окно (подготовка, не проверяемое действие) и вернуть ls-spike fg
function Activate([string]$win, [int]$settle = 600) { (Ui @("activate $win", "sleep $settle", 'fg'))[-1] }
# Чужая раскладка, пока фокус в Проводнике. В ВМ LS-Test ls-spike switch postfocus в Проводнике меняет общую раскладку:
# окно, в которое затем входят, получает её так же, как после Win+Пробел (проверено chat-smoke.ps1). Пауза 900 мс до смены: агент к этому времени закончил свои чтения после
# входа в Проводник (вход 50 мс и до двух повторов по 300 мс). Возвращает fg Проводника с этой раскладкой.
function Set-OutsideLayout([string]$wrongKlid) {
  $f = $null
  foreach ($n in 1..3) {
    $f = (Ui @("activate $OutsideWin", 'sleep 900', "switch postfocus $wrongKlid", 'sleep 400', 'fg'))[-1]
    if ($f.layout -eq $wrongKlid -and $f.exe -like 'explorer*') { return $f }
  }
  throw "стенд: в Проводнике не включилась раскладка $wrongKlid за 3 попытки (окно $($f.exe) [$($f.title)], раскладка $($f.layout))"
}
# Общая ли раскладка у окон. Агент должен быть остановлен: иначе при входе в окно раскладку сменит он сам.
function Detect-LayoutMode([string]$win) {
  $a = Activate $win 500
  $other = @($EN, $RU, $UK | ? { $_ -ne $a.layout })[0]
  $null = Set-OutsideLayout $other
  $b = Activate $win 700
  if ($b.title -notlike "*$win*") { throw "стенд: окно $win не активируется (впереди $($b.exe) [$($b.title)])" }
  if ($b.layout -eq $other) { 'global' } else { 'per_window' }
}
# Подготовка входа в окно $win с чужой раскладкой. После неё фокус в Проводнике, а Alt+Tab вернёт $win.
# Возвращает объект с полем layout — раскладка, с которой человек войдёт в окно.
function Prepare-Entry([string]$win, [string]$wrongKlid) {
  if ($script:LayoutMode -eq 'global') {
    $a = Activate $win 500
    if ($a.title -notlike "*$win*") { throw "стенд: окно $win не активируется (впереди $($a.exe) [$($a.title)])" }
    return (Set-OutsideLayout $wrongKlid)
  }
  # Запасной путь (раскладка у каждого окна своя): без агента меняем раскладку в самом окне и запускаем агент заново.
  Stop-LsAgent
  $r = Ui @("activate $win", 'sleep 400', "switch postfocus $wrongKlid", 'sleep 300', 'fg', "activate $OutsideWin", 'sleep 500', 'fg')
  if ($r[4].layout -ne $wrongKlid -or $r[7].exe -notlike 'explorer*') { throw "стенд: запасной путь не включил раскладку $wrongKlid в окне $win" }
  $null = Start-ChatAgent $script:DiagName $script:AgentExtra -Keep
  $r[4]
}
# То же для щелчков по чатам: после возврата в окно раскладка заведомо не равна ожидаемой для следующего чата.
function Force-Layout([string]$win, [string]$wrongKlid) {
  if ($script:LayoutMode -ne 'global') { $null = Ui @("activate $win", 'sleep 300', "switch postfocus $wrongKlid", 'sleep 300') }
  $null = Set-OutsideLayout $wrongKlid
  Activate $win 900
}
# Агент жив и собран с функцией 2: после входа в окно в журнале должна появиться хотя бы одна запись ev=context.
# Заодно проверка на неисправный экземпляр агента (прогон 9 декабря, run1-aborted-chats.jsonl): такой экземпляр во всех
# окнах читает только само поле (src=field, nodes=1), исправный читает Проводник как src=near (nodes больше 100).
# Неисправный экземпляр не скрывается: его строки журнала пишутся в <Tag>-faulty-agent.jsonl, агент перезапускается
# (журнал части сохраняется), и так до трёх запусков.
function Assert-ChatAlive([string]$win) {
  $dg = $null
  foreach ($try in 1..3) {
    $null = Diag-Take
    $null = Ui @("activate $OutsideWin", 'sleep 700', "activate $win", 'sleep 1500')
    $dg = Diag-Take
    if (-not $dg.ctx.Count) { throw "стенд: после входа в окно $win в журнале агента нет записей ev=context. В ВМ старая сборка ls-agent.exe без --chat? (журнал: $($dg.other -join ' '))" }
    $faulty = @($dg.ctx | ? { $_.app -eq 'explorer' -and $_.src -eq 'field' -and [int]$_.nodes -le 1 })
    if (-not $faulty.Count) { return "функция 2 отвечает: $(Ctx-Sum $dg.ctx)" }
    $o = [ordered]@{ part = $script:DiagName; start = $try; note = 'экземпляр агента читает Проводник как src=field, nodes=1'; window = $win; context = @($dg.ctx); diag = @($dg.other)
      run = $RunId; commit = $Commit; agent_sha256 = $AgentSha; agent_args = $AgentArgs; at = (Get-Date).ToString('s') }
    [IO.File]::AppendAllText((Join-Path $ResChat "$Tag-faulty-agent.jsonl"), (($o | ConvertTo-Json -Compress -Depth 6) + "`n"), $Utf8)
    Write-Host "  НЕИСПРАВНЫЙ ЭКЗЕМПЛЯР агента (запуск $try, часть $($script:DiagName)): $(Ctx-Sum $dg.ctx)"
    if ($try -lt 3) { Write-Host "  агент перезапускается: $(Start-ChatAgent $script:DiagName $script:AgentExtra -Keep)" }
  }
  "функция 2 отвечает, но экземпляр агента неисправен и после трёх запусков: $(Ctx-Sum $dg.ctx)"
}
# Горячая клавиша смены раскладки в ВМ: определяется в Проводнике (ручная смена там проверке не мешает)
function Detect-Hotkey {
  if ($Hotkey -ne 'auto') { return $Hotkey }
  $f0 = Activate $OutsideWin 700
  Key-AltShift; Start-Sleep -Milliseconds 700
  if ((Ui @('fg'))[0].layout -ne $f0.layout) { return 'altshift' }
  Key-WinSpace; Start-Sleep -Milliseconds 1000
  if ((Ui @('fg'))[0].layout -ne $f0.layout) { return 'winspace' }
  throw 'стенд: ни Alt+Shift, ни Win+Space не сменили раскладку в ВМ; задайте -Hotkey или настройте ВМ'
}
# Уведомление Windows о горячей клавише смены языка ввода (Microsoft.Windows.InputSwitchToastHandler) появляется после
# первого Alt+Shift в свежей ВМ, в правом нижнем углу, поверх поля сообщения: щелчок по полю попадал в него, и фокус
# уходил в окно «New notification» (ShellExperienceHost.exe). Перед частью manual оно выключается для пользователя ВМ.
function Mute-InputToast {
  G { $u = (Get-CimInstance Win32_ComputerSystem).UserName; if (-not $u) { return }
      $sid = (New-Object Security.Principal.NTAccount($u)).Translate([Security.Principal.SecurityIdentifier]).Value
      $k = "Registry::HKEY_USERS\$sid\Software\Microsoft\Windows\CurrentVersion\Notifications\Settings\Microsoft.Windows.InputSwitchToastHandler"
      if (-not (Test-Path $k)) { New-Item $k -Force | Out-Null }
      Set-ItemProperty $k -Name Enabled -Value 0 -Type DWord }
}
# Если впереди окно уведомления Windows — закрыть его (Esc) и дождаться ухода. Возвращает, было ли оно.
function Clear-Toast {
  foreach ($n in 1..6) { $f = (Ui @('fg'))[0]; if ($f.exe -notlike 'ShellExperienceHost*') { return ($n -gt 1) }; Key-Esc; Start-Sleep -Milliseconds 1500 }
  throw 'стенд: окно уведомления Windows не уходит с переднего плана'
}
function Press-Hotkey([string]$hk) { if ($hk -eq 'winspace') { Key-WinSpace; Start-Sleep -Milliseconds 400 } else { Key-AltShift }; Start-Sleep -Milliseconds 500 }

# --- Firefox, третий браузер стенда (-Browsers edge,chrome,firefox; с 13 декабря, после разведки spikes/scripts/mx).
# Профиль свой, C:\ls\firefox-prof: стенд кладёт в него user.js (без страниц первого запуска, без вопроса о браузере по
# умолчанию, без восстановления вкладок после принудительного закрытия, без обновлений) и, если его ещё нет, xulstore.json
# (окно развёрнуто). Запуск: firefox.exe -no-remote -profile <папка> <адрес>. Заголовок окна «LS-Spike Chat|inp=…|chat=…
# — Mozilla Firefox» читается так же, как у Edge и Chrome. Первый запуск с новым профилем дольше обычного: стенд ждёт окно.
$Firefox = 'C:\Program Files\Mozilla Firefox\firefox.exe'; $FirefoxProf = 'C:\ls\firefox-prof'
$FirefoxUserJs = @'
user_pref("browser.aboutwelcome.enabled", false);
user_pref("browser.preonboarding.enabled", false);
user_pref("startup.homepage_welcome_url", "");
user_pref("startup.homepage_welcome_url.additional", "");
user_pref("startup.homepage_override_url", "");
user_pref("browser.startup.homepage_override.mstone", "ignore");
user_pref("browser.startup.upgradeDialog.enabled", false);
user_pref("browser.shell.checkDefaultBrowser", false);
user_pref("browser.sessionstore.resume_from_crash", false);
user_pref("browser.tabs.warnOnClose", false);
user_pref("browser.warnOnQuit", false);
user_pref("datareporting.policy.dataSubmissionEnabled", false);
user_pref("datareporting.policy.dataSubmissionPolicyBypassNotification", true);
user_pref("toolkit.telemetry.reportingpolicy.firstRun", false);
user_pref("app.update.auto", false);
user_pref("browser.messaging-system.whatsNewPanel.enabled", false);
user_pref("browser.newtabpage.enabled", false);
user_pref("browser.translations.automaticallyPopup", false);
user_pref("browser.bypassAutoTriggerActions", true);
'@
# browser.bypassAutoTriggerActions: Firefox 162 при первом запуске нового профиля сам просит Windows закрепить его на
# панели задач (сообщение PIN_FIREFOX_TASKBAR_WIN_OS_PROMPT в OnboardingMessageProvider), и Windows показывает уведомление
# с вопросом «Would you like to pin Firefox to your taskbar?» в правом нижнем углу, поверх поля сообщения. Эта настройка
# входит в условие того сообщения и выключает его.
# Уведомление с вопросом (PriorityToastView) само не уходит и по Esc не закрывается; в снимке m4-apps оно уже висит (его
# вызвал первый запуск Firefox при разведке 13 декабря), и щелчок по полю сообщения попадал в него (прогон ffsmoke, часть
# manual: «окно уведомления Windows не уходит с переднего плана»). Close-ConsentToast нажимает в нём последнюю кнопку
# («No, thanks») через UI Automation; к окну браузера этот сценарий не обращается. Возвращает число закрытых уведомлений.
$ToastCloseFile = 'C:\ls\toast-close.ps1'
$ToastCloseScript = @'
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
Add-Type -Namespace LsStand -Name ToastWin -MemberDefinition '[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowEx(IntPtr parent, IntPtr after, string cls, string title);'
$A = [Windows.Automation.AutomationElement]; $T = [Windows.Automation.TreeScope]; $closed = 0; $h = [IntPtr]::Zero
foreach ($n in 1..40) {
  $h = [LsStand.ToastWin]::FindWindowEx([IntPtr]::Zero, $h, 'Windows.UI.Core.CoreWindow', [NullString]::Value); if ($h -eq [IntPtr]::Zero) { break }
  try {
    $v = $A::FromHandle($h).FindFirst($T::Descendants, (New-Object Windows.Automation.PropertyCondition($A::AutomationIdProperty, 'PriorityToastView')))
    if (-not $v) { continue }
    $b = $v.FindAll($T::Descendants, (New-Object Windows.Automation.PropertyCondition($A::AutomationIdProperty, 'VerbButton')))
    if ($b.Count -gt 0) { $b[$b.Count - 1].GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke(); $closed++ }
  } catch { }
}
"closed=$closed"
'@
function Close-ConsentToast {
  G { param($p, $t) [IO.File]::WriteAllText($p, $t, (New-Object Text.UTF8Encoding($false))) } @($ToastCloseFile, $ToastCloseScript)
  $o = & "$VmDir\guest-ui.ps1" -Exe 'powershell.exe' -Arguments "-NoProfile -ExecutionPolicy Bypass -File $ToastCloseFile" -Wait -TimeoutSec 60
  if ("$o" -match 'closed=(\d+)') { [int]$Matches[1] } else { throw "стенд: сценарий закрытия уведомления Windows не ответил ($o)" }
}
$FirefoxXul = '{"chrome://browser/content/browser.xhtml":{"main-window":{"screenX":"0","screenY":"0","width":"1024","height":"728","sizemode":"maximized"}}}'
# Запуск браузера стенда с одной страницей: Edge и Chrome — как раньше (Start-Browser из c-lib.ps1), Firefox — здесь.
function Start-StandBrowser([string]$br, [string]$url) {
  if ($br -ne 'firefox') { Stop-Procs @('firefox'); Start-Browser $br ($BrowserArgs + @($url)); return }
  Stop-Procs @('chrome', 'msedge', 'firefox'); Start-Sleep 2
  $has = [bool](G { param($exe, $prof, $js, $xul)
      if (-not (Test-Path $exe)) { return $false }
      New-Item -ItemType Directory -Force $prof | Out-Null
      $enc = New-Object Text.UTF8Encoding($false)
      [IO.File]::WriteAllText((Join-Path $prof 'user.js'), $js, $enc)
      if (-not (Test-Path (Join-Path $prof 'xulstore.json'))) { [IO.File]::WriteAllText((Join-Path $prof 'xulstore.json'), $xul, $enc) }
      $true } @($Firefox, $FirefoxProf, $FirefoxUserJs, $FirefoxXul))
  if (-not $has) { throw "стенд: Firefox в ВМ не установлен ($Firefox)" }
  if (Close-ConsentToast) { Start-Sleep 1 }   # уведомление с вопросом, оставшееся с прошлого запуска или из снимка
  & "$VmDir\guest-ui.ps1" -Exe $Firefox -Arguments "-no-remote -profile $FirefoxProf $url"
  Start-Sleep 8
  foreach ($n in 1..11) { if ((Ui @("activate $BrowserWin"))[0].ok) { break }; Start-Sleep 2 }
}

# --- браузер со страницей чата в режиме стенда
# Окно развёрнуто (--start-maximized); профиль и остановка прежних браузеров — как в Start-Browser (c-lib.ps1).
# К UI Automation стенд не обращается: первым читателем дерева браузера должен быть агент.
function Start-ChatBrowser([string]$br, [string]$mode) {
  Start-StandBrowser $br ($ChatUrl + '?stand=' + $mode)
  if ((Ui @('activate "Restore pages"'))[0].ok) { Key-Esc; Start-Sleep -Milliseconds 800; if ((Ui @('activate "Restore pages"'))[0].ok) { throw 'стенд: окно браузера «Restore pages» не закрылось' } }
  $f = Activate $BrowserWin 800
  if ($f.title -notlike '*LS-Spike Chat*') { throw "стенд: страница чата не на переднем плане ($($f.exe) [$($f.title)])" }
  $script:CurChat = [string](Title-Chat $f.title)
  $f
}
function Title-Chat($t) { if ([string]$t -match '\|chat=([a-z]*)') { $Matches[1] } else { '' } }
function Read-Geo {
  $t = [string](Ui @('fg'))[0].title
  if ($t -notmatch 'geo=([a-z0-9:;,.\-]+)') { return $null }
  $h = @{}; foreach ($kv in ($Matches[1] -split ';')) { $pair = $kv -split ':'; if ($pair.Count -eq 2) { $h[$pair[0]] = $pair[1] } }
  $h
}
# Точки калибровки (мышь Hyper-V, экран 1024x768): по две на попытку, обе должны попасть в область сообщений
$CalSets = @(@(560, 330, 780, 470), @(420, 300, 640, 420), @(700, 260, 900, 400))
function Calibrate-Geo {
  foreach ($cs in $CalSets) {
    Mouse-Click $cs[0] $cs[1]; Start-Sleep -Milliseconds 450; $g1 = Read-Geo
    if (-not $g1) { continue }
    Mouse-Click $cs[2] $cs[3]; Start-Sleep -Milliseconds 450; $g2 = Read-Geo
    if (-not $g2 -or [int]$g2['n'] -ne ([int]$g1['n'] + 1)) { continue }
    $c1 = $g1['c'] -split ','; $c2 = $g2['c'] -split ','
    $dx = [double]$c2[0] - [double]$c1[0]; $dy = [double]$c2[1] - [double]$c1[1]
    if ([math]::Abs($dx) -lt 20 -or [math]::Abs($dy) -lt 20) { continue }
    $kx = ($cs[2] - $cs[0]) / $dx; $ky = ($cs[3] - $cs[1]) / $dy
    if ($kx -lt 0.4 -or $kx -gt 4 -or $ky -lt 0.4 -or $ky -gt 4) { continue }
    $pts = @{}
    foreach ($name in 'en','ru','uk','inp','msgs','pw','sl','cb') { if ($g2.ContainsKey($name)) { $xy = $g2[$name] -split ','; $pts[$name] = @([double]$xy[0], [double]$xy[1]) } }
    $script:Geo = @{ kx = $kx; ky = $ky; x0 = $cs[2]; y0 = $cs[3]; cx0 = [double]$c2[0]; cy0 = [double]$c2[1]; dpr = [string]$g2['dpr']; pts = $pts }
    return ("калибровка: масштаб {0:n3} x {1:n3}, dpr страницы {2}; кнопки ru {3}, uk {4}, en {5}; поле {6}" -f $kx, $ky, $g2['dpr'], ((Geo-Point 'ru') -join ','), ((Geo-Point 'uk') -join ','), ((Geo-Point 'en') -join ','), ((Geo-Point 'inp') -join ','))
  }
  throw 'стенд: страница не сообщила координаты щелчков (geo= в заголовке). Окно браузера развёрнуто? Точки $CalSets попадают в область сообщений? Страница открыта с ?stand=…?'
}
# Точка мыши Hyper-V для элемента страницы: en, ru, uk — кнопки чатов; inp — поле сообщения; pw — поле пароля;
# sl и cb — ползунок и флажок части controls
function Geo-Point([string]$name) {
  $g = $script:Geo; $xy = $g.pts[$name]
  if (-not $xy) { throw "стенд: в калибровке нет элемента $name" }
  @([int][math]::Round($g.x0 + ($xy[0] - $g.cx0) * $g.kx), [int][math]::Round($g.y0 + ($xy[1] - $g.cy0) * $g.ky))
}
function Click-El([string]$name) { $xy = Geo-Point $name; Mouse-Click $xy[0] $xy[1] }
# Открыть чат щелчком (подготовка, не измерение); при промахе — новая калибровка
function Open-Chat([string]$lang) {
  $f = $null
  foreach ($n in 1..2) {
    Click-El $lang; Start-Sleep -Milliseconds 900
    $f = (Ui @('fg'))[0]
    if ((Title-Chat $f.title) -eq $lang) { $script:CurChat = $lang; return $f }
    $null = Calibrate-Geo
  }
  throw "стенд: щелчок по кнопке чата $lang не открыл его (заголовок [$($f.title)])"
}
# Текст поля страницы из заголовка окна (inp или pw); ждёт, пока он появится (до ~1,2 с). Возвращает fg и текст.
function Read-Inp([string]$field = 'inp') {
  $f = $null; $v = $null
  foreach ($n in 1..8) { $f = (Ui @('fg'))[0]; $v = Parse-Title $f.title $field; if ($v) { break }; Start-Sleep -Milliseconds 150 }
  [pscustomobject]@{ fg = $f; text = [string]$v }
}
# Следующий чат по кругу -Cycle после открытого сейчас
function Next-Chat { $i = [array]::IndexOf($Cycle, [string]$script:CurChat); $Cycle[($i + 1) % $Cycle.Count] }
# Перед щелчком по чату $to: окно страницы впереди и раскладка не равна ожидаемой (см. заголовок файла)
function Ensure-WrongStart([string]$to) {
  $f = (Ui @('fg'))[0]; $fixed = $false
  if ($f.title -notlike '*LS-Spike Chat*') { $f = Activate $BrowserWin 900 }
  if ($f.layout -eq $Klid[$to] -or -not $LangOf.ContainsKey([string]$f.layout)) {
    $cur = Title-Chat $f.title
    $w = if ($cur -and $cur -ne $to) { $cur } else { @('en','ru','uk' | ? { $_ -ne $to })[0] }
    $f = Force-Layout $BrowserWin $Klid[$w]; $fixed = $true
  }
  [pscustomobject]@{ fg = $f; fixed = $fixed }
}
# Общая подготовка частей со страницей чата: браузер, калибровка (агент ещё не запущен), режим раскладки, агент
function Setup-Browser([string]$br, [string]$mode, [string]$log, [string]$extra = '') {
  Stop-LsAgent; Stop-Procs @('notepad', 'Code', 'KeePassXC', 'firefox'); Ensure-Other
  $f = Start-ChatBrowser $br $mode
  "$br`: $($f.exe) [$($f.title)] версия $($AppVer[$br])"
  "  " + (Calibrate-Geo)
  $script:LayoutMode = Detect-LayoutMode $BrowserWin
  "  раскладка окон: $($script:LayoutMode)"
  $script:AgentExtra = $extra
  "  " + (Start-ChatAgent $log $extra)
  "  " + (Assert-ChatAlive $BrowserWin)
}

# --- попытки
# chats: щелчок по кнопке чата, пауза, пробная клавиша (FR-14, FR-15)
function Chat-Trial([string]$br, [string]$to, [int]$pause, [string]$id, [bool]$cold, [Random]$rnd) {
  $idle = $rnd.Next(500, 1201); Start-Sleep -Milliseconds $idle
  $st = Ensure-WrongStart $to; $f0 = $st.fg; $prev = Title-Chat $f0.title
  $xy = Geo-Point $to
  $null = Diag-Take
  Mouse-Click $xy[0] $xy[1]; $sw = [Diagnostics.Stopwatch]::StartNew()
  Wait-Until $sw $pause; $real = [int]$sw.Elapsed.TotalMilliseconds
  Key-Probe
  Start-Sleep -Milliseconds 350
  $r = Read-Inp 'inp'; $dg = Diag-Take
  $now = Title-Chat $r.fg.title; $script:CurChat = $now
  $bad = if ($now -ne $to) { 'щелчок не открыл нужный чат' } elseif ($f0.layout -eq $Klid[$to]) { 'начальная раскладка совпала с ожидаемой' } else { '' }
  $ok = (-not $bad) -and ($r.fg.layout -eq $Klid[$to]) -and ($r.text -ceq $Probe[$to])
  $cp = if ($script:ChatPart) { $script:ChatPart } else { 'chats' }
  $fieldNote = if ($cp -eq 'listbox') { 'textarea #inp, фокус после щелчка на списке сообщений role=listbox (chat.html?stand=1-lb-cv: сообщения нарисованы на холсте, интерфейс английский)' } elseif ($cp -eq 'tall') { 'textarea #inp (chat.html?stand=1-cv-gp: сообщения нарисованы на холсте, между ними и полем пустой блок 392 точки, интерфейс английский)' } elseif ($cp -eq 'hidden') { 'textarea #inp (chat.html?stand=1-sr: у последнего сообщения невидимая английская подпись sr-only, сообщения прижаты к полю, интерфейс английский)' } elseif ($cp -eq 'canvas') { 'textarea #inp (chat.html?stand=1-cv: сообщения нарисованы на холсте, интерфейс английский)' } else { 'textarea #inp (chat.html, режим стенда, интерфейс английский)' }
  Rec $cp ([ordered]@{ part=$cp; id=$id; app=$AppName[$br]; exe=$r.fg.exe; version=$AppVer[$br]; field=$fieldNote
    action='щелчок мышью по кнопке чата, пауза, клавиша 0x1F'; from_chat=$prev; to_chat=$to; cold=$cold; pause_ms=$pause; pause_real_ms=$real; idle_ms=$idle
    start_layout=$f0.layout; start_fixed=$st.fixed; expected_lang=$to; expected_layout=$Klid[$to]; observed_layout=$r.fg.layout; expected_char=$Probe[$to]; observed_char=$r.text
    chat_after=$now; valid=(-not $bad); invalid_why=$bad; ok=$ok; context=@($dg.ctx); diag=@($dg.other)
    verified_by='раскладка — ls-spike fg; знак и открытый чат — заголовок окна страницы (inp=…, chat=…)' })
  "{0} $cp {1}: ok={2}{3} {4}->{5} пауза {6} начало {7} стало {8} знак [{9}] | {10}" -f $br, $id, $ok, $(if ($bad) { " НЕДЕЙСТВИТЕЛЬНА ($bad)" } else { '' }), $prev, $to, $real, $LangOf[[string]$f0.layout], $LangOf[[string]$r.fg.layout], $r.text, (Ctx-Sum $dg.ctx)
  if ($now -ne $to) { $null = Calibrate-Geo; $null = Open-Chat $to }
}
# Разбор слова части immediate: single — всё слово в одной раскладке; mixed — знаки из разных; damaged — потеря или лишнее
function Word-Kind([string]$keys, [string]$got) {
  $one = @('en','ru','uk' | ? { (Render $keys $_) -ceq $got })
  if ($one.Count) { return [pscustomobject]@{ kind = 'single'; layouts = ($one -join '|') } }
  if ($got.Length -eq $keys.Length) {
    $per = @()
    for ($n = 0; $n -lt $keys.Length; $n++) { $k = [string]$keys[$n]; $g = [string]$got[$n]; $per += (@('en','ru','uk' | ? { (Render $k $_) -ceq $g }) -join '|') }
    if (-not @($per | ? { -not $_ }).Count) { return [pscustomobject]@{ kind = 'mixed'; layouts = ($per -join ',') } }
  }
  [pscustomobject]@{ kind = 'damaged'; layouts = '' }
}
# immediate: щелчок по чату и сразу слово из шести клавиш (FR-16): $lead мс до первой клавиши, $gap мс между клавишами
function Imm-Trial([string]$br, [string]$to, [int]$lead, [int]$gap, [string]$keys, [string]$id, [Random]$rnd) {
  $idle = $rnd.Next(500, 1201); Start-Sleep -Milliseconds $idle
  $st = Ensure-WrongStart $to; $f0 = $st.fg; $prev = Title-Chat $f0.title
  $xy = Geo-Point $to
  $null = Diag-Take
  Mouse-Click $xy[0] $xy[1]; $sw = [Diagnostics.Stopwatch]::StartNew()
  Wait-Until $sw $lead; $real = [int]$sw.Elapsed.TotalMilliseconds
  $typeMs = Type-Paced $keys $gap
  Start-Sleep -Milliseconds 1300   # запоздалое решение (чтение через 250 мс и ещё одно через 600 мс) успевает случиться
  $r = Read-Inp 'inp'; $dg = Diag-Take
  $now = Title-Chat $r.fg.title; $script:CurChat = $now
  $wk = Word-Kind $keys $r.text
  $bad = if ($now -ne $to) { 'щелчок не открыл нужный чат' } elseif ($f0.layout -eq $Klid[$to]) { 'начальная раскладка совпала с ожидаемой' } else { '' }
  $ok = (-not $bad) -and ($wk.kind -eq 'single')
  Rec 'immediate' ([ordered]@{ part='immediate'; id=$id; app=$AppName[$br]; exe=$r.fg.exe; version=$AppVer[$br]; field='textarea #inp (chat.html, режим стенда)'
    action='щелчок мышью по кнопке чата и сразу шесть клавиш'; from_chat=$prev; to_chat=$to; variant="$lead/$gap"; lead_ms=$lead; lead_real_ms=$real; gap_ms=$gap; type_ms=$typeMs; idle_ms=$idle
    keys=$keys; in_en=(Render $keys 'en'); in_ru=(Render $keys 'ru'); in_uk=(Render $keys 'uk'); start_layout=$f0.layout; start_fixed=$st.fixed; expected_lang=$to
    observed_text=$r.text; word_kind=$wk.kind; word_layouts=$wk.layouts; observed_layout=$r.fg.layout; chat_after=$now
    valid=(-not $bad); invalid_why=$bad; ok=$ok; context=@($dg.ctx); diag=@($dg.other)
    verified_by='текст и открытый чат — заголовок окна страницы (inp=…, chat=…); раскладка после слова — ls-spike fg' })
  "{0} immediate {1}: ok={2}{3} {4}->{5} {6} [{7}] {8} ({9}) раскладка после {10} | {11}" -f $br, $id, $ok, $(if ($bad) { " НЕДЕЙСТВИТЕЛЬНА ($bad)" } else { '' }), $prev, $to, $keys, $r.text, $wk.kind, $wk.layouts, $LangOf[[string]$r.fg.layout], (Ctx-Sum $dg.ctx)
  if ($now -ne $to) { $null = Calibrate-Geo; $null = Open-Chat $to }
}

# --- документы и программы для окон
function Write-GuestFile([string]$path, [string]$text) { G { param($p, $t) [IO.File]::WriteAllText($p, $t, (New-Object Text.UTF8Encoding($false))) } @($path, $text) }
function Read-FileStable([string]$path) {
  $prev = (FileText $path) -replace "`r", ''
  foreach ($n in 1..8) { Start-Sleep -Milliseconds 250; $cur = (FileText $path) -replace "`r", ''; if ($cur -ceq $prev) { return $cur }; $prev = $cur }
  $prev
}
function Open-Notepad([string]$file) { & "$VmDir\guest-ui.ps1" -Exe notepad.exe -Arguments $file; Start-Sleep 5 }
# VS Code как в m3-vm.ps1; настройки как в c-b6.ps1 плюс выключенная поддержка специальных возможностей: тогда текст
# документа через UI Automation не отдаётся и остаётся путь через распознавание с экрана (опыт B, ADR-011).
function Open-VsCode([string]$file) {
  G { New-Item -ItemType Directory -Force 'C:\ls\vsc-ud\User' | Out-Null
      [IO.File]::WriteAllText('C:\ls\vsc-ud\User\settings.json', '{"telemetry.telemetryLevel":"off","workbench.startupEditor":"none","update.mode":"none","extensions.autoUpdate":false,"extensions.autoCheckUpdates":false,"workbench.enableExperiments":false,"security.workspace.trust.enabled":false,"files.encoding":"utf8","editor.accessibilitySupport":"off"}', (New-Object Text.UTF8Encoding($false))) }
  & "$VmDir\guest-ui.ps1" -Exe 'C:\ls\apps\vscode\Code.exe' -Arguments "--user-data-dir=C:\ls\vsc-ud --extensions-dir=C:\ls\vsc-ext --disable-extensions --skip-welcome $file"
  Start-Sleep 14
  # VS Code, запущенный с --disable-extensions, держит в правом нижнем углу окна уведомление на английском
  # («All installed extensions are temporarily disabled.»). Оно попадает в область, которую агент распознаёт с экрана
  # (правые 70 % окна, от 12 до 90 % высоты), и добавляет к тексту документа около 44 латинских букв.
  # С -CloseVscToast уведомление закрывается щелчком мыши Hyper-V по его кнопке «Clear Notification».
  $script:VscToast = 'shown'
  if ($CloseVscToast) { $script:VscToast = Close-VscToast (Split-Path $file -Leaf) }
  # С -VscExplorer слева открывается панель файлов (Explorer): Ctrl+Shift+E, затем Ctrl+1 возвращает фокус в текст.
  # Папка не открыта, поэтому в панели надпись и кнопка «Open Folder»; по этой кнопке стенд проверяет, что панель видна.
  $script:VscExplorerState = 'closed'
  if ($VscExplorer) {
    $null = Activate (Split-Path $file -Leaf) 800
    Send-Scan ([byte[]](0x1D,0x2A,0x12,0x92,0xAA,0x9D)); Start-Sleep -Milliseconds 1500
    Send-Scan ([byte[]](0x1D,0x02,0x82,0x9D)); Start-Sleep -Milliseconds 800
    $r = Find-VscElement 'Open Folder*'
    if ($r -notmatch '^\d+,\d+$') { throw "стенд: панель файлов VS Code не открылась (поиск кнопки Open Folder вернул «$r»)" }
    $script:VscExplorerState = "open (кнопка Open Folder в точке $r)"
  }
}
# Середина элемента интерфейса VS Code с именем по маске или 'none'. Сторонний клиент UI Automation в госте.
function Find-VscElement([string]$mask) {
  G { param($src) New-Item -ItemType Directory -Force C:\ls\f2 | Out-Null; [IO.File]::WriteAllText('C:\ls\f2\vsc-find.ps1', $src, (New-Object Text.UTF8Encoding($true))) } @($VscToastSrc.Replace('Clear Notification*', $mask))
  ([string](& "$VmDir\guest-ui.ps1" -Exe powershell.exe -Arguments '-NoProfile -ExecutionPolicy Bypass -File C:\ls\f2\vsc-find.ps1' -Wait -TimeoutSec 90)).Trim()
}
$VscToastSrc = @"
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
`$A = [System.Windows.Automation.AutomationElement]
`$null = `$A::FocusedElement; Start-Sleep 3
`$w = `$null
foreach (`$x in `$A::RootElement.FindAll([System.Windows.Automation.TreeScope]::Children, [System.Windows.Automation.Condition]::TrueCondition)) { if (`$x.Current.Name -like '*Visual Studio Code*') { `$w = `$x } }
if (-not `$w) { 'nowindow'; exit }
`$hit = 'none'
foreach (`$e in `$w.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition)) {
  if (`$e.Current.Name -like 'Clear Notification*') { `$b = `$e.Current.BoundingRectangle; if (-not `$b.IsEmpty) { `$hit = "`$([int](`$b.X + `$b.Width / 2)),`$([int](`$b.Y + `$b.Height / 2))" } }
}
`$hit
"@
# Закрыть уведомления в окне VS Code. Возвращает 'closed' (были и закрыты) или 'absent' (не было). Кнопку ищет сторонний
# клиент UI Automation в госте (только имена и прямоугольники элементов интерфейса, текст документа он не читает).
function Close-VscToast([string]$win) {
  G { param($src) New-Item -ItemType Directory -Force C:\ls\f2 | Out-Null; [IO.File]::WriteAllText('C:\ls\f2\vsc-toast.ps1', $src, (New-Object Text.UTF8Encoding($true))) } @($VscToastSrc)
  $was = $false
  foreach ($n in 1..5) {
    $null = Activate $win 800
    $r = ([string](& "$VmDir\guest-ui.ps1" -Exe powershell.exe -Arguments '-NoProfile -ExecutionPolicy Bypass -File C:\ls\f2\vsc-toast.ps1' -Wait -TimeoutSec 90)).Trim()
    if ($r -eq 'none') {
      Mouse-Click 600 420; Start-Sleep -Milliseconds 500   # фокус обратно в текст документа
      return $(if ($was) { 'closed' } else { 'absent' })
    }
    if ($r -notmatch '^\d+,\d+$') { throw "стенд: поиск уведомления VS Code вернул «$r»" }
    $was = $true; $xy = $r -split ','; Mouse-Click ([int]$xy[0]) ([int]$xy[1]); Start-Sleep -Milliseconds 1200
  }
  throw 'стенд: уведомление VS Code не закрылось за 5 попыток'
}
# Открыть окна набора и поставить каретку в конец документов. Возвращает описания окон по порядку.
function Open-Windows([string[]]$names) {
  $defs = @($names | % { if (-not $WinDef.ContainsKey($_)) { throw "стенд: неизвестное окно $_ (есть: $($WinDef.Keys -join ', '))" }; $WinDef[$_] })
  if (@($defs | ? { $_.app -eq 'vscode' }).Count -gt 1) { throw 'стенд: два файла VS Code откроются вкладками одного окна; оставьте в наборе одно окно VS Code' }
  Stop-LsAgent; Stop-Procs @('notepad', 'Code', 'chrome', 'msedge', 'firefox', 'KeePassXC'); Start-Sleep 2; Ensure-Other
  # Блокнот Windows 11 помнит несохранённые вкладки: после принудительного закрытия открывает прежний документ с пометкой
  # «изменён» и ставит фокус не в текст (InputSiteWindowClass). Память вкладок стирается перед запуском.
  G { Get-ChildItem 'C:\Users\*\AppData\Local\Packages\Microsoft.WindowsNotepad_*\LocalState' -Directory -ErrorAction SilentlyContinue | % { Remove-Item (Join-Path $_.FullName 'TabState\*'), (Join-Path $_.FullName 'WindowState\*') -Recurse -Force -ErrorAction SilentlyContinue } }
  foreach ($d in $defs) { if ($d.kind -eq 'file') { Write-GuestFile $d.file $DocText[$d.lang] } }
  foreach ($d in $defs) {
    if ($d.app -eq 'notepad') { Open-Notepad $d.file } elseif ($d.app -eq 'vscode') { Open-VsCode $d.file } else { $null = Start-ChatBrowser $d.app $d.lang }
  }
  foreach ($d in $defs) {
    $f = Activate $d.win 800
    if ($f.title -notlike "*$($d.win)*") { throw "стенд: окно «$($d.win)» не найдено (впереди $($f.exe) [$($f.title)]). Блокнот мог открыть второй файл вкладкой: уберите nen из -WinSet." }
    if ($d.app -eq 'notepad' -and $f.focus_class -ne 'RichEditD2DPT') { throw "стенд: в Блокноте фокус не в поле документа ($($f.focus_class))" }
    if ($d.kind -eq 'file') { Key-CtrlEnd; Start-Sleep -Milliseconds 300 }
    Write-Host "  окно $($d.win): $($f.exe) [$($f.title)] фокус $($f.focus_class)"   # не в выход функции: она возвращает описания окон
  }
  ,$defs
}
# Знак пробной клавиши в окне $d. Файл: что добавилось в конец документа после Ctrl+S. Знак затем стирается
# (и документ сохраняется), чтобы язык документа оставался прежним.
function Read-Probe($d, [string]$webField = 'inp') {
  if ($d.kind -eq 'web') {
    $r = Read-Inp $webField
    if ($r.text.Length -ge 1) { foreach ($n in 1..([math]::Min(3, $r.text.Length))) { Key-Backspace; Start-Sleep -Milliseconds 80 } }
    return [pscustomobject]@{ char = $r.text; note = '' }
  }
  Key-Ctrl 's'; Start-Sleep -Milliseconds 800
  $t = Read-FileStable $d.file; $orig = $DocText[$d.lang]
  if (-not $t.StartsWith($orig, [StringComparison]::Ordinal)) { return [pscustomobject]@{ char = $null; note = 'документ изменён не в конце' } }
  $add = $t.Substring($orig.Length)
  if ($add.Length -ge 1 -and $add.Length -le 3) { foreach ($n in 1..$add.Length) { Key-Backspace; Start-Sleep -Milliseconds 80 }; Key-Ctrl 's'; Start-Sleep -Milliseconds 600 }
  [pscustomobject]@{ char = $add; note = $(if ($add.Length -gt 3) { 'в конце документа больше трёх лишних знаков, не стёрты' } else { '' }) }
}
# Вход в окно настоящим Alt+Tab (перед этим Prepare-Entry), пауза, пробная клавиша. Возвращает fg, знак и журнал.
function Enter-Trial($d, [int]$pause, [string]$webField = 'inp') {
  $null = Diag-Take
  Key-AltTab; $sw = [Diagnostics.Stopwatch]::StartNew()
  Wait-Until $sw $pause; $real = [int]$sw.Elapsed.TotalMilliseconds
  Key-Probe
  Start-Sleep -Milliseconds 350
  $f = (Ui @('fg'))[0]
  $entered = ($f.title -like "*$($d.win)*")
  $pr = if ($entered) { Read-Probe $d $webField } else { [pscustomobject]@{ char = $null; note = '' } }   # в чужом окне ничего не стираем
  $dg = Diag-Take
  [pscustomobject]@{ fg = $f; entered = $entered; char = $pr.char; note = $pr.note; real = $real; dg = $dg }
}
# Версии программ в ВМ (для записей и отчёта)
function Get-AppVersions {
  G { $v = @{}
      foreach ($kv in @(@('edge', 'C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe'), @('chrome', 'C:\Program Files\Google\Chrome\Application\chrome.exe'), @('firefox', 'C:\Program Files\Mozilla Firefox\firefox.exe'), @('vscode', 'C:\ls\apps\vscode\Code.exe'))) {
        if (Test-Path $kv[1]) { $v[$kv[0]] = [string](Get-Item $kv[1]).VersionInfo.ProductVersion } }
      # -ErrorAction SilentlyContinue: ошибка без остановки в ВМ на хосте (где $ErrorActionPreference = Stop) оборвала бы стенд
      try { $v['notepad'] = [string](Get-AppxPackage Microsoft.WindowsNotepad -ErrorAction SilentlyContinue | Select-Object -First 1).Version } catch { $v['notepad'] = '' }
      try { $os = Get-CimInstance Win32_OperatingSystem -ErrorAction SilentlyContinue; $v['windows'] = "$($os.Caption) $($os.Version)" } catch { $v['windows'] = '' }
      $v }
}
# Секунды процессора всех процессов с такими именами (в ВМ)
function Cpu-Of([string[]]$names) {
  [double](G { param($list) $sum = 0.0; foreach ($p in (Get-Process -Name ($list -split ',') -ErrorAction SilentlyContinue)) { try { $sum += $p.TotalProcessorTime.TotalSeconds } catch { } }; $sum } @($names -join ','))
}
function Browser-Proc([string]$br) { if ($br -eq 'edge') { 'msedge' } elseif ($br -eq 'firefox') { 'firefox' } else { 'chrome' } }

# --- части
# Часть canvas — та же, но страница открыта с ?stand=1-cv: сообщения нарисованы на холсте, программа их текст не отдаёт
# (как Telegram Desktop у владельца 10 декабря), и язык виден только на экране. Записи идут с part=canvas.
# Часть listbox — страница с ?stand=1-lb-cv: то же, и после щелчка по чату фокус стоит на списке сообщений, а не в поле;
# пробная клавиша уходит в поле (страница переносит фокус по первой букве). Так ведёт себя Telegram Desktop после выбора
# чата (вторая проба владельца 10 декабря). Записи идут с part=listbox.
# Часть tall — страница с ?stand=1-cv-gp: сообщения на холсте, под ними пустой блок 392 точки, так что в обычной области
# распознавания (400 точек над полем) букв нет и программа должна распознать область повыше (признак 67108864 в trace).
# Третья проба владельца 11 декабря: в Telegram над полем 6–19 букв. Записи идут с part=tall.
# Часть hidden — страница с ?stand=1-sr: сообщения обычным текстом, у последнего невидимая английская подпись для программ чтения
# с экрана. Ближайшие к полю буквы, отданные программой, в основном латинские, остальной текст на языке чата, и для русского и
# украинского чатов язык по ним не называется (смесь); программа должна спросить экран (признак 134217728 в trace, src=screen) и
# принять его ответ, потому что он совпадает с языком остального текста. Окно Claude владельца 11 декабря. Записи идут с part=hidden.
function Run-Chats([string]$br, [string]$part = 'chats', [string]$mode = '1') {
  $script:ChatPart = $part
  $rnd = New-Object Random ($Seed + 1000 * ([array]::IndexOf(@('edge','chrome','firefox'), $br) + 1))
  Setup-Browser $br $mode "$part-$br"
  # Холодные запуски: браузер запускается заново при работающем агенте; первая же попытка — щелчок по чату.
  # Координаты кнопок — из калибровки первого запуска (окно развёрнуто, страница та же); промах виден по chat=.
  for ($c = 0; $c -lt $ColdStarts; $c++) {
    $to = $Cycle[$c % $Cycle.Count]; $w = @('en','ru','uk' | ? { $_ -ne $to })[$c % 2]
    Start-StandBrowser $br ($ChatUrl + '?stand=' + $mode)
    $null = Set-OutsideLayout $Klid[$w]
    $f = Activate $BrowserWin 1500
    if ($f.title -notlike '*LS-Spike Chat*') { throw "стенд: после перезапуска страница чата не на переднем плане ($($f.exe) [$($f.title)])" }
    $script:CurChat = ''
    Chat-Trial $br $to $PauseMs "$br-cold$($c + 1)" $true $rnd
  }
  $t0 = Get-Date; $cpuB = Cpu-Of @(Browser-Proc $br); $cpuA = Cpu-Of @('ls-agent', 'typoglot'); $n = 0
  foreach ($pause in (@($PauseMs) + @($InfoPauses))) {
    for ($k = 0; $k -lt $Reps * $Cycle.Count; $k++) { Chat-Trial $br (Next-Chat) $pause "$br-p$pause-$($k + 1)" $false $rnd; $n++ }
  }
  # Нагрузка за серию (NFR-04, справочно): секунды процессора браузера и агента
  $sec = ((Get-Date) - $t0).TotalSeconds
  Rec 'load' ([ordered]@{ part='load'; phase='chats'; app=$AppName[$br]; version=$AppVer[$br]; agent=$(if ($App) { 'typoglot --background' } else { 'ls-agent --chat' }); clicks=$n; seconds=[math]::Round($sec, 1)
    browser_cpu_s=[math]::Round((Cpu-Of @(Browser-Proc $br)) - $cpuB, 2); agent_cpu_s=[math]::Round((Cpu-Of @('ls-agent', 'typoglot')) - $cpuA, 2); verified_by='Get-Process в ВМ, TotalProcessorTime до и после' })
  End-Part @(Browser-Proc $br)
}

# controls: ползунок и флажок над перепиской (ADR-039, «Переход внутри окна и элементы, в которые не набирают»).
# Чат открыт, раскладка уже его (её включила функция 2 при открытии). Щелчок по ползунку или флажку с английской подписью
# переносит фокус на элемент, в который не набирают: раскладка меняться не должна, в журнале не должно быть причины switch.
# Затем щелчок обратно в поле сообщения: раскладка та же. Чат en не берётся: подпись у элементов английская, отличия не видно.
function Run-Controls([string]$br) {
  $script:ChatPart = 'controls'
  Setup-Browser $br '1-ct' "controls-$br"
  $langs = @($Cycle | ? { $_ -ne 'en' }); $els = @('sl', 'cb'); $elNote = @{ sl = 'input type=range #sl (ползунок)'; cb = 'input type=checkbox #cb (флажок)' }
  foreach ($rep in 1..($Reps * $langs.Count)) {
    $to = $langs[($rep - 1) % $langs.Count]; $el = $els[[int][math]::Floor(($rep - 1) / $langs.Count) % 2]
    $st = Ensure-WrongStart $to
    $null = Open-Chat $to; Start-Sleep -Milliseconds 600
    $f1 = (Ui @('fg'))[0]
    $null = Diag-Take
    Click-El $el; Start-Sleep -Milliseconds 1000
    $f2 = (Ui @('fg'))[0]; $dg = Diag-Take
    $focus = if ([string]$f2.title -match '\|focus=([a-z]*)') { $Matches[1] } else { '' }
    Click-El 'inp'; Start-Sleep -Milliseconds 800
    $f3 = (Ui @('fg'))[0]; $dg2 = Diag-Take
    $bad = if ($f1.layout -ne $Klid[$to]) { 'раскладка чата не включилась до щелчка по элементу' } elseif ($focus -ne $el) { "щелчок не попал в элемент (фокус [$focus])" } else { '' }
    $switched = (Has-Why $dg.ctx 'switch') -or (Has-Why $dg2.ctx 'switch')
    $ok = (-not $bad) -and ($f2.layout -eq $Klid[$to]) -and ($f3.layout -eq $Klid[$to]) -and (-not $switched)
    Rec 'controls' ([ordered]@{ part='controls'; id="$br-$rep"; app=$AppName[$br]; exe=$f2.exe; version=$AppVer[$br]
      field="$($elNote[$el]) над перепиской $to, рядом английская подпись (chat.html?stand=1-ct)"
      action='щелчок мышью по элементу управления в окне открытого чата, 1 с, затем щелчок в поле сообщения, 0,8 с'; chat=$to; element=$el; focus_after_click=$focus
      start_fixed=$st.fixed; expected_layout=$Klid[$to]; layout_before=$f1.layout; layout_on_control=$f2.layout; layout_back_in_field=$f3.layout; journal_switch=$switched
      valid=(-not $bad); invalid_why=$bad; ok=$ok; context=@($dg.ctx); context_back=@($dg2.ctx); diag=@(@($dg.other) + @($dg2.other))
      verified_by='раскладка — ls-spike fg; элемент с фокусом — заголовок окна страницы (focus=…); причины — журнал программы' })
    "$br controls #$rep`: ok=$ok$(if ($bad) { " НЕДЕЙСТВИТЕЛЬНА ($bad)" }) чат $to элемент $el до $($LangOf[[string]$f1.layout]) на элементе $($LangOf[[string]$f2.layout]) в поле $($LangOf[[string]$f3.layout]) | $(Ctx-Sum $dg.ctx) || $(Ctx-Sum $dg2.ctx)"
  }
  End-Part @(Browser-Proc $br)
}

function Run-Immediate([string]$br) {
  $rnd = New-Object Random ($Seed + 2000 + 100 * ([array]::IndexOf(@('edge','chrome','firefox'), $br) + 1))
  Setup-Browser $br '1' "immediate-$br"
  foreach ($v in $ImmVariants) {
    $lead = [int]($v -split '/')[0]; $gap = [int]($v -split '/')[1]
    for ($k = 0; $k -lt $Reps * $Cycle.Count; $k++) { Imm-Trial $br (Next-Chat) $lead $gap ($ImmWords[$k % $ImmWords.Count]) "$br-$lead-$gap-$($k + 1)" $rnd }
  }
  End-Part @(Browser-Proc $br)
}

# windows: жалоба владельца «язык не меняется при переходе в другое окно». Три окна с текстом на разных языках,
# вход настоящим Alt+Tab с чужой раскладкой, пауза, пробная клавиша.
function Run-Windows {
  $defs = Open-Windows $WinSet
  # Режим раскладки определяется не по Блокноту: ls-spike fg читает там раскладку не того потока (см. ниже).
  $probeWin = @($defs | ? { $_.app -ne 'notepad' })[0]
  $script:LayoutMode = if ($probeWin) { Detect-LayoutMode $probeWin.win } else { 'global' }
  "  раскладка окон: $($script:LayoutMode)"
  $script:AgentExtra = ''
  "  " + (Start-ChatAgent 'windows')
  "  " + (Assert-ChatAlive $defs[0].win)
  foreach ($rep in 1..$Reps) {
    $ti = 0
    foreach ($d in $defs) {
      $w = @('en','ru','uk' | ? { $_ -ne $d.lang })[($rep + $ti) % 2]; $ti++
      $pre = Prepare-Entry $d.win $Klid[$w]
      $e = Enter-Trial $d $PauseMs
      $bad = if (-not $e.entered) { 'Alt+Tab привёл в другое окно' } elseif ($pre.layout -eq $Klid[$d.lang]) { 'начальная раскладка совпала с ожидаемой' } else { '' }
      # В Блокноте раскладку подтверждает только знак: ls-spike fg читает раскладку потока окна верхнего уровня, а набор
      # идёт в другом потоке (прогон chat-smoke.ps1: fg сообщал RU, пробная клавиша давала «s»).
      $layOk = ($d.app -eq 'notepad') -or ($e.fg.layout -eq $Klid[$d.lang])
      $ok = (-not $bad) -and $layOk -and ([string]$e.char -ceq $Probe[$d.lang])
      Rec 'windows' ([ordered]@{ part='windows'; id="$($d.win)-$rep"; app=$AppName[$d.app]; exe=$e.fg.exe; version=$AppVer[$d.app]; field=$d.field; window=$d.win
        action='Alt+Tab из Проводника, пауза, клавиша 0x1F'; pause_ms=$PauseMs; pause_real_ms=$e.real; start_layout=$pre.layout; expected_lang=$d.lang; expected_layout=$Klid[$d.lang]
        observed_layout=$e.fg.layout; expected_char=$Probe[$d.lang]; observed_char=$e.char; note=$e.note; fg_title_ok=$e.entered; focus_class=$e.fg.focus_class
        valid=(-not $bad); invalid_why=$bad; ok=$ok; context=@($e.dg.ctx); diag=@($e.dg.other); verified_by="раскладка — ls-spike fg; знак — $($d.how)" })
      "windows {0}#{1}: ok={2}{3} начало {4} ждали {5} стало {6} знак [{7}] {8}| {9}" -f $d.win, $rep, $ok, $(if ($bad) { " НЕДЕЙСТВИТЕЛЬНА ($bad)" } else { '' }), $LangOf[[string]$pre.layout], $d.lang, $LangOf[[string]$e.fg.layout], $e.char, $e.note, (Ctx-Sum $e.dg.ctx)
    }
  }
  End-Part @('notepad', 'Code', 'chrome', 'msedge', 'firefox')
}

# manual (FR-17): в русском чате человек сам меняет раскладку горячей клавишей и набирает слово; затем
#   same_click — щелчок в том же чате: раскладка остаётся его; return — уход в другое окно и возврат: остаётся его
#   (в другом окне стенд включает третью раскладку, чтобы возврат было видно); other_chat — другой чат: язык чата.
function Run-Manual([string]$br) {
  Setup-Browser $br '1' "manual-$br"
  Mute-InputToast
  $hk = Detect-Hotkey
  "  горячая клавиша смены раскладки: $hk"
  Start-Sleep 6; if (Clear-Toast) { '  уведомление Windows закрыто' }   # если уведомление всё же показано — дать ему уйти
  $field = 'textarea #inp (chat.html, режим стенда)'
  foreach ($rep in 1..$Reps) {
    # Слово после ручной смены каждый повтор набирается в одном и том же чате ru. С правилом «память чата главнее чтения»
    # (ADR-039) три таких слова подряд сделали бы язык этого чата языком ручной раскладки, и с четвёртого повтора часть
    # проверяла бы уже память чата, а не FR-17. Поэтому программа перед каждым повтором запускается заново (память пуста);
    # память чата проверяет часть memory.
    if ($rep -gt 1) { $null = Start-ChatAgent "manual-$br" $script:AgentExtra -Keep }
    $null = Activate $BrowserWin 700
    $null = Open-Chat 'ru'; Start-Sleep -Milliseconds 900
    $fa = (Ui @('fg'))[0]; $null = Diag-Take
    # ручная смена: раскладка должна стать не русской (не языком чата)
    $fm = $fa; $presses = 0
    do { Press-Hotkey $hk; $presses++; $fm = (Ui @('fg'))[0] } while ($fm.layout -eq $RU -and $presses -lt 3)
    $ml = $LangOf[[string]$fm.layout]
    if (-not $ml -or $ml -eq 'ru' -or $fm.title -notlike '*LS-Spike Chat*') {
      Rec 'manual' ([ordered]@{ part='manual'; id="$br-$rep-hand"; step='hand'; app=$AppName[$br]; version=$AppVer[$br]; field=$field; hotkey=$hk; presses=$presses; auto_layout=$fa.layout; observed_layout=$fm.layout; valid=$false; invalid_why='горячая клавиша не дала раскладку, отличную от языка чата'; ok=$false; context=@(); diag=@(); verified_by='ls-spike fg' })
      "$br manual #$rep`: НЕДЕЙСТВИТЕЛЬНА, после $presses нажатий $hk раскладка $($fm.layout)"; continue
    }
    $word = $HandWord[$ml]; $expText = (Render $word $ml) + ' '
    Type-Keys ($word + ' ') 60; Start-Sleep -Milliseconds 600
    $r = Read-Inp 'inp'; $dg = Diag-Take
    $ok = ($r.fg.layout -eq $Klid[$ml]) -and ($r.text -ceq $expText)
    Rec 'manual' ([ordered]@{ part='manual'; id="$br-$rep-hand"; step='hand'; app=$AppName[$br]; exe=$r.fg.exe; version=$AppVer[$br]; field=$field; action="в чате ru: $hk x$presses, слово $word и пробел"; hotkey=$hk; presses=$presses
      auto_layout=$fa.layout; manual_lang=$ml; expected_layout=$Klid[$ml]; observed_layout=$r.fg.layout; expected_text=$expText; observed_text=$r.text; valid=$true; invalid_why=''; ok=$ok; context=@($dg.ctx); diag=@($dg.other)
      verified_by='раскладка — ls-spike fg; текст — заголовок окна страницы (inp=…)' })
    "$br manual #$rep hand: ok=$ok после чата ru авто $($LangOf[[string]$fa.layout]), рукой $ml, текст [$($r.text)] | $(Ctx-Sum $dg.ctx)"
    $base = $r.text

    # same_click: щелчок в поле того же чата; ждём повторное чтение (250 мс) и ещё одно (600 мс)
    Click-El 'inp'; Start-Sleep -Milliseconds 1300
    $f1 = (Ui @('fg'))[0]; Key-Probe; Start-Sleep -Milliseconds 350
    $r = Read-Inp 'inp'; $dg = Diag-Take
    $got = if ($r.text.Length -gt $base.Length) { $r.text.Substring($base.Length) } else { '' }
    $bad = if ($r.fg.title -notlike '*LS-Spike Chat*' -or $f1.title -notlike '*LS-Spike Chat*') { "впереди другое окно ($($r.fg.exe) [$($r.fg.title)])" } else { '' }
    $ok = (-not $bad) -and ($f1.layout -eq $Klid[$ml]) -and ($r.fg.layout -eq $Klid[$ml]) -and ($got -ceq $Probe[$ml])
    Rec 'manual' ([ordered]@{ part='manual'; id="$br-$rep-same_click"; step='same_click'; app=$AppName[$br]; exe=$r.fg.exe; version=$AppVer[$br]; field=$field; action='щелчок мышью в поле того же чата, 1,3 с, клавиша 0x1F'; manual_lang=$ml
      expected_layout=$Klid[$ml]; observed_layout=$r.fg.layout; layout_before_key=$f1.layout; expected_char=$Probe[$ml]; observed_char=$got; chat_after=(Title-Chat $r.fg.title); valid=(-not $bad); invalid_why=$bad; ok=$ok; context=@($dg.ctx); diag=@($dg.other)
      verified_by='раскладка — ls-spike fg; знак — заголовок окна страницы (inp=…)' })
    if ($bad) { $null = Clear-Toast; $null = Activate $BrowserWin 900 }
    "$br manual #$rep same_click: ok=$ok$(if ($bad) { " НЕДЕЙСТВИТЕЛЬНА ($bad)" }) раскладка $($LangOf[[string]$r.fg.layout]) знак [$got] | $(Ctx-Sum $dg.ctx)"
    $base = $r.text

    # return: фокус в Проводник (там третья раскладка), обратно настоящим Alt+Tab
    $third = @('en','ru','uk' | ? { $_ -ne 'ru' -and $_ -ne $ml })[0]
    $pre = Set-OutsideLayout $Klid[$third]; $null = Diag-Take
    Key-AltTab; $sw = [Diagnostics.Stopwatch]::StartNew(); Wait-Until $sw $PauseMs; $real = [int]$sw.Elapsed.TotalMilliseconds
    Key-Probe; Start-Sleep -Milliseconds 350
    $r = Read-Inp 'inp'; $dg = Diag-Take
    $back = ($r.fg.title -like '*LS-Spike Chat*')
    $got = if ($r.text.Length -gt $base.Length) { $r.text.Substring($base.Length) } else { '' }
    $bad = if (-not $back) { 'Alt+Tab привёл в другое окно' } else { '' }
    $ok = (-not $bad) -and ($r.fg.layout -eq $Klid[$ml]) -and ($got -ceq $Probe[$ml])
    Rec 'manual' ([ordered]@{ part='manual'; id="$br-$rep-return"; step='return'; app=$AppName[$br]; exe=$r.fg.exe; version=$AppVer[$br]; field=$field; action='в Проводник и обратно (Alt+Tab), пауза, клавиша 0x1F'; manual_lang=$ml; pause_ms=$PauseMs; pause_real_ms=$real
      outside_layout=$pre.layout; expected_layout=$Klid[$ml]; observed_layout=$r.fg.layout; expected_char=$Probe[$ml]; observed_char=$got; chat_after=(Title-Chat $r.fg.title); valid=(-not $bad); invalid_why=$bad; ok=$ok; context=@($dg.ctx); diag=@($dg.other)
      verified_by='раскладка — ls-spike fg; знак — заголовок окна страницы (inp=…)' })
    "$br manual #$rep return: ok=$ok$(if ($bad) { " НЕДЕЙСТВИТЕЛЬНА ($bad)" }) снаружи $third, стало $($LangOf[[string]$r.fg.layout]) знак [$got] | $(Ctx-Sum $dg.ctx)"
    if (-not $back) { $null = Activate $BrowserWin 900 }

    # other_chat: другой чат (язык не чата ru и не ручной раскладки) — ручной выбор забыт, включается язык переписки
    $f0 = (Ui @('fg'))[0]; $xy = Geo-Point $third; $null = Diag-Take
    Mouse-Click $xy[0] $xy[1]; $sw = [Diagnostics.Stopwatch]::StartNew(); Wait-Until $sw $PauseMs; $real = [int]$sw.Elapsed.TotalMilliseconds
    Key-Probe; Start-Sleep -Milliseconds 350
    $r = Read-Inp 'inp'; $dg = Diag-Take
    $now = Title-Chat $r.fg.title; $script:CurChat = $now
    $bad = if ($now -ne $third) { 'щелчок не открыл нужный чат' } elseif ($f0.layout -eq $Klid[$third]) { 'начальная раскладка совпала с ожидаемой' } else { '' }
    $ok = (-not $bad) -and ($r.fg.layout -eq $Klid[$third]) -and ($r.text -ceq $Probe[$third])
    Rec 'manual' ([ordered]@{ part='manual'; id="$br-$rep-other_chat"; step='other_chat'; app=$AppName[$br]; exe=$r.fg.exe; version=$AppVer[$br]; field=$field; action='щелчок мышью по кнопке другого чата, пауза, клавиша 0x1F'; manual_lang=$ml; to_chat=$third; pause_ms=$PauseMs; pause_real_ms=$real
      start_layout=$f0.layout; expected_layout=$Klid[$third]; observed_layout=$r.fg.layout; expected_char=$Probe[$third]; observed_char=$r.text; chat_after=$now; valid=(-not $bad); invalid_why=$bad; ok=$ok; context=@($dg.ctx); diag=@($dg.other)
      verified_by='раскладка — ls-spike fg; знак и открытый чат — заголовок окна страницы (inp=…, chat=…)' })
    "$br manual #$rep other_chat: ok=$ok$(if ($bad) { " НЕДЕЙСТВИТЕЛЬНА ($bad)" }) чат $third, стало $($LangOf[[string]$r.fg.layout]) знак [$($r.text)] | $(Ctx-Sum $dg.ctx)"
    if ($now -ne $third) { $null = Calibrate-Geo }
  }
  End-Part @(Browser-Proc $br)
}

# memory (ADR-039, «Память чата главнее чтения»; решение владельца 13 декабря). В чате языка A человек сам меняет
# раскладку на X и набирает три слова на X. Затем:
#   typed  — слова набраны как есть, раскладка осталась X;
#   away   — щелчок по чату B (язык не A и не X): включается язык его переписки, B;
#   back   — щелчок обратно по чату A: раскладка должна стать X, а не A, в журнале src=chat_memory;
#   window — уход в Проводник (там включается раскладка B) и возврат Alt+Tab: снова X.
# Каждый четвёртый повтор контрольный: слов два, памяти чата нет, и в шагах back и window действует чтение (язык A,
# записи src=chat_memory в журнале быть не должно). Чат A идёт по кругу ru, uk, en; X — первая раскладка после A по
# горячей клавише. Программа перед каждым повтором запускается заново: память повтора пустая.
# Слова — настоящие слова своего языка, записаны клавишами US-раскладки (привет завтра когда; привіт тільки після);
# что программа засчитывает их языку раскладки, проверяет тест crates/sim/tests/stand.rs.
$MemWords = @{ en=@('hello','tomorrow','thanks'); ru=@('ghbdtn','pfdnhf','rjulf'); uk=@('ghbdsn','nskmrb','gsckz') }
function Run-Memory([string]$br) {
  Setup-Browser $br '1' "memory-$br"
  Mute-InputToast
  $hk = Detect-Hotkey
  "  горячая клавиша смены раскладки: $hk"
  Start-Sleep 6; if (Clear-Toast) { '  уведомление Windows закрыто' }
  $field = 'textarea #inp (chat.html, режим стенда, интерфейс английский)'
  $three = @('ru', 'uk', 'en')
  foreach ($rep in 1..$Reps) {
    if ($rep -gt 1) { $null = Start-ChatAgent "memory-$br" $script:AgentExtra -Keep }
    $a = $three[($rep - 1) % 3]; $count = if ($rep % 4 -eq 0) { 2 } else { 3 }
    $null = Activate $BrowserWin 700
    if ($script:CurChat -eq $a) { $null = Open-Chat (@($three | ? { $_ -ne $a })[0]); Start-Sleep -Milliseconds 900 }
    $null = Open-Chat $a; Start-Sleep -Milliseconds 900
    $fa = (Ui @('fg'))[0]; $null = Diag-Take
    # ручная смена: раскладка должна стать не языком чата
    $fm = $fa; $presses = 0
    if ($fa.layout -eq $Klid[$a]) { do { Press-Hotkey $hk; $presses++; $fm = (Ui @('fg'))[0] } while ($fm.layout -eq $Klid[$a] -and $presses -lt 3) }
    $x = $LangOf[[string]$fm.layout]
    $bad = if ($fa.layout -ne $Klid[$a]) { 'язык чата не включился до ручной смены' } elseif (-not $x -or $x -eq $a -or $fm.title -notlike '*LS-Spike Chat*') { 'горячая клавиша не дала раскладку, отличную от языка чата' } else { '' }
    if ($bad) {
      Rec 'memory' ([ordered]@{ part='memory'; id="$br-$rep-typed"; step='typed'; app=$AppName[$br]; version=$AppVer[$br]; field=$field; chat=$a; words=$count; hotkey=$hk; presses=$presses; auto_layout=$fa.layout; observed_layout=$fm.layout; valid=$false; invalid_why=$bad; ok=$false; context=@(); diag=@(); verified_by='ls-spike fg' })
      "$br memory #$rep`: НЕДЕЙСТВИТЕЛЬНА ($bad), чат $a, раскладка до $($fa.layout), после $presses нажатий $hk $($fm.layout)"; continue
    }
    $b = @($three | ? { $_ -ne $a -and $_ -ne $x })[0]
    $exp = if ($count -ge 3) { $x } else { $a }
    $words = @($MemWords[$x] | Select-Object -First $count); $expText = (@($words | % { Render $_ $x }) -join ' ') + ' '
    foreach ($w in $words) { Type-Keys ($w + ' ') 60; Start-Sleep -Milliseconds 300 }
    Start-Sleep -Milliseconds 400
    $r = Read-Inp 'inp'; $dg = Diag-Take
    $ok = ($r.fg.layout -eq $Klid[$x]) -and ($r.text -ceq $expText)
    Rec 'memory' ([ordered]@{ part='memory'; id="$br-$rep-typed"; step='typed'; app=$AppName[$br]; exe=$r.fg.exe; version=$AppVer[$br]; field=$field; action="в чате $a`: $hk x$presses, $count слова на $x через пробел"; chat=$a; words=$count; hotkey=$hk; presses=$presses
      auto_layout=$fa.layout; typed_lang=$x; expected_layout=$Klid[$x]; observed_layout=$r.fg.layout; expected_text=$expText; observed_text=$r.text; valid=$true; invalid_why=''; ok=$ok; context=@($dg.ctx); diag=@($dg.other)
      verified_by='раскладка — ls-spike fg; текст — заголовок окна страницы (inp=…)' })
    "$br memory #$rep typed: ok=$ok чат $a, рукой $x, слов $count, текст [$($r.text)] | $(Ctx-Sum $dg.ctx)"
    if (-not $ok) { continue }   # слова не набрались как есть: дальше проверять нечего, повтор засчитан как сбой

    # away: другой чат (язык не A и не X) — включается язык его переписки
    $xy = Geo-Point $b; $null = Diag-Take
    Mouse-Click $xy[0] $xy[1]; $sw = [Diagnostics.Stopwatch]::StartNew(); Wait-Until $sw $PauseMs; $real = [int]$sw.Elapsed.TotalMilliseconds
    Key-Probe; Start-Sleep -Milliseconds 350
    $r = Read-Inp 'inp'; $dg = Diag-Take
    $now = Title-Chat $r.fg.title; $script:CurChat = $now
    $bad = if ($now -ne $b) { 'щелчок не открыл нужный чат' } else { '' }
    $ok = (-not $bad) -and ($r.fg.layout -eq $Klid[$b]) -and ($r.text -ceq $Probe[$b])
    Rec 'memory' ([ordered]@{ part='memory'; id="$br-$rep-away"; step='away'; app=$AppName[$br]; exe=$r.fg.exe; version=$AppVer[$br]; field=$field; action='щелчок мышью по кнопке другого чата, пауза, клавиша 0x1F'; chat=$a; words=$count; typed_lang=$x; to_chat=$b; pause_ms=$PauseMs; pause_real_ms=$real
      start_layout=$Klid[$x]; expected_layout=$Klid[$b]; observed_layout=$r.fg.layout; expected_char=$Probe[$b]; observed_char=$r.text; chat_after=$now; valid=(-not $bad); invalid_why=$bad; ok=$ok; context=@($dg.ctx); diag=@($dg.other)
      verified_by='раскладка — ls-spike fg; знак и открытый чат — заголовок окна страницы (inp=…, chat=…)' })
    "$br memory #$rep away: ok=$ok$(if ($bad) { " НЕДЕЙСТВИТЕЛЬНА ($bad)" }) чат $b, стало $($LangOf[[string]$r.fg.layout]) знак [$($r.text)] | $(Ctx-Sum $dg.ctx)"
    if ($now -ne $b) { $null = Calibrate-Geo; continue }

    # back: обратно в чат A. Три слова на X — раскладка X по памяти чата; два слова — язык переписки A.
    Start-Sleep -Milliseconds 700   # повторные чтения после прошлого щелчка закончились
    $f0 = (Ui @('fg'))[0]; $xy = Geo-Point $a; $null = Diag-Take
    Mouse-Click $xy[0] $xy[1]; $sw = [Diagnostics.Stopwatch]::StartNew(); Wait-Until $sw $PauseMs; $real = [int]$sw.Elapsed.TotalMilliseconds
    Key-Probe; Start-Sleep -Milliseconds 350
    $r = Read-Inp 'inp'; $dg = Diag-Take
    $now = Title-Chat $r.fg.title; $script:CurChat = $now
    $mem = @(@($dg.ctx) | ? { $_.src -eq 'chat_memory' }).Count -gt 0
    $bad = if ($now -ne $a) { 'щелчок не открыл нужный чат' } elseif ($f0.layout -eq $Klid[$exp]) { 'начальная раскладка совпала с ожидаемой' } else { '' }
    $ok = (-not $bad) -and ($r.fg.layout -eq $Klid[$exp]) -and ($r.text -ceq $Probe[$exp]) -and ($mem -eq ($count -ge 3))
    Rec 'memory' ([ordered]@{ part='memory'; id="$br-$rep-back"; step='back'; app=$AppName[$br]; exe=$r.fg.exe; version=$AppVer[$br]; field=$field; action='щелчок мышью по кнопке прежнего чата, пауза, клавиша 0x1F'; chat=$a; words=$count; typed_lang=$x; from_chat=$b; pause_ms=$PauseMs; pause_real_ms=$real
      start_layout=$f0.layout; expected_lang=$exp; expected_layout=$Klid[$exp]; observed_layout=$r.fg.layout; expected_char=$Probe[$exp]; observed_char=$r.text; expected_chat_memory=($count -ge 3); journal_chat_memory=$mem; chat_after=$now
      valid=(-not $bad); invalid_why=$bad; ok=$ok; context=@($dg.ctx); diag=@($dg.other)
      verified_by='раскладка — ls-spike fg; знак и открытый чат — заголовок окна страницы (inp=…, chat=…); источник решения — журнал программы (src)' })
    "$br memory #$rep back: ok=$ok$(if ($bad) { " НЕДЕЙСТВИТЕЛЬНА ($bad)" }) чат $a, слов $count, ждали $exp, стало $($LangOf[[string]$r.fg.layout]) знак [$($r.text)] память чата в журнале: $mem | $(Ctx-Sum $dg.ctx)"
    if ($now -ne $a) { $null = Calibrate-Geo; continue }
    $base = $r.text

    # window: фокус в Проводник (там раскладка B), обратно настоящим Alt+Tab — раскладка та же, что в шаге back
    $pre = Set-OutsideLayout $Klid[$b]; $null = Diag-Take
    Key-AltTab; $sw = [Diagnostics.Stopwatch]::StartNew(); Wait-Until $sw $PauseMs; $real = [int]$sw.Elapsed.TotalMilliseconds
    Key-Probe; Start-Sleep -Milliseconds 350
    $r = Read-Inp 'inp'; $dg = Diag-Take
    $back = ($r.fg.title -like '*LS-Spike Chat*')
    $got = if ($r.text.Length -gt $base.Length) { $r.text.Substring($base.Length) } else { '' }
    $mem = @(@($dg.ctx) | ? { $_.src -eq 'chat_memory' }).Count -gt 0
    $bad = if (-not $back) { 'Alt+Tab привёл в другое окно' } else { '' }
    $ok = (-not $bad) -and ($r.fg.layout -eq $Klid[$exp]) -and ($got -ceq $Probe[$exp]) -and ($mem -eq ($count -ge 3))
    Rec 'memory' ([ordered]@{ part='memory'; id="$br-$rep-window"; step='window'; app=$AppName[$br]; exe=$r.fg.exe; version=$AppVer[$br]; field=$field; action='в Проводник и обратно (Alt+Tab), пауза, клавиша 0x1F'; chat=$a; words=$count; typed_lang=$x; pause_ms=$PauseMs; pause_real_ms=$real
      outside_layout=$pre.layout; expected_lang=$exp; expected_layout=$Klid[$exp]; observed_layout=$r.fg.layout; expected_char=$Probe[$exp]; observed_char=$got; expected_chat_memory=($count -ge 3); journal_chat_memory=$mem; chat_after=(Title-Chat $r.fg.title)
      valid=(-not $bad); invalid_why=$bad; ok=$ok; context=@($dg.ctx); diag=@($dg.other)
      verified_by='раскладка — ls-spike fg; знак — заголовок окна страницы (inp=…); источник решения — журнал программы (src)' })
    "$br memory #$rep window: ok=$ok$(if ($bad) { " НЕДЕЙСТВИТЕЛЬНА ($bad)" }) снаружи $b, ждали $exp, стало $($LangOf[[string]$r.fg.layout]) знак [$got] память чата в журнале: $mem | $(Ctx-Sum $dg.ctx)"
    if (-not $back) { $null = Activate $BrowserWin 900 }
  }
  End-Part @(Browser-Proc $br)
}

# password (FR-08): страница чата с полем пароля под русской перепиской (chat.html?stand=pw-ru), фокус в поле пароля.
# Вход в окно с чужой раскладкой (EN или UK), 1 с: раскладка не меняется, в журнале причина password, чтений нет.
# Значение поля пароля — пробный знак стенда (вымышленное), видно в заголовке страницы как pw=….
function Run-Password([string]$br) {
  Setup-Browser $br 'pw-ru' "password-$br"
  Click-El 'pw'; Start-Sleep -Milliseconds 500     # калибровка увела фокус со страницы: возвращаем его в поле пароля
  $d = @{ kind='web'; win=$BrowserWin }
  foreach ($rep in 1..$Reps) {
    $w = @('en', 'uk')[$rep % 2]
    $pre = Prepare-Entry $BrowserWin $Klid[$w]
    $e = Enter-Trial $d 1000 'pw'
    $pwLine = Has-Why $e.dg.ctx 'password'; $reads = @($e.dg.ctx | ? { $_.status -eq 'read' }).Count
    $bad = if (-not $e.entered) { 'Alt+Tab привёл в другое окно' } else { '' }
    $ok = (-not $bad) -and ($e.fg.layout -eq $Klid[$w]) -and ([string]$e.char -ceq $Probe[$w]) -and $pwLine -and ($reads -eq 0)
    Rec 'password' ([ordered]@{ part='password'; id="$br-$rep"; app=$AppName[$br]; exe=$e.fg.exe; version=$AppVer[$br]; field='input type=password #pw под перепиской ru (chat.html?stand=pw-ru, значение тестовое)'
      action='Alt+Tab из Проводника в окно с фокусом в поле пароля, 1 с, клавиша 0x1F'; pause_ms=1000; pause_real_ms=$e.real; start_layout=$pre.layout; expected_layout=$Klid[$w]; observed_layout=$e.fg.layout
      expected_char=$Probe[$w]; observed_char=$e.char; journal_password=$pwLine; journal_reads=$reads; valid=(-not $bad); invalid_why=$bad; ok=$ok; context=@($e.dg.ctx); diag=@($e.dg.other)
      verified_by='раскладка — ls-spike fg; знак — заголовок окна страницы (pw=…); причина — журнал агента' })
    "$br password #$rep`: ok=$ok$(if ($bad) { " НЕДЕЙСТВИТЕЛЬНА ($bad)" }) начало $w стало $($LangOf[[string]$e.fg.layout]) знак [$($e.char)] password=$pwLine чтений=$reads | $(Ctx-Sum $e.dg.ctx)"
  }
  End-Part @(Browser-Proc $br)
}

# editor: путь через распознавание с экрана. VS Code с русским текстом, специальные возможности выключены: ждём src=screen.
# Нет распознавателя с кириллицей (c-ocr.ps1 -ListOnly) — запись skipped, это не сбой программы.
function Run-Editor {
  G { New-Item -ItemType Directory -Force C:\ls\ocr | Out-Null; Remove-Item C:\ls\ocr-last.json -ErrorAction SilentlyContinue }
  Copy-Item -ToSession (Sess) -Path (Join-Path $PSScriptRoot 'c-ocr.ps1') -Destination 'C:\ls\ocr\c-ocr.ps1' -Force
  $null = & "$VmDir\guest-ui.ps1" -Exe powershell.exe -Arguments '-NoProfile -ExecutionPolicy Bypass -File C:\ls\ocr\c-ocr.ps1 -Name list -ListOnly' -Wait -TimeoutSec 120
  $j = [string](G { if (Test-Path C:\ls\ocr-last.json) { [IO.File]::ReadAllText('C:\ls\ocr-last.json', [Text.Encoding]::UTF8) } else { '' } })
  $recs = @(); if ($j) { $recs = @(($j | ConvertFrom-Json).available_recognizer_languages) }
  $cyr = @($recs | ? { $_ -match '^(ru|uk|be|bg|mk|sr-Cyrl|kk)' })
  "editor: распознаватели в ВМ: $($recs -join ', ')"
  if (-not $cyr.Count) {
    Rec 'editor' ([ordered]@{ part='editor'; id='skipped'; app=$AppName['vscode']; version=$AppVer['vscode']; field=$WinDef['vru'].field; skipped='no recognizer'; recognizers=@($recs); valid=$false; invalid_why='в ВМ нет распознавателя с кириллицей'; ok=$false; context=@(); diag=@(); verified_by='c-ocr.ps1 -ListOnly (OcrEngine.AvailableRecognizerLanguages)' })
    'editor: skipped: no recognizer'; return
  }
  $defs = Open-Windows @('vru'); $d = $defs[0]
  $script:LayoutMode = Detect-LayoutMode $d.win
  $script:AgentExtra = ''
  "  " + (Start-ChatAgent 'editor')
  "  " + (Assert-ChatAlive $d.win)
  foreach ($rep in 1..$Reps) {
    $w = @('en', 'uk')[$rep % 2]
    $pre = Prepare-Entry $d.win $Klid[$w]
    $e = Enter-Trial $d $EditorPauseMs
    $sw = @($e.dg.ctx | ? { $_.why -eq 'switch' }); $screen = @($sw | ? { $_.src -eq 'screen' }).Count -gt 0
    $bad = if (-not $e.entered) { 'Alt+Tab привёл в другое окно' } else { '' }
    $ok = (-not $bad) -and ($e.fg.layout -eq $RU) -and ([string]$e.char -ceq $Probe['ru'])
    Rec 'editor' ([ordered]@{ part='editor'; id="vscode-$rep"; app=$AppName['vscode']; exe=$e.fg.exe; version=$AppVer['vscode']; field=$d.field; window=$d.win; action='Alt+Tab из Проводника, пауза, клавиша 0x1F'
      pause_ms=$EditorPauseMs; pause_real_ms=$e.real; start_layout=$pre.layout; expected_lang='ru'; expected_layout=$RU; observed_layout=$e.fg.layout; expected_char=$Probe['ru']; observed_char=$e.char; note=$e.note
      src_screen=$screen; recognizers=@($recs); valid=(-not $bad); invalid_why=$bad; ok=$ok; context=@($e.dg.ctx); diag=@($e.dg.other); verified_by="раскладка — ls-spike fg; знак — $($d.how); источник языка — журнал агента (src)" })
    "editor #$rep`: ok=$ok$(if ($bad) { " НЕДЕЙСТВИТЕЛЬНА ($bad)" }) начало $w стало $($LangOf[[string]$e.fg.layout]) знак [$($e.char)] src=screen:$screen | $(Ctx-Sum $e.dg.ctx)"
  }
  End-Part @('Code')
}

# load (NFR-04, справочно): те же щелчки по чатам без агента и с агентом (--chat) в только что запущенном браузере,
# затем 30 с без ввода. Секунды процессора браузера и агента — цена чтения дерева элементов.
function Run-Load([string]$br) {
  Stop-LsAgent; Stop-Procs @('notepad', 'Code', 'KeePassXC'); Ensure-Other
  $null = Start-ChatBrowser $br '1'
  "  " + (Calibrate-Geo)
  $script:LayoutMode = Detect-LayoutMode $BrowserWin
  $script:DiagName = ''; $script:AgentArgs = ''
  foreach ($phase in 'no_agent', 'agent') {
    if ($phase -eq 'agent') { $script:AgentExtra = ''; "  " + (Start-ChatAgent "load-$br"); $null = Activate $BrowserWin 800 }
    $t0 = Get-Date; $cpuB = Cpu-Of @(Browser-Proc $br); $cpuA = Cpu-Of @('ls-agent', 'typoglot')
    for ($k = 0; $k -lt $LoadClicks; $k++) { $to = Next-Chat; Click-El $to; $script:CurChat = $to; Start-Sleep -Milliseconds 600; Key-Probe; Start-Sleep -Milliseconds 750 }
    $sec = ((Get-Date) - $t0).TotalSeconds
    $o = [ordered]@{ part='load'; phase=$phase; app=$AppName[$br]; version=$AppVer[$br]; agent=$(if ($phase -eq 'agent') { 'ls-agent --chat' } else { 'не запущен' }); clicks=$LoadClicks; seconds=[math]::Round($sec, 1)
      browser_cpu_s=[math]::Round((Cpu-Of @(Browser-Proc $br)) - $cpuB, 2); agent_cpu_s=[math]::Round((Cpu-Of @('ls-agent', 'typoglot')) - $cpuA, 2); verified_by='Get-Process в ВМ, TotalProcessorTime до и после' }
    Rec 'load' $o
    "$br load $phase`: щелчков $LoadClicks за $($o['seconds']) с; процессор браузера $($o['browser_cpu_s']) с, агента $($o['agent_cpu_s']) с"
  }
  $t0 = Get-Date; $cpuB = Cpu-Of @(Browser-Proc $br); $cpuA = Cpu-Of @('ls-agent', 'typoglot')
  Start-Sleep 30
  $o = [ordered]@{ part='load'; phase='idle'; app=$AppName[$br]; version=$AppVer[$br]; agent=$(if ($App) { 'typoglot --background' } else { 'ls-agent --chat' }); clicks=0; seconds=[math]::Round(((Get-Date) - $t0).TotalSeconds, 1)
    browser_cpu_s=[math]::Round((Cpu-Of @(Browser-Proc $br)) - $cpuB, 2); agent_cpu_s=[math]::Round((Cpu-Of @('ls-agent', 'typoglot')) - $cpuA, 2); verified_by='Get-Process в ВМ, TotalProcessorTime до и после' }
  Rec 'load' $o
  "$br load idle: $($o['seconds']) с без ввода; процессор браузера $($o['browser_cpu_s']) с, агента $($o['agent_cpu_s']) с"
  End-Part @(Browser-Proc $br)
}

# word (функция 1, короткая проверка): пустой документ Блокнота, вход в окно с английской раскладкой, слово «привет»,
# набранное латинскими клавишами (ghbdtn), и пробел. После Ctrl+S в файле должно быть «привет ». Документ пустой, чтобы
# функция 2 при входе язык не выбирала (читать нечего) и раскладка осталась английской.
function Run-Word {
  $file = 'C:\ls\f1-empty.txt'; $win = 'f1-empty.txt'; $want = (Render 'ghbdtn' 'ru') + ' '
  Stop-LsAgent; Stop-Procs @('notepad', 'Code', 'chrome', 'msedge', 'firefox', 'KeePassXC'); Start-Sleep 2; Ensure-Other
  G { Get-ChildItem 'C:\Users\*\AppData\Local\Packages\Microsoft.WindowsNotepad_*\LocalState' -Directory -ErrorAction SilentlyContinue | % { Remove-Item (Join-Path $_.FullName 'TabState\*'), (Join-Path $_.FullName 'WindowState\*') -Recurse -Force -ErrorAction SilentlyContinue } }
  Write-GuestFile $file ''
  Open-Notepad $file
  $f = Activate $win 800
  if ($f.title -notlike "*$win*") { throw "стенд: окно «$win» не найдено (впереди $($f.exe) [$($f.title)])" }
  if ($f.focus_class -ne 'RichEditD2DPT') { throw "стенд: в Блокноте фокус не в поле документа ($($f.focus_class))" }
  $script:LayoutMode = 'global'; $script:AgentExtra = ''
  "  " + (Start-ChatAgent 'word')
  foreach ($rep in 1..$WordReps) {
    $dirty = FileText $file
    $pre = Prepare-Entry $win $EN
    $null = Diag-Take
    Key-AltTab; Start-Sleep -Milliseconds 1200
    $f = (Ui @('fg'))[0]; $entered = ($f.title -like "*$win*")
    $text = $null
    if ($entered) {
      Type-Keys 'ghbdtn ' 80; Start-Sleep -Milliseconds 1200
      Key-Ctrl 's'; Start-Sleep -Milliseconds 800
      $text = Read-FileStable $file
    }
    $dg = Diag-Take
    $bad = if (-not $entered) { 'Alt+Tab привёл в другое окно' } elseif ($pre.layout -ne $EN) { 'начальная раскладка не английская' } elseif ($dirty) { 'документ не пуст перед попыткой' } else { '' }
    $ok = (-not $bad) -and ([string]$text -ceq $want)
    Rec 'word' ([ordered]@{ part='word'; id="notepad-$rep"; app=$AppName['notepad']; exe=$f.exe; version=$AppVer['notepad']; field='документ f1-empty.txt (RichEditD2DPT), пустой'; window=$win
      action='Alt+Tab из Проводника, клавиши ghbdtn и пробел с паузой 80 мс, Ctrl+S'; start_layout=$pre.layout; keys='ghbdtn + пробел'; expected_text=$want; observed_text=$text
      valid=(-not $bad); invalid_why=$bad; ok=$ok; context=@($dg.ctx); diag=@($dg.other); verified_by='текст — файл после Ctrl+S; решения — журнал программы' })
    "word #$rep`: ok=$ok$(if ($bad) { " НЕДЕЙСТВИТЕЛЬНА ($bad)" }) начало $($LangOf[[string]$pre.layout]) в файле [$text] | $($dg.other -join ' ') | $(Ctx-Sum $dg.ctx)"
    if ($entered) { Key-Ctrl 'a'; Start-Sleep -Milliseconds 150; Send-Scan ([byte[]](0xE0,0x53,0xE0,0xD3)); Start-Sleep -Milliseconds 200; Key-Ctrl 's'; Start-Sleep -Milliseconds 700 }
  }
  End-Part @('notepad')
}

# --- запуск
Start-Helper
if ($CopyAgent) {
  Stop-LsAgent
  Copy-Item -ToSession (Sess) -Path $CopyAgent -Destination 'C:\ls\ls-agent.exe' -Force
  "ls-agent.exe скопирован в ВМ из $CopyAgent"
}
if ($CopyApp) {
  if (-not $App) { throw 'стенд: -CopyApp без -App (путь программы в госте)' }
  Stop-LsAgent
  G { param($p) New-Item -ItemType Directory -Force (Split-Path $p) | Out-Null } @($App)
  Copy-Item -ToSession (Sess) -Path $CopyApp -Destination $App -Force
  "программа скопирована в ВМ: $App из $CopyApp"
}
$AgentSha = [string](G { param($p) (Get-FileHash $p).Hash } @($(if ($App) { $App } else { 'C:\ls\ls-agent.exe' })))
$AppVer = Get-AppVersions
G { New-Item -ItemType Directory -Force C:\ls\pages | Out-Null }
Copy-Item -ToSession (Sess) -Path (Join-Path $Repo 'spikes\pages\chat.html') -Destination 'C:\ls\pages\chat.html' -Force
"chat-vm: прогон $RunId, метка $Tag, части $($Parts -join ','); $(if ($App) { "программа $App" } else { 'агент' }): коммит $Commit, sha256 $AgentSha"
"программы в ВМ: Edge $($AppVer['edge']), Chrome $($AppVer['chrome']), Firefox $($AppVer['firefox']), VS Code $($AppVer['vscode']), Блокнот $($AppVer['notepad']); $($AppVer['windows'])"
# Уведомление Windows с вопросом из снимка (в m4-apps висит вопрос о закреплении Firefox) закрывает поле сообщения и
# в Edge, и в Chrome: его убирают один раз до частей, а не только перед запуском Firefox.
if (Close-ConsentToast) { 'уведомление Windows с вопросом закрыто перед прогоном' }
foreach ($part in $Parts) {
  $tp = Get-Date
  switch ($part) {
    'chats'     { foreach ($b in $Browsers) { Run-Chats $b } }
    'canvas'    { foreach ($b in $Browsers) { Run-Chats $b 'canvas' '1-cv' } }
    'listbox'   { foreach ($b in $Browsers) { Run-Chats $b 'listbox' '1-lb-cv' } }
    'tall'      { foreach ($b in $Browsers) { Run-Chats $b 'tall' '1-cv-gp' } }
    'hidden'    { foreach ($b in $Browsers) { Run-Chats $b 'hidden' '1-sr' } }
    'controls'  { foreach ($b in $Browsers) { Run-Controls $b } }
    'immediate' { foreach ($b in $Browsers) { Run-Immediate $b } }
    'windows'   { Run-Windows }
    'manual'    { foreach ($b in $Browsers) { Run-Manual $b } }
    'memory'    { foreach ($b in $Browsers) { Run-Memory $b } }
    'password'  { foreach ($b in $Browsers) { Run-Password $b } }
    'editor'    { Run-Editor }
    'load'      { foreach ($b in $Browsers) { Run-Load $b } }
    'word'      { Run-Word }
    default     { throw "стенд: неизвестная часть '$part' (есть: chats, canvas, listbox, tall, hidden, controls, immediate, windows, manual, memory, password, editor, load, word)" }
  }
  "часть {0}: готово за {1:n1} мин" -f $part, ((Get-Date) - $tp).TotalMinutes
}
Stop-LsAgent
& "$PSScriptRoot\chat-vm-report.ps1" -Tag $Tag -PauseMs $PauseMs -SummaryOnly

# --- после прогона (по желанию): снимок восстановлен, ВМ выключена — как записано в прежних отчётах
if ($Finish) {
  if ($script:S) { Remove-PSSession $script:S -ErrorAction SilentlyContinue; $script:S = $null }
  & "$VmDir\checkpoint.ps1" -Restore $Snapshot
  Stop-VM -Name $VmName -TurnOff -Force
  "ВМ $VmName`: снимок $Snapshot восстановлен, ВМ выключена"
}
