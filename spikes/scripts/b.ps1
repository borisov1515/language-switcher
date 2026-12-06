# Часть B: S1 и S2 в реальных приложениях (Chrome, VS Code). Ввод — Hyper-V; подтверждение — заголовок окна / файл после Ctrl+S.
param([string[]]$Apps = @('chrome','vstxt','vsjs'), [string[]]$Parts = @('s1','s2'), [string[]]$Only = @('scan3','scan0','uni0'), [string]$Tag = '')
. "$PSScriptRoot\m2-lib.ps1"
$EN='04090409'; $RU='04190419'; $UK='04220422'
$o1 = Join-Path $Repo 'spikes\results\b-s1.jsonl'; $o2 = Join-Path $Repo 'spikes\results\b-s2.jsonl'
function Parse-Title($t, $f) { if ($t -match "$f=(`"(?:[^`"\\]|\\.)*`")") { $Matches[1] | ConvertFrom-Json } else { $null } }
$readFile = { param($p) Key-Ctrl 's'; Start-Sleep -Milliseconds 1200; ((Guest ([scriptblock]::Create("Get-Content '$p' -Raw -Encoding UTF8"))) -join '').TrimEnd("`r","`n") }
$AppDefs = @{
  chrome = @{ title='ls-spike fields'; field='Chrome 158.0.8127.108, textarea #a'; verifier='заголовок окна (a=...)'
    reset = { Send-Scan ([byte[]](0x3F,0xBF)); Start-Sleep -Milliseconds 2200 }
    read  = { Parse-Title (SpikeJ 'fg').title 'a' } }
  vstxt = @{ title='vs1.txt'; field='VS Code 1.149.0, vs1.txt (Plain Text)'; verifier='файл C:\ls\vs1.txt после Ctrl+S'
    reset = { Key-Ctrl 'a'; Start-Sleep -Milliseconds 150; Key-Backspace; Start-Sleep -Milliseconds 400 }
    read  = { & $readFile 'C:\ls\vs1.txt' } }
  vsjs = @{ title='vs2.js'; field='VS Code 1.149.0, vs2.js (JavaScript)'; verifier='файл C:\ls\vs2.js после Ctrl+S'
    reset = { Key-Ctrl 'a'; Start-Sleep -Milliseconds 150; Key-Backspace; Start-Sleep -Milliseconds 400 }
    read  = { & $readFile 'C:\ls\vs2.js' } }
}
$script:logFile=''; $script:logPos=0
function Log-New { $f=$script:logFile; $all=@(Guest ([scriptblock]::Create("if (Test-Path '$f') { Get-Content '$f' -Encoding UTF8 }"))); $n=$all.Count; $new=@($all | Select-Object -Skip $script:logPos); $script:logPos=$n; $new | % { try { $_ | ConvertFrom-Json } catch { $_ } } }
function Add-Rec($file,$o) { ($o | ConvertTo-Json -Compress -Depth 6) | Add-Content $file -Encoding UTF8 }
$exp1 = @{ RU='ы'; UK='і'; EN='s' }
foreach ($an in $Apps) {
  $a = $AppDefs[$an]
  if ($Parts -contains 's1') {
    $null = Guest { Get-Process ls-spike -EA 0 | Stop-Process -Force }
    foreach ($tg in @(@('RU',$RU),@('UK',$UK),@('EN',$EN))) {
      $null = SpikeJ "activate $($a.title)"; & $a.reset
      $sw = SpikeJ "switch postfocus $($tg[1])"; Start-Sleep -Milliseconds 300
      Type-Keys 's' 60; Start-Sleep -Milliseconds 500; $got = & $a.read
      $r = [ordered]@{ app=$an; field=$a.field; focus_class=$sw.focus_class; method='postfocus'; target=$tg[0]; before=$sw.before; after=$sw.after; api_ok=$sw.ok; ms=$sw.ms; expected=$exp1[$tg[0]]; observed=$got; letter_ok=($got -ceq $exp1[$tg[0]]); input='Hyper-V Msvm_Keyboard'; verified_by=$a.verifier }
      Add-Rec $o1 $r; "{0} S1 {1}: api={2} {3}ms exp=[{4}] got=[{5}] fc={6}" -f $an,$tg[0],$sw.ok,$sw.ms,$exp1[$tg[0]],$got,$sw.focus_class
    }
  }
  if ($Parts -contains 's2') {
    foreach ($v in @(@('scan',3),@('scan',0),@('uni',0)) | ? { $Only -contains "$($_[0])$($_[1])" }) {
      $mode=$v[0]; $pace=$v[1]; $vt="$mode$pace"
      $script:logFile = "C:\ls\b-$an-$vt$Tag.log"; $script:logPos = 0; $lf=$script:logFile
      $null = Guest { Get-Process ls-spike -EA 0 | Stop-Process -Force; Start-Sleep 1 }
      $null = Guest ([scriptblock]::Create("Remove-Item '$lf' -EA 0"))
      & "$VmDir\guest-ui.ps1" -Exe C:\ls\ls-spike.exe -Arguments "agent postfocus $lf $pace $mode"; Start-Sleep 4
      $null = SpikeJ "activate $($a.title)"
      function One($id,$typed,$exp,$expLay,$delay,$steps) {
        $null = SpikeJ "switch postfocus $EN"; & $a.reset; $null = Log-New
        & $steps
        $got = & $a.read; $lay = (SpikeJ 'fg').layout; $lg = Log-New
        $r = [ordered]@{ app=$an; field=$a.field; agent=$vt; test=$id; typed=$typed; expected=$exp; observed=$got; text_ok=($got -ceq $exp); layout_expected=$expLay; layout_observed=$lay; layout_ok=($lay -eq $expLay)
          total_ms=@($lg | ? { $_.event -eq 'fix' } | % { $_.total_ms }); queued_keys=@($lg | ? { $_.event -eq 'fix' } | % { $_.queued_keys }); agent_log=@($lg); input='Hyper-V Msvm_Keyboard'; verified_by=$a.verifier }
        Add-Rec $o2 $r; "{0} {1} {2}: ok={3} lay={4} got=[{5}]" -f $an,$vt,$id,($r.text_ok -and $r.layout_ok),$lay,$got
      }
      One 't1a' 'ghbdtn ' 'привет ' $RU 60 { Type-Keys 'ghbdtn ' 60; Start-Sleep -Milliseconds 1500 }
      One 't1b' 'ghbdtn vbh ' 'привет мир ' $RU 60 { Type-Keys 'ghbdtn ' 60; Start-Sleep -Milliseconds 1500; Type-Keys 'vbh ' 60; Start-Sleep -Milliseconds 1000 }
      One 't4' 'cgfcb,j ' 'спасибо ' $RU 60 { Type-Keys 'cgfcb,j ' 60; Start-Sleep -Milliseconds 1500 }
      One 'undo' 'ghbdtn + Backspace' 'ghbdtn ' $EN 60 { Type-Keys 'ghbdtn ' 60; Start-Sleep -Milliseconds 1500; Key-Backspace; Start-Sleep -Milliseconds 1500 }
      One 'undo-comma' 'cgfcb,j + Backspace' 'cgfcb,j ' $EN 60 { Type-Keys 'cgfcb,j ' 60; Start-Sleep -Milliseconds 1500; Key-Backspace; Start-Sleep -Milliseconds 1500 }
      foreach ($i in 1..5) { One "race0-$i" 'ghbdtn vbh ghbdtn vbh ' 'привет мир привет мир ' $RU 0 { & "$VmDir\send-keys.ps1" -Keys 'ghbdtn vbh ghbdtn vbh ' -DelayMs 0; Start-Sleep -Milliseconds 2000 } }
    }
  }
}
$null = Guest { Get-Process ls-spike -EA 0 | Stop-Process -Force }
