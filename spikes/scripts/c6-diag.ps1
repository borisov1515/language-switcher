# C6, шаг 1: диагностика ls-spike sel — выделение (хвост подсказки) и признак пароля в разных полях. Агент не запущен.
# Нажатия — Hyper-V; sel/read — ls-spike (UIA); подтверждение — снимок экрана + ls-spike read. По 3 вызова sel на состояние.
. "$PSScriptRoot\c-lib.ps1"
$out = 'c-diag.jsonl'; $script:ShotN = 0
function Tcolon { Send-Scan ([byte[]](0x2A,0x27,0xA7,0xAA)) }
function Diag($app, $field, $state, $note, [int]$n = 3) {
  $calls = @(); foreach ($i in 1..$n) { try { $calls += (SpikeJ 'sel') } catch { $calls += @{ error = "$_" } } }
  $rd = $null; try { $rd = SpikeJ 'read' } catch { $rd = @{ error = "$_" } }
  $script:ShotN++; $slug = 'c6diag-{0:00}' -f $script:ShotN; $null = Shot $slug
  Add-Rec $out ([ordered]@{ step='C6.1'; app=$app; field=$field; state=$state; note=$note; sel_calls=@($calls); read_text=$rd.text; read_source=$rd.source; read_is_password=$rd.is_password; shot="shots/$slug.png"; verified_by='ls-spike sel/read (UIA) + снимок экрана'; agent='нет' })
  $lens = ($calls | % { $_.selection_len }) -join '/'
  "{0} | {1} | {2}: sel_len={3} src={4} first_us={5} second_us={6} read=[{7}]" -f $app,$field,$state,$lens,$calls[0].source,$calls[0].first_call_us,$calls[0].second_call_us,$rd.text
}
function Safe($name, [scriptblock]$sb) { try { & $sb } catch { Add-Rec $out ([ordered]@{ step='C6.1'; section=$name; error="$_"; valid=$false }); "ОШИБКА в $name : $_" } }

foreach ($br in 'chrome','edge') {
  Safe "browser-$br" {
    $app = $Versions[$br]; $wt = Win-Title $br
    Start-Browser $br @($SeedUrl, $FieldsUrl)
    $null = SpikeJ "activate $wt"; $null = SpikeJ "switch postfocus $EN"
    # холодный старт: первые вызовы sel сразу после запуска браузера (дерево доступности ещё не включено)
    Omni-Reset; Type-Keys 'ghbdtn' 60; Start-Sleep -Milliseconds 1500
    Diag $app 'адресная строка' 'ghbdtn без пробела, есть совпадение в истории (холодный старт, первые вызовы)' 'хвост подсказки должен быть выделен'
    Diag $app 'адресная строка' 'ghbdtn без пробела, есть совпадение в истории (повтор)' 'то же, браузер уже опрошен'
    Omni-Reset
    Diag $app 'адресная строка' 'пустая' ''
    Type-Keys 'cgfcb,j' 60; Start-Sleep -Milliseconds 1500
    Diag $app 'адресная строка' 'cgfcb,j без совпадений в истории' ''
    Omni-Reset; Type-Keys 'ghbdtn' 60; Start-Sleep -Milliseconds 1500; Key-ShiftLeft 2; Start-Sleep -Milliseconds 400
    Diag $app 'адресная строка' 'положительный контроль: ghbdtn + хвост, затем Shift+Left x2 (выделение пользователя)' 'выделение меняется клавишами, не подсказкой'
    Omni-Reset
    # страница: вкладка 2 (fields.html), textarea #a
    Key-Ctrl2; Start-Sleep -Milliseconds 1200; Key-F5; Start-Sleep -Milliseconds 2500
    Diag $app 'textarea #a' 'пусто' ''
    Type-Keys 'ghbdtn' 60; Start-Sleep -Milliseconds 500
    Diag $app 'textarea #a' 'ghbdtn без пробела' ''
    Key-ShiftLeft 3; Start-Sleep -Milliseconds 300
    Diag $app 'textarea #a' 'положительный контроль: Shift+Left x3 (выделено 3 знака)' ''
    Key-F5; Start-Sleep -Milliseconds 2500; Key-Tab; Start-Sleep -Milliseconds 150; Key-Tab; Start-Sleep -Milliseconds 300
    Diag $app 'поле пароля #pw' 'пусто, фокус' ''
    Type-Keys 'ghbdtn' 60; Start-Sleep -Milliseconds 400
    Diag $app 'поле пароля #pw' 'набрано ghbdtn' ''
  }
}
Stop-Procs @('chrome','msedge')

Safe 'notepad' {
  $app = $Versions.notepad
  Start-Notepad; $null = SpikeJ 'activate n1.txt'; $null = SpikeJ "switch postfocus $EN"; Notepad-Reset
  Diag $app 'основное поле' 'пусто' ''
  Type-Keys 'ghbdtn' 60; Start-Sleep -Milliseconds 400
  Diag $app 'основное поле' 'ghbdtn без пробела' ''
  Key-ShiftLeft 3; Start-Sleep -Milliseconds 300
  Diag $app 'основное поле' 'положительный контроль: Shift+Left x3 (выделено 3 знака)' ''
  Notepad-Reset
}
Stop-Procs @('notepad')

Safe 'explorer' {
  $app = 'Проводник Windows 11 (explorer.exe, 26H2, сборка 10.0.26300.9457)'
  & "$VmDir\guest-ui.ps1" -Exe explorer.exe -Arguments 'C:\ls\pages'; Start-Sleep 4
  $null = SpikeJ 'activate pages'; $null = SpikeJ "switch postfocus $EN"
  Key-CtrlE; Start-Sleep -Milliseconds 800; Type-Keys 'ghbdtn' 60; Start-Sleep -Milliseconds 1500
  Diag $app 'поле поиска' 'ghbdtn без пробела, истории поиска нет (контроль без агента)' 'есть ли выделенный хвост'
  Key-Enter; Start-Sleep 4; Key-CtrlE; Start-Sleep -Milliseconds 800; Key-Ctrl 'a'; Key-Backspace; Start-Sleep -Milliseconds 300
  Type-Keys 'ghbdtn' 60; Start-Sleep -Milliseconds 1500
  Diag $app 'поле поиска' 'ghbdtn без пробела после выполненного поиска ghbdtn (история поиска есть)' 'есть ли выделенный хвост'
  Key-Esc; Start-Sleep -Milliseconds 400
  # адресная строка Проводника (дополнение пути на лету) — для сведения
  Key-CtrlL; Start-Sleep -Milliseconds 600; Key-Ctrl 'a'; Key-Backspace; Start-Sleep -Milliseconds 300
  Send-Scan (Scan-Of 'c'); Tcolon; Send-Scan (Scan-Of '\'); Send-Scan (Scan-Of 'w'); Start-Sleep -Milliseconds 1500
  Diag $app 'адресная строка' 'введено c:\w (дополнение пути)' 'для сведения: не поле для слов'
  Key-Esc
}
Send-Scan ([byte[]](0x38,0x3E,0xBE,0xB8)); Start-Sleep 2   # Alt+F4: закрыть окно Проводника (оболочку не убиваем)

Safe 'start' {
  $app = 'Меню «Пуск» Windows 11 (SearchHost/StartMenuExperienceHost)'
  $null = SpikeJ "switch postfocus $EN"
  Key-Win; Start-Sleep 2; Type-Keys 'ghbdtn' 60; Start-Sleep -Milliseconds 1500
  Diag $app 'поле поиска' 'ghbdtn без пробела (контроль без агента)' 'есть ли выделенный хвост'
  Key-Esc; Start-Sleep -Milliseconds 600
}

'DIAG-DONE' | Out-File $env:TEMP\c6-diag.done -Encoding ASCII
