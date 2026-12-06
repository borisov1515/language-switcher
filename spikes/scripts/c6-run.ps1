# C6, шаги 2–4: адресная строка Chrome с подсказкой из истории и регрессия без выделения. Режимы защиты агента: none | del | skip | pass.
# Агент: ls-spike agent postfocus <log> 3 scan <guard>. Нажатия — Hyper-V; результат подтверждается независимо от агента:
#   адресная строка — ls-spike read (UIA значение) + снимок; textarea Chrome — заголовок окна (a=...); Блокнот — файл n1.txt после Ctrl+S.
# Использование: c6-run.ps1 -Parts 2,3,4 [-Out c-c6.jsonl]
param([string[]]$Parts = @('2','3','4'), [string]$Out = 'c-c6.jsonl')
. "$PSScriptRoot\c-lib.ps1"
$ch = $Versions.chrome; $np = $Versions.notepad

function Rec($step, $app, $field, $mode, $scn, $rep, $typed, $exp, $got, $expLay, $lay, $lines, $how, $extra) {
  $r = [ordered]@{ step=$step; app=$app; field=$field; guard_mode=$mode; scenario=$scn; rep=$rep; typed=$typed; expected=$exp; observed=$got; text_ok=($got -ceq $exp)
    layout_expected=$expLay; layout_observed=$lay; layout_ok=($lay -eq $expLay); log_summary=(Log-Summary $lines); agent_log=@($lines); verified_by=$how; agent="postfocus scan, пауза 3 мс, защита=$mode" }
  if ($extra) { foreach ($k in $extra.Keys) { $r[$k] = $extra[$k] } }
  Add-Rec $Out $r
  "{0} {1} {2} #{3}: text_ok={4} lay_ok={5} exp=[{6}] got=[{7}] lay={8} | {9}" -f $step,$mode,$scn,$rep,$r.text_ok,$r.layout_ok,$exp,$got,$lay,$r.log_summary
}
function Read-Omni { $r = SpikeJ 'read'; $f = SpikeJ 'fg'; @{ text=$r.text; layout=$f.layout; src=$r.source } }
function Read-Chrome-A { $f = SpikeJ 'fg'; @{ text=(Parse-Title $f.title 'a'); layout=$f.layout } }
function Read-Notepad { $t = Notepad-Text; $f = SpikeJ 'fg'; @{ text=$t; layout=$f.layout } }
function Begin([string]$win) { $null = SpikeJ "activate $win"; $null = SpikeJ "switch postfocus $EN" }
function Chrome-Page-Reset { Key-Ctrl2; Start-Sleep -Milliseconds 800; Key-F5; Start-Sleep -Milliseconds 2500 }
function Warm-Chrome { $null = SpikeJ 'activate Chrome'; foreach ($i in 1..2) { $null = SpikeJ 'sel' } }

# ---- Часть 2 и 3: адресная строка с совпадением в истории
function Part2([string[]]$modes, [int]$reps) {
  foreach ($m in $modes) {
    Start-Browser 'chrome' @($SeedUrl, $FieldsUrl); Warm-Chrome
    Start-Agent "p2-$m" $m
    foreach ($i in 1..$reps) {
      Begin 'Chrome'; Omni-Reset; $null = Log-New
      Type-Keys 'ghbdtn ' 60; Start-Sleep -Milliseconds 1500
      $r = Read-Omni; $lg = Log-New; if ($i -eq 1) { Shot "c6-p2-$m" }
      $exp = if ($m -eq 'skip') { 'ghbdtn ' } elseif ($m -eq 'none') { 'привет ' } else { 'привет ' }
      $lay = if ($m -eq 'skip') { $EN } else { $RU }
      Rec 'C6.2' $ch 'адресная строка (есть совпадение ghbdtnabc.localhost:8099 в истории)' $m 'ghbdtn␣ из EN' $i 'ghbdtn ' $exp $r.text $lay $r.layout $lg 'ls-spike read (UIA значение) + ls-spike fg (раскладка) + снимок на повторе 1' @{ note=$(if($m -eq 'none'){'контроль: по раунду 2 ожидается сбой gпривет␣'}else{''}) }
    }
    Stop-Agent
  }
}
function Part3([string[]]$modes, [int]$reps) {
  foreach ($m in $modes) {
    Start-Browser 'chrome' @($SeedUrl, $FieldsUrl); Warm-Chrome
    Start-Agent "p3-$m" $m
    foreach ($i in 1..$reps) {
      Begin 'Chrome'; Omni-Reset; $null = Log-New
      Type-Keys 'ghbdtn ' 60; Start-Sleep -Milliseconds 1500; Key-Backspace; Start-Sleep -Milliseconds 1500
      $r = Read-Omni; $lg = Log-New; if ($i -eq 1) { Shot "c6-p3-$m" }
      Rec 'C6.3' $ch 'адресная строка (есть совпадение в истории)' $m 'ghbdtn␣, затем Backspace (отмена)' $i 'ghbdtn + Backspace' 'ghbdtn ' $r.text $EN $r.layout $lg 'ls-spike read + ls-spike fg + снимок на повторе 1' $null
    }
    Stop-Agent
  }
}

# ---- Часть 4: регрессия без выделения
function Part4([string[]]$modes, [int]$reps) {
  foreach ($m in $modes) {
    Start-Browser 'chrome' @($SeedUrl, $FieldsUrl); Warm-Chrome; Start-Notepad
    Start-Agent "p4-$m" $m
    foreach ($i in 1..$reps) {
      # textarea Chrome
      Begin 'Chrome'; Chrome-Page-Reset; $null = Log-New
      Type-Keys 'ghbdtn ' 60; Start-Sleep -Milliseconds 1200; $r = Read-Chrome-A; $lg = Log-New
      Rec 'C6.4' $ch 'textarea #a (fields.html)' $m 'ghbdtn␣ → привет␣' $i 'ghbdtn ' 'привет ' $r.text $RU $r.layout $lg 'заголовок окна (a=…) + ls-spike fg' $null
      Begin 'Chrome'; Chrome-Page-Reset; $null = Log-New
      Type-Keys 'abc ' 60; Start-Sleep -Milliseconds 500; Type-Keys 'ghbdtn ' 60; Start-Sleep -Milliseconds 1200; $r = Read-Chrome-A; $lg = Log-New
      Rec 'C6.4' $ch 'textarea #a (fields.html)' $m 'слово в середине строки: abc␣ ghbdtn␣' $i 'abc ghbdtn ' 'abc привет ' $r.text $RU $r.layout $lg 'заголовок окна (a=…) + ls-spike fg' $null
      # адресная строка без совпадений
      Begin 'Chrome'; Omni-Reset; $null = Log-New
      Type-Keys 'cgfcb,j ' 60; Start-Sleep -Milliseconds 1500; $r = Read-Omni; $lg = Log-New; if ($i -eq 1) { Shot "c6-p4-omni-$m" }
      Rec 'C6.4' $ch 'адресная строка (нет совпадений в истории)' $m 'cgfcb,j␣ → спасибо␣' $i 'cgfcb,j ' 'спасибо ' $r.text $RU $r.layout $lg 'ls-spike read + ls-spike fg' $null
      # Блокнот
      Begin 'n1.txt'; Notepad-Reset; $null = Log-New
      Type-Keys 'ghbdtn ' 60; Start-Sleep -Milliseconds 1200; $r = Read-Notepad; $lg = Log-New
      Rec 'C6.4' $np 'основное поле' $m 'ghbdtn␣ → привет␣' $i 'ghbdtn ' 'привет ' $r.text $RU $r.layout $lg 'файл n1.txt после Ctrl+S + ls-spike fg' $null
      Begin 'n1.txt'; Notepad-Reset; $null = Log-New
      Type-Keys 'abc ' 60; Start-Sleep -Milliseconds 500; Type-Keys 'ghbdtn ' 60; Start-Sleep -Milliseconds 1200; $r = Read-Notepad; $lg = Log-New
      Rec 'C6.4' $np 'основное поле' $m 'слово в середине строки: abc␣ ghbdtn␣' $i 'abc ghbdtn ' 'abc привет ' $r.text $RU $r.layout $lg 'файл n1.txt после Ctrl+S + ls-spike fg' $null
    }
    if ($m -eq 'pass') {
      foreach ($i in 1..5) {
        Begin 'Chrome'; Chrome-Page-Reset; $null = Log-New
        $ms = Type-Burst 'ghbdtn ghbdtn '; Start-Sleep -Milliseconds 1800; $r = Read-Chrome-A; $lg = Log-New
        Rec 'C6.4' $ch 'textarea #a (fields.html)' $m 'быстрый пакет ghbdtn ghbdtn␣ (Type-Burst)' $i 'ghbdtn ghbdtn ' 'привет привет ' $r.text $RU $r.layout $lg 'заголовок окна (a=…) + ls-spike fg' @{ burst_ms=$ms }
        Begin 'n1.txt'; Notepad-Reset; $null = Log-New
        $ms = Type-Burst 'ghbdtn ghbdtn '; Start-Sleep -Milliseconds 1800; $r = Read-Notepad; $lg = Log-New
        Rec 'C6.4' $np 'основное поле' $m 'быстрый пакет ghbdtn ghbdtn␣ (Type-Burst)' $i 'ghbdtn ghbdtn ' 'привет привет ' $r.text $RU $r.layout $lg 'файл n1.txt после Ctrl+S + ls-spike fg' @{ burst_ms=$ms }
      }
    }
    Stop-Agent; Stop-Procs @('chrome','notepad')
  }
}

if ($Parts -contains '2')  { Part2 @('none','del','skip','pass') 5 }
if ($Parts -contains '3')  { Part3 @('del','pass') 3 }
if ($Parts -contains '4')  { Part4 @('del','pass') 3 }
