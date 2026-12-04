# A1: доставка перенабора без хука. Для каждого (приложение, вариант, повтор): свежее поле, 20 слов + фраза в одном поле,
# каждое слово отдельным вызовом ls-spike (как отдельный перенабор), затем независимая проверка поля.
param([string[]]$Apps = @('notepad','edge'), [int]$Reps = 5, [string]$OutName = 'a1.jsonl')
. "$PSScriptRoot\m2-lib.ps1"
$out = Join-Path $Repo "spikes\results\$OutName"
$edgeExe = 'C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe'
$null = Guest { if (-not (Test-Path C:\ls\n1.txt)) { Set-Content C:\ls\n1.txt '' -NoNewline } }
$null = & "$VmDir\guest.ps1" -CopyFrom "$PSScriptRoot\a1-guest.ps1" -CopyTo C:\ls\
$ru = @('привет','спасибо','работа','хорошо','сегодня','жизнь','это','любовь','будут','объявление','понятно','завтра','машина','телефон','компьютер','вопрос','ответ','скажи','что','где')
$phrase = 'привет мир как дела сегодня хорошо'
$expected = (($ru + $phrase) | % { "$_ " }) -join ''
$variants = @(@('uni',0),@('uni',3),@('uni',5),@('uni',10),@('scan',0),@('scan',3),@('scan',10))
function Parse-Title($t, $f) { if ($t -match "$f=(`"(?:[^`"\\]|\\.)*`")") { $Matches[1] | ConvertFrom-Json } else { $null } }
$AppDefs = @{
  notepad = @{ title='n1.txt'; field='Notepad 11.2605.34.0 (RichEditD2DPT)'; verifier='файл n1.txt после Ctrl+S'
    start = { & "$VmDir\guest-ui.ps1" -Exe notepad.exe -Arguments 'C:\ls\n1.txt'; Start-Sleep 4 }
    reset = { Key-Ctrl 'a'; Start-Sleep -Milliseconds 100; Key-Backspace; Start-Sleep -Milliseconds 300 }
    read  = { Key-Ctrl 's'; Start-Sleep -Milliseconds 1000; ((Guest { Get-Content C:\ls\n1.txt -Raw -Encoding UTF8 }) -join '').TrimEnd("`r","`n") } }
  edge = @{ title='ls-spike fields'; field='Edge 152.0.4191.66, textarea #a (Chrome_WidgetWin_1)'; verifier='заголовок окна (a=...)'
    start = { & "$VmDir\guest-ui.ps1" -Exe $edgeExe -Arguments '--no-first-run --disable-features=msEdgeWelcomePage --no-default-browser-check --user-data-dir=C:\ls\edge-prof --new-window file:///C:/ls/pages/fields.html'; Start-Sleep 12 }
    reset = { Send-Scan ([byte[]](0x3F,0xBF)); Start-Sleep -Milliseconds 2200 }
    read  = { Parse-Title (SpikeJ 'fg').title 'a' } }
}
foreach ($an in $Apps) {
  $a = $AppDefs[$an]; $null = Guest { Get-Process notepad,msedge -EA 0 | Stop-Process -Force; Start-Sleep 2 }; & $a.start
  foreach ($rep in 1..$Reps) { foreach ($v in $variants) {
    $mode = $v[0]; $pace = $v[1]
    $act = SpikeJ "activate $($a.title)"; if (-not $act.ok) { throw "нет окна $($a.title)" }
    & $a.reset
    $null = Guest { Remove-Item C:\ls\a1-out.json -EA 0 }
    $null = & "$VmDir\guest-ui.ps1" -Exe powershell.exe -Arguments "-NoProfile -ExecutionPolicy Bypass -File C:\ls\a1-guest.ps1 -Mode $mode -Pace $pace -OutFile C:\ls\a1-out.json" -Wait -TimeoutSec 180
    Start-Sleep -Milliseconds 500
    $items = (Guest { Get-Content C:\ls\a1-out.json -Raw -Encoding UTF8 }) -join '' | ConvertFrom-Json
    $got = & $a.read
    $gt = @("$got" -split ' '); $et = @($expected -split ' ')
    $okw = 0; $bad = @(); for ($i = 0; $i -lt 20; $i++) { if ($gt.Count -gt $i -and $gt[$i] -ceq $ru[$i]) { $okw++ } else { $bad += "$($ru[$i])→$(if($gt.Count -gt $i){$gt[$i]}else{'∅'})" } }
    $wall = @($items[0..19] | % { $_.wall_ms } | sort); $inp = @($items[0..19] | % { $_.inproc_ms } | sort)
    $r = [ordered]@{ app=$an; field=$a.field; mode=$mode; pace_ms=$pace; rep=$rep; exact_field=($got -ceq $expected); words_ok=$okw; words_total=20; phrase_ok=($got.EndsWith("$phrase ")); bad=$bad
      wall_ms_median=$wall[10]; inproc_ms_median=$inp[10]; inproc_ms_max=$inp[19]; expected=$expected; observed=$got
      input='SendInput (ls-spike inject/injectscan), без хука; сброс поля и Ctrl+S — Hyper-V Msvm_Keyboard'; verified_by=$a.verifier }
    ($r | ConvertTo-Json -Compress -Depth 4) | Add-Content $out -Encoding UTF8
    "{0} {1}{2} rep{3}: field={4} words={5}/20 phrase={6} inproc_med={7} ms wall_med={8} ms" -f $an,$mode,$pace,$rep,$r.exact_field,$okw,$r.phrase_ok,$r.inproc_ms_median,$r.wall_ms_median
  } }
}

