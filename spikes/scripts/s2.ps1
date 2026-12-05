# S2: стирание и перенабор. Агент ls-spike (postfocus) уже запущен в сессии ВМ: ls-spike agent postfocus C:\ls\agent.log
# Нажатия — только Hyper-V; результат проверяется независимо (файл Notepad после Ctrl+S / заголовок окна Edge).
param([string[]]$Apps = @('notepad','edge'), [string[]]$Tests = @('t1','t2','t3','t4','t5','t6','t7','race','pw'), [string]$OutName = 's2.jsonl', [string]$Variant = 'pace0')
. "$PSScriptRoot\m2-lib.ps1"
$out = Join-Path $Repo "spikes\results\$OutName"
$EN='04090409'; $RU='04190419'; $UK='04220422'
$script:logPos = 0
function Log-New { $all = Guest { if (Test-Path C:\ls\agent.log) { Get-Content C:\ls\agent.log -Encoding UTF8 } }; $all = @($all); $n = $all.Count; $new = @($all | Select-Object -Skip $script:logPos); $script:logPos = $n; $new }
function Parse-Title($t, $f) { if ($t -match "$f=(`"(?:[^`"\\]|\\.)*`")") { $Matches[1] | ConvertFrom-Json } else { $null } }

$AppDefs = @{
  notepad = @{ title='n1.txt'; field='Notepad (WinUI RichEditD2DPT)'; verifier='файл n1.txt после Ctrl+S'
    reset = { Key-Ctrl 'a'; Start-Sleep -Milliseconds 100; Key-Backspace; Start-Sleep -Milliseconds 250 }
    read  = { Key-Ctrl 's'; Start-Sleep -Milliseconds 900; ((Guest { Get-Content C:\ls\n1.txt -Raw -Encoding UTF8 }) -join '').TrimEnd("`r","`n") } }
  edge = @{ title='ls-spike fields'; field='Edge 152, textarea #a'; verifier='заголовок окна (a=...)'
    reset = { Send-Scan ([byte[]](0x3F,0xBF)); Start-Sleep -Milliseconds 2000 }   # F5: перезагрузка страницы, фокус снова в #a (после t7 он оставался в #b)
    read  = { Parse-Title (SpikeJ 'fg').title 'a' } }
}
function Rec($app, $id, $desc, $typed, $delay, $exp, $got, $expLay, $notes) {
  $lay = (SpikeJ 'fg').layout
  $lines = Log-New
  $r = [ordered]@{ variant=$Variant; app=$app; field=$AppDefs[$app].field; test=$id; desc=$desc; typed=$typed; delay_ms=$delay; expected=$exp; observed=$got; text_ok=($got -ceq $exp)
     layout_expected=$expLay; layout_observed=$lay; layout_ok=($lay -eq $expLay); notes=$notes; agent_log=@($lines | % { try { $_ | ConvertFrom-Json } catch { $_ } })
     input='Hyper-V Msvm_Keyboard'; verified_by=$AppDefs[$app].verifier }
  ($r | ConvertTo-Json -Compress -Depth 6) | Add-Content $out -Encoding UTF8
  "{0} {1,-5} text_ok={2} layout_ok={3} exp=[{4}] got=[{5}] lay={6}" -f $app,$id,$r.text_ok,$r.layout_ok,$exp,$got,$lay
}
function Begin-Test($a, $startHkl) {
  $null = SpikeJ "activate $($a.title)"; $null = SpikeJ "switch postfocus $startHkl"; & $a.reset
  $null = Log-New   # сбросить журнал
}

foreach ($an in $Apps) {
  $a = $AppDefs[$an]
  if ($Tests -contains 't1') {
    Begin-Test $a $EN
    Type-Keys 'ghbdtn ' 60; Start-Sleep -Milliseconds 1200; $g = & $a.read; $lay1 = (SpikeJ 'fg').layout
    $l1 = Log-New; $script:logPos -= 0
    $r1 = "{0} t1a text_ok={1} exp=[привет ] got=[{2}] lay={3}" -f $an, ($g -ceq 'привет '), $g, $lay1; $r1
    ([ordered]@{ app=$an; field=$a.field; test='t1a'; desc='EN: ghbdtn_ -> привет_'; typed='ghbdtn '; delay_ms=60; expected='привет '; observed=$g; text_ok=($g -ceq 'привет '); layout_expected=$RU; layout_observed=$lay1; layout_ok=($lay1 -eq $RU); agent_log=@($l1 | % { try { $_ | ConvertFrom-Json } catch { $_ } }); input='Hyper-V Msvm_Keyboard'; verified_by=$a.verifier } | ConvertTo-Json -Compress -Depth 6) | Add-Content $out -Encoding UTF8
    Type-Keys 'vbh ' 60; Start-Sleep -Milliseconds 800; $g = & $a.read
    Rec $an 't1b' 'после привет_ (RU): vbh_ -> мир_' 'vbh ' 60 'привет мир ' $g $RU ''
  }
  if ($Tests -contains 't2') { Begin-Test $a $EN; Type-Keys 'ghbdsn ' 60; Start-Sleep -Milliseconds 1200; Rec $an 't2' 'EN: ghbdsn_ -> привіт_ (UK)' 'ghbdsn ' 60 'привіт ' (& $a.read) $UK '' }
  if ($Tests -contains 't3') { Begin-Test $a $RU; Type-Keys 'hello ' 60; Start-Sleep -Milliseconds 1200; Rec $an 't3' 'RU: руддщ_ -> hello_' 'hello (клавиши) ' 60 'hello ' (& $a.read) $EN '' }
  if ($Tests -contains 't4') { Begin-Test $a $EN; Type-Keys 'cgfcb,j ' 60; Start-Sleep -Milliseconds 1200; Rec $an 't4' 'EN: cgfcb,j_ -> спасибо_ (запятая — буква)' 'cgfcb,j ' 60 'спасибо ' (& $a.read) $RU '' }
  if ($Tests -contains 't5') { Begin-Test $a $EN; Type-Keys 'hello ' 60; Start-Sleep -Milliseconds 800; Rec $an 't5' 'контроль: EN hello_ остаётся' 'hello ' 60 'hello ' (& $a.read) $EN '' }
  if ($Tests -contains 't6') {
    Begin-Test $a $EN; Type-Keys 'ghbdtn ' 60; Start-Sleep -Milliseconds 1200; Key-Backspace; Start-Sleep -Milliseconds 1200
    Rec $an 't6' 'отмена: ghbdtn_ -> привет_, Backspace -> ghbdtn_ и EN' 'ghbdtn + Backspace' 60 'ghbdtn ' (& $a.read) $EN ''
  }
  if ($Tests -contains 't7' -and $an -eq 'edge') {
    Begin-Test $a $EN; Type-Keys 'ghbdtn ' 60; Start-Sleep -Milliseconds 1200; Key-Tab; Start-Sleep -Milliseconds 300; Type-Keys 'x' 60; Start-Sleep -Milliseconds 300; Key-Backspace; Start-Sleep -Milliseconds 800
    $t = (SpikeJ 'fg').title; $ga = Parse-Title $t 'a'; $gb = Parse-Title $t 'b'
    $lines = Log-New
    $ok = ($ga -ceq 'привет ') -and ($gb -ceq '')
    ([ordered]@{ app=$an; field=$a.field; test='t7'; desc='безопасность отмены: привет_ в #a, Tab, x, Backspace -> #b пусто, #a цело'; expected_a='привет '; observed_a=$ga; expected_b=''; observed_b=$gb; ok=$ok; agent_log=@($lines | % { try { $_ | ConvertFrom-Json } catch { $_ } }); input='Hyper-V Msvm_Keyboard'; verified_by=$a.verifier } | ConvertTo-Json -Compress -Depth 6) | Add-Content $out -Encoding UTF8
    "{0} t7 ok={1} a=[{2}] b=[{3}]" -f $an,$ok,$ga,$gb
  }
  if ($Tests -contains 'race') {
    foreach ($d in 15, 0) {
      for ($i = 1; $i -le 5; $i++) {
        Begin-Test $a $EN
        $sw = [Diagnostics.Stopwatch]::StartNew()
        & "$VmDir\send-keys.ps1" -Keys 'ghbdtn vbh ghbdtn vbh ' -DelayMs $d
        $ms = $sw.ElapsedMilliseconds
        Start-Sleep -Milliseconds 1500
        Rec $an "race-d$d-$i" "быстрый набор, send-keys DelayMs=$d" 'ghbdtn vbh ghbdtn vbh ' $d 'привет мир привет мир ' (& $a.read) $RU "send-keys всего ${ms} мс на 22 нажатия"
      }
    }
  }
}
