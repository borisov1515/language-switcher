# A2: агент с хуком, гонка и отмена. Вариант агента: режим (uni|scan) и пауза. Нажатия — Hyper-V (send-keys.ps1), проверка независимая.
param([string[]]$Apps = @('notepad','edge'), [int]$Reps = 10, [string]$OutName = 'a2.jsonl', [string[]]$Only = @('uni0','uni10','scan0','scan3'), [switch]$NoRace, [switch]$UndoOnly)
. "$PSScriptRoot\m2-lib.ps1"
$out = Join-Path $Repo "spikes\results\$OutName"
$edgeExe = 'C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe'
$EN='04090409'; $RU='04190419'
$variants = @(@('uni',0),@('uni',10),@('scan',0),@('scan',3))
function Parse-Title($t, $f) { if ($t -match "$f=(`"(?:[^`"\\]|\\.)*`")") { $Matches[1] | ConvertFrom-Json } else { $null } }
$AppDefs = @{
  notepad = @{ title='n1.txt'; field='Notepad 11.2605.34.0 (RichEditD2DPT)'; verifier='файл n1.txt после Ctrl+S'
    start = { $null = Guest { Set-Content C:\ls\n1.txt '' -NoNewline }; & "$VmDir\guest-ui.ps1" -Exe notepad.exe -Arguments 'C:\ls\n1.txt'; Start-Sleep 4 }
    reset = { Key-Ctrl 'a'; Start-Sleep -Milliseconds 100; Key-Backspace; Start-Sleep -Milliseconds 300 }
    read  = { Key-Ctrl 's'; Start-Sleep -Milliseconds 1000; ((Guest { Get-Content C:\ls\n1.txt -Raw -Encoding UTF8 }) -join '').TrimEnd("`r","`n") } }
  edge = @{ title='ls-spike fields'; field='Edge 152.0.4191.66, textarea #a (Chrome_WidgetWin_1)'; verifier='заголовок окна (a=...)'
    start = { & "$VmDir\guest-ui.ps1" -Exe $edgeExe -Arguments '--no-first-run --disable-features=msEdgeWelcomePage --no-default-browser-check --user-data-dir=C:\ls\edge-prof --new-window file:///C:/ls/pages/fields.html'; Start-Sleep 12 }
    reset = { Send-Scan ([byte[]](0x3F,0xBF)); Start-Sleep -Milliseconds 2200 }
    read  = { Parse-Title (SpikeJ 'fg').title 'a' } }
}
$script:logFile = ''; $script:logPos = 0
function Log-New { $f = $script:logFile; $all = @(Guest ([scriptblock]::Create("if (Test-Path '$f') { Get-Content '$f' -Encoding UTF8 }"))); $n = $all.Count; $new = @($all | Select-Object -Skip $script:logPos); $script:logPos = $n; $new | % { try { $_ | ConvertFrom-Json } catch { $_ } } }
function Rec($o) { ($o | ConvertTo-Json -Compress -Depth 6) | Add-Content $out -Encoding UTF8 }
foreach ($an in $Apps) {
  $a = $AppDefs[$an]
  $null = Guest { Get-Process notepad,msedge -EA 0 | Stop-Process -Force; Start-Sleep 2 }; & $a.start
  foreach ($v in ($variants | ? { $Only -contains "$($_[0])$($_[1])" })) {
    $mode = $v[0]; $pace = $v[1]; $tag = "$mode$pace"
    $script:logFile = "C:\ls\a2-$an-$tag.log"; $script:logPos = 0
    $null = Guest { Get-Process ls-spike -EA 0 | Stop-Process -Force; Start-Sleep 1 }
    $lf = $script:logFile
    $null = Guest ([scriptblock]::Create("Remove-Item '$lf' -EA 0"))
    & "$VmDir\guest-ui.ps1" -Exe C:\ls\ls-spike.exe -Arguments "agent postfocus $lf $pace $mode"; Start-Sleep 4
    $null = SpikeJ "activate $($a.title)"
    foreach ($d in $(if ($NoRace -or $UndoOnly) { @() } else { 0, 15 })) { foreach ($i in 1..$Reps) {
      $null = SpikeJ "switch postfocus $EN"; & $a.reset; $null = Log-New
      $sw = [Diagnostics.Stopwatch]::StartNew()
      & "$VmDir\send-keys.ps1" -Keys 'ghbdtn vbh ghbdtn vbh ' -DelayMs $d
      $ms = $sw.ElapsedMilliseconds; Start-Sleep -Milliseconds 2000
      $got = & $a.read; $lay = (SpikeJ 'fg').layout; $lg = Log-New
      $exp = 'привет мир привет мир '
      Rec ([ordered]@{ app=$an; field=$a.field; agent=$tag; test='race'; send_keys_delay_ms=$d; rep=$i; send_keys_total_ms=$ms; expected=$exp; observed=$got; text_ok=($got -ceq $exp); layout_ok=($lay -eq $RU); layout=$lay
        total_ms=@($lg | ? { $_.event -eq 'fix' } | % { $_.total_ms }); queued_keys=@($lg | ? { $_.event -eq 'fix' } | % { $_.queued_keys }); agent_log=$lg; input='Hyper-V Msvm_Keyboard'; verified_by=$a.verifier })
      "{0} {1} d{2} r{3}: ok={4} lay={5} got=[{6}]" -f $an,$tag,$d,$i,($got -ceq $exp),$lay,$got
    } }
    if ($UndoOnly) {
      # отмена без чтения между шагами (Ctrl+S для чтения в Notepad сбрасывает «последнее исправление» агента): набрать, Backspace, один раз прочитать
      $null = SpikeJ "switch postfocus $EN"; & $a.reset; $null = Log-New
      Type-Keys 'cgfcb,j ' 60; Start-Sleep -Milliseconds 2000; Key-Backspace; Start-Sleep -Milliseconds 2000
      $g2 = & $a.read; $l2 = (SpikeJ 'fg').layout; $lg2 = Log-New
      Rec ([ordered]@{ app=$an; field=$a.field; agent=$tag; test='undo-noread'; expected='cgfcb,j '; observed=$g2; text_ok=($g2 -ceq 'cgfcb,j '); layout_ok=($l2 -eq $EN); layout=$l2; agent_log=@($lg2); input='Hyper-V Msvm_Keyboard'; verified_by=$a.verifier })
      "{0} {1} undo-noread=[{2}] lay={3}" -f $an,$tag,$g2,$l2
      continue
    }    # спасибо + отмена (один раз на вариант), пауза 60 мс
    $null = SpikeJ "switch postfocus $EN"; & $a.reset; $null = Log-New
    Type-Keys 'cgfcb,j ' 60; Start-Sleep -Milliseconds 2000; $g1 = & $a.read; $l1 = (SpikeJ 'fg').layout; $lg1 = Log-New
    Key-Backspace; Start-Sleep -Milliseconds 2000; $g2 = & $a.read; $l2 = (SpikeJ 'fg').layout; $lg2 = Log-New
    Rec ([ordered]@{ app=$an; field=$a.field; agent=$tag; test='спасибо+undo'; step1_expected='спасибо '; step1_observed=$g1; step1_ok=($g1 -ceq 'спасибо '); step1_layout=$l1; step2_expected='cgfcb,j '; step2_observed=$g2; step2_ok=($g2 -ceq 'cgfcb,j '); step2_layout_ok=($l2 -eq $EN); step2_layout=$l2; agent_log=(@($lg1) + @($lg2)); input='Hyper-V Msvm_Keyboard'; verified_by=$a.verifier })
    "{0} {1} спасибо=[{2}] undo=[{3}] layouts {4}/{5}" -f $an,$tag,$g1,$g2,$l1,$l2
  }
}
$null = Guest { Get-Process ls-spike -EA 0 | Stop-Process -Force }




