# Раунд 3, B4: сценарии а–е в новых программах. Агент: postfocus, scan, пауза 3 мс, защита del (выбрана по С6: те же 100 % на подсказке, быстрее pass и без сбоя на пакете).
# Нажатия — Hyper-V (Msvm_Keyboard). Результат подтверждается независимо от агента (способ — в каждой записи: файл после Ctrl+S, буфер обмена внутри ВМ, ls-spike read, снимок).
# Использование: c-b4.ps1 -Apps npp,sublime,kate,lo,obsidian,wtps,wtcmd,explorer,start [-Out c-b4.jsonl]
param([string[]]$Apps = @('npp'), [string]$Out = 'c-b4.jsonl', [string]$Guard = 'del')
. "$PSScriptRoot\c-lib.ps1"
$null = & "$VmDir\guest.ps1" -CopyFrom (Join-Path $PSScriptRoot 'c-clip.ps1') -CopyTo C:\ls\
function Clip-Text { Guest { Remove-Item C:\ls\clip.txt -EA SilentlyContinue }; $null = & "$VmDir\guest-ui.ps1" -Exe powershell.exe -Arguments '-NoProfile -STA -ExecutionPolicy Bypass -File C:\ls\c-clip.ps1' -Wait -TimeoutSec 30; ((Guest { if (Test-Path C:\ls\clip.txt) { Get-Content C:\ls\clip.txt -Raw -Encoding UTF8 } }) -join '').TrimEnd("`r","`n") }
function File-Text([string]$path) { ((Guest { Get-Content $using:path -Raw -Encoding UTF8 -EA SilentlyContinue }) -join '').TrimEnd("`r","`n") }
function Key-CtrlEnd { Send-Scan ([byte[]](0x1D,0xE0,0x4F,0xE0,0xCF,0x9D)) }
function Type-Shifted([string]$ch) { $m = @{ '(' = 0x0A; ')' = 0x0B; '"' = 0x28; '_' = 0x0C }; $c = [byte]$m[$ch]; Send-Scan ([byte[]](0x2A, $c, ($c -bor 0x80), 0xAA)) }
function Last-Line([string]$t) { ($t -split "`n")[-1] }
function Sel-All-Del { Key-Ctrl 'a'; Start-Sleep -Milliseconds 120; Key-Backspace; Start-Sleep -Milliseconds 300 }

# Определения программ: name, field, launch exe/args, window title part, version, reset, read, verifier
$Defs = @{
 npp = @{ app='Notepad++ 8.9.9.1'; field='основной редактор (Scintilla), файл n2.txt'; exe='C:\Program Files\Notepad++\notepad++.exe'; args='-multiInst -nosession C:\ls\n2.txt'; win='n2.txt'; proc=@('notepad++')
         reset={ Sel-All-Del }; read={ Key-Ctrl 's'; Start-Sleep -Milliseconds 900; File-Text 'C:\ls\n2.txt' }; how='файл n2.txt после Ctrl+S (UTF-8) + ls-spike fg (раскладка)' }
 sublime = @{ app='Sublime Text build 4215'; field='основной редактор, файл s1.txt'; exe='C:\Program Files\Sublime Text\sublime_text.exe'; args='C:\ls\s1.txt'; win='s1.txt'; proc=@('sublime_text')
         reset={ Sel-All-Del }; read={ Key-Ctrl 's'; Start-Sleep -Milliseconds 900; File-Text 'C:\ls\s1.txt' }; how='файл s1.txt после Ctrl+S + ls-spike fg' }
 kate = @{ app='Kate (KDE Gear release-26.08, Qt 6)'; field='основной редактор, файл k1.txt'; exe='C:\Program Files\Kate\bin\kate.exe'; args='C:\ls\k1.txt'; win='k1.txt'; proc=@('kate')
         reset={ Sel-All-Del }; read={ Key-Ctrl 's'; Start-Sleep -Milliseconds 900; File-Text 'C:\ls\k1.txt' }; how='файл k1.txt после Ctrl+S + ls-spike fg' }
 lo = @{ app='LibreOffice Writer 26.8.3.1'; field='документ Writer (автозамена и автодополнение слов включены по умолчанию)'; exe='C:\Program Files\LibreOffice\program\soffice.exe'; args='--writer --norestore'; win='LibreOffice Writer'; proc=@('soffice','soffice.bin')
         reset={ Sel-All-Del }; read={ Key-Ctrl 'a'; Start-Sleep -Milliseconds 150; Key-Ctrl 'c'; Start-Sleep -Milliseconds 400; Key-CtrlEnd; Start-Sleep -Milliseconds 200; Clip-Text }; how='буфер обмена внутри ВМ (Ctrl+A, Ctrl+C, чтение WPF Clipboard) + ls-spike fg'; ignorecase=$true }
 obsidian = @{ app='Obsidian 1.15.1'; field='заметка note1.md в локальном хранилище (редактор CodeMirror)'; exe='C:\Users\tester\AppData\Local\Programs\Obsidian\Obsidian.exe'; args=''; win='Obsidian'; proc=@('Obsidian')
         prep={ Key-Ctrl 'o'; Start-Sleep -Milliseconds 800; Type-Keys 'note1' 60; Start-Sleep -Milliseconds 600; Key-Enter; Start-Sleep -Milliseconds 1200 }
         reset={ Sel-All-Del }; read={ Start-Sleep -Milliseconds 2500; File-Text 'C:\ls\vault\note1.md' }; how='файл C:\ls\vault\note1.md (автосохранение Obsidian) + ls-spike fg' }
 wtps = @{ app='Windows Terminal 1.25.3131.0, PowerShell'; field='строка ввода PowerShell (PSReadLine)'; exe='C:\Users\tester\AppData\Local\Microsoft\WindowsApps\wt.exe'; args='-p "Windows PowerShell"'; win='PowerShell'; proc=@('WindowsTerminal','OpenConsole')
         reset={ Key-Esc; Start-Sleep -Milliseconds 300 }; read={ $r = SpikeJ 'read'; $script:lastRead = $r; $tx = [string]$r.text; $line = ($tx -split "`r?`n" | ? { $_ -match '>' } | select -Last 1); if ($line -match '>\s?(.*)$') { $Matches[1] } else { $tx } }; how='ls-spike read (UIA TextPattern окна терминала), последняя строка приглашения + ls-spike fg' }
 wtcmd = @{ app='Windows Terminal 1.25.3131.0, cmd'; field='строка ввода cmd.exe'; exe='C:\Users\tester\AppData\Local\Microsoft\WindowsApps\wt.exe'; args='-p "Command Prompt"'; win='Command Prompt'; proc=@('WindowsTerminal','OpenConsole')
         reset={ Key-Esc; Start-Sleep -Milliseconds 300 }; read={ $r = SpikeJ 'read'; $script:lastRead = $r; $tx = [string]$r.text; $line = ($tx -split "`r?`n" | ? { $_ -match '>' } | select -Last 1); if ($line -match '>\s?(.*)$') { $Matches[1] } else { $tx } }; how='ls-spike read (UIA), последняя строка приглашения + ls-spike fg' }
 explorer = @{ app='Проводник Windows 11 (26H2, 10.0.26300.9457)'; field='поле поиска окна папки'; exe='explorer.exe'; args='C:\ls\pages'; win='pages'; proc=@(); post={ Send-Scan ([byte[]](0x38,0x3E,0xBE,0xB8)) }
         prep={ Key-CtrlE; Start-Sleep -Milliseconds 800 }; reset={ Sel-All-Del }; read={ (SpikeJ 'read').text }; how='ls-spike read (UIA значение поля) + ls-spike fg' }
 start = @{ app='Меню «Пуск» Windows 11 (26H2)'; field='поле поиска «Пуска»'; noLaunch=$true; win=''; proc=@(); post={ Key-Esc }
         prep={ Key-Esc; Start-Sleep -Milliseconds 500; Key-Win; Start-Sleep -Milliseconds 2000 }; reset={ Sel-All-Del }; read={ (SpikeJ 'read').text }; how='ls-spike read (UIA значение поля) + ls-spike fg' }
 pytxt = @{ app='PyCharm 2025.3 (сборка 253.28294.336), режим LightEdit'; field='редактор файла py1.txt (Java/AWT, UIA без TextPattern)'; exe='C:\Program Files\JetBrains\PyCharm\bin\pycharm64.exe'; args='C:\ls\py1.txt'; win='py1.txt'; proc=@('pycharm64')
         prep={ Start-Sleep 20; Key-Enter; Start-Sleep -Milliseconds 2500 }   # диалог «Open in Project» — по умолчанию «Stay in LightEdit»
         reset={ Sel-All-Del }; read={ Key-Ctrl 's'; Start-Sleep -Milliseconds 1000; File-Text 'C:\ls\py1.txt' }; how='файл C:\ls\py1.txt после Ctrl+S + ls-spike fg' }
 pypy = @{ app='PyCharm 2025.3 (сборка 253.28294.336), режим LightEdit'; field='редактор файла py1.py (тип Python, без проекта; полный режим проекта не открылся)'; exe='C:\Program Files\JetBrains\PyCharm\bin\pycharm64.exe'; args='C:\ls\py1.py'; win='py1.py'; proc=@('pycharm64')
         prep={ Start-Sleep 20; Key-Enter; Start-Sleep -Milliseconds 2500 }
         reset={ Sel-All-Del }; read={ Key-Ctrl 's'; Start-Sleep -Milliseconds 1000; File-Text 'C:\ls\py1.py' }; how='файл C:\ls\py1.py после Ctrl+S + ls-spike fg' }
 kp = @{ app='KeePassXC 2.8.0'; field='поле поиска окна с новой локальной базой C:\ls\t.kdbx (база создана keepassxc-cli, тестовый пароль, вход в учётные записи не выполнялся)'; exe='C:\Program Files\KeePassXC\KeePassXC.exe'; args='C:\ls\t.kdbx'; win='KeePassXC'; proc=@('KeePassXC')
         prep={ $null = SpikeJ "switch postfocus $EN"; Start-Sleep -Milliseconds 400; Type-Keys 'tp1' 60; Key-Enter; Start-Sleep 4; Key-Ctrl 'f'; Start-Sleep -Milliseconds 800 }
         # зонд: после Ctrl+A+Backspace фокус уходит из поля (UIA: тип 50024), Ctrl+F возвращает фокус в поле и выделяет его текст. Сброс: Ctrl+F (до 3 раз, пока sel читается через TextPattern), Backspace, Ctrl+F.
         reset={ foreach ($k in 1..3) { Key-Ctrl 'f'; Start-Sleep -Milliseconds 500; $s = SpikeJ 'sel'; if ($s.source -eq 'text_pattern') { break } }; Key-Backspace; Start-Sleep -Milliseconds 400; Key-Ctrl 'f'; Start-Sleep -Milliseconds 600 }
         read={ (SpikeJ 'read').text }; how='ls-spike read (UIA значение поля поиска) + ls-spike fg + снимок' }
 vsjs = @{ app='VS Code 1.149.0'; field='редактор файла .js (автозакрытие скобок и кавычек, IntelliSense; в файле есть идентификатор ghbdtnabc)'; exe='C:\ls\apps\vscode\Code.exe'; args='--user-data-dir=C:\ls\vsc-ud --extensions-dir=C:\ls\vsc-ext --disable-extensions --skip-welcome C:\ls\vs-t.js'; win='vs-t.js'; proc=@('Code')
         prepfile=$true; reset={ Sel-All-Del; Type-Keys 'const ghbdtnabc = 1;' 40; Start-Sleep -Milliseconds 400; Key-Esc; Key-Enter; Start-Sleep -Milliseconds 400 }
         read={ Key-Ctrl 's'; Start-Sleep -Milliseconds 1000; Last-Line (File-Text 'C:\ls\vs-t.js') }; how='файл C:\ls\vs-t.js после Ctrl+S (последняя строка) + ls-spike fg'
         scen=@(
           @{ id='a'; desc='js: ghbdtn␣ (в файле есть идентификатор ghbdtnabc, окно подсказок IntelliSense) → привет␣'; start=$EN; typed='ghbdtn '; exp='привет '; lay=$RU; reps=3 }
           @{ id='c'; desc='js: cgfcb,j␣ → спасибо␣'; start=$EN; typed='cgfcb,j '; exp='спасибо '; lay=$RU; reps=3 }
           @{ id='g'; desc='js: ( затем пробел и ghbdtn␣; автозакрытие даёт () → ( привет  )'; start=$EN; typed='( ghbdtn '; type={ Type-Shifted '('; Type-Keys ' ' 60; Start-Sleep -Milliseconds 300; Type-Keys 'ghbdtn ' 60 }; exp='( привет  )'; lay=$RU; reps=3 }
           @{ id='h'; desc='js: " затем пробел и ghbdtn␣; автозакрытие кавычек даёт "" → " привет  "'; start=$EN; typed='" ghbdtn '; type={ Type-Shifted '"'; Type-Keys ' ' 60; Start-Sleep -Milliseconds 300; Type-Keys 'ghbdtn ' 60 }; exp='" привет  "'; lay=$RU; reps=3 }
         ) }
}

function Scenarios($d) {
  if ($d.scen) { return $d.scen }
  @(
   @{ id='a'; desc='ghbdtn␣ → привет␣ (EN→RU)'; start=$EN; typed='ghbdtn '; exp='привет '; lay=$RU; reps=3 }
   @{ id='b'; desc='ghbdtn␣, затем Backspace (отмена) → ghbdtn␣, EN'; start=$EN; typed='ghbdtn '; after='bs'; exp='ghbdtn '; lay=$EN; reps=3 }
   @{ id='c'; desc='cgfcb,j␣ → спасибо␣ (запятая — буква)'; start=$EN; typed='cgfcb,j '; exp='спасибо '; lay=$RU; reps=3 }
   @{ id='d'; desc='слово в середине строки: abc␣ ghbdtn␣ → abc привет␣'; start=$EN; typed='abc ghbdtn '; exp='abc привет '; lay=$RU; reps=3 }
   @{ id='e'; desc='быстрый пакет ghbdtn ghbdtn␣ (Type-Burst) → привет привет␣'; start=$EN; typed='ghbdtn ghbdtn '; burst=$true; exp='привет привет '; lay=$RU; reps=5 }
   @{ id='f'; desc='из RU: руддщ␣ (клавиши hello) → hello␣, EN'; start=$RU; typed='hello '; exp='hello '; lay=$EN; reps=3 }
  )
}

foreach ($an in $Apps) {
  $d = $Defs[$an]
  if (-not $d) { "нет определения для $an"; continue }
  Stop-Procs $d.proc; Start-Sleep 2
  $null = Guest { foreach ($f in 'n2.txt','s1.txt','k1.txt','vs-t.js','py1.txt','py1.py') { [IO.File]::WriteAllText("C:\ls\$f", '', (New-Object Text.UTF8Encoding($false))) }; [IO.File]::WriteAllText('C:\ls\vault\note1.md', '', (New-Object Text.UTF8Encoding($false))) }
  if (-not $d.noLaunch) { & "$VmDir\guest-ui.ps1" -Exe $d.exe -Arguments $d.args; Start-Sleep 14 }
  if ($d.win) { $null = SpikeJ "activate $($d.win)"; Start-Sleep 1 }
  if ($d.prep) { & $d.prep }
  $fg0 = SpikeJ 'fg'
  # диагностика поля: sel и read (первый и повторный вызов отдельно)
  $s1 = SpikeJ 'sel'; $s2 = SpikeJ 'sel'; $r1 = SpikeJ 'read'; $r2 = SpikeJ 'read'
  $null = Shot "c-b4-$an-start"
  Add-Rec $Out ([ordered]@{ step='B4-diag'; app=$d.app; field=$d.field; fg=$fg0; sel_first=$s1; sel_second=$s2; read_first=@{ source=$r1.source; control_type=$r1.control_type; class=$r1.class; chars=([string]$r1.text).Length; ms=$r1.ms; is_password=$r1.is_password }; read_second=@{ source=$r2.source; chars=([string]$r2.text).Length; ms=$r2.ms }; shot="shots/c-b4-$an-start.png"; verified_by='ls-spike sel/read + снимок' })
  "{0}: diag fg={1} sel1={2}/{3} sel2={4} read1 src={5} chars={6}" -f $an,$fg0.focus_class,$s1.selection_len,$s1.source,$s2.selection_len,$r1.source,([string]$r1.text).Length
  Start-Agent "b4-$an" $Guard
  foreach ($sc in (Scenarios $d)) {
    foreach ($i in 1..$sc.reps) {
      if ($d.win) { $null = SpikeJ "activate $($d.win)" }; $null = SpikeJ "switch postfocus $($sc.start)"
      if ($d.noLaunch) { & $d.prep }
      & $d.reset; $null = Log-New
      if ($sc.type) { & $sc.type; Start-Sleep -Milliseconds 1300 }
      elseif ($sc.burst) { $bms = Type-Burst $sc.typed; Start-Sleep -Milliseconds 1800 }
      elseif ($sc.id -eq 'd') { Type-Keys 'abc ' 60; Start-Sleep -Milliseconds 500; Type-Keys 'ghbdtn ' 60; Start-Sleep -Milliseconds 1200 }
      else { Type-Keys $sc.typed 60; Start-Sleep -Milliseconds 1300 }
      if ($sc.after -eq 'bs') { Key-Backspace; Start-Sleep -Milliseconds 1300 }
      $got = & $d.read; $f = SpikeJ 'fg'; $lg = Log-New
      if ($i -eq 1) { $null = Shot "c-b4-$an-$($sc.id)" }
      $ok = if ($d.ignorecase) { $got -ieq $sc.exp } else { $got -ceq $sc.exp }
      Add-Rec $Out ([ordered]@{ step='B4'; app=$d.app; field=$d.field; scenario=$sc.id; desc=$sc.desc; rep=$i; typed=$sc.typed; expected=$sc.exp; observed=$got; text_ok=($got -ceq $sc.exp); text_ok_ignore_case=($got -ieq $sc.exp)
         layout_expected=$sc.lay; layout_observed=$f.layout; layout_ok=($f.layout -eq $sc.lay); log_summary=(Log-Summary $lg); agent_log=@($lg); burst_ms=$bms; verified_by=$d.how; agent="postfocus scan, пауза 3 мс, защита=$Guard"; focus_class=$f.focus_class })
      "{0} {1}#{2}: ok={3} lay={4} exp=[{5}] got=[{6}] | {7}" -f $an,$sc.id,$i,$ok,($f.layout -eq $sc.lay),$sc.exp,$got,(Log-Summary $lg)
    }
  }
  Stop-Agent; if ($d.post) { & $d.post }; Stop-Procs $d.proc
}
