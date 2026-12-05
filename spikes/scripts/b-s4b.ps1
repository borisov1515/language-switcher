# Часть B / S4b: ls-spike read — источник (value/text), совпадение с набранным текстом и время. Notepad, Chrome, Edge, VS Code (txt и js).
# Текст набирается ls-spike inject (Unicode-пакеты, пауза 10 мс) — искусственный абзац; проверка — сравнение прочитанного с набранным.
param([string[]]$Apps = @('notepad','chrome','edge','vstxt','vsjs'), [int]$Reps = 3, [string]$OutName = 'b-s4b.jsonl', [string]$Note = '')
$env:LS_VM_ROOT = 'C:\Projects\Language Switcher\vm-data'
. "$PSScriptRoot\m2-lib.ps1"
$out = Join-Path $Repo "spikes\results\$OutName"
$chrome = 'C:\Program Files\Google\Chrome\Application\chrome.exe'
$edge = 'C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe'
$short = 'Привет, коллеги! Завтра в десять утра встречаемся в офисе, чтобы обсудить план работ на следующую неделю. Пожалуйста, принесите документы и ноутбуки. Если у кого-то возникнут вопросы, пишите заранее, мы постараемся ответить на все до встречи.'
$long = (1..8 | % { $short }) -join ' '
function Add-Rec($o) { ($o | ConvertTo-Json -Compress -Depth 5) | Add-Content $out -Encoding UTF8 }
$defs = @{
  notepad = @{ app='Notepad 11.2605.34.0'; field='WinUI RichEditD2DPT'; title='n1.txt'; start={ Guest { Get-Process notepad -EA SilentlyContinue | Stop-Process -Force }; Start-Sleep 1; & "$VmDir\guest-ui.ps1" -Exe notepad.exe -Arguments 'C:\ls\n1.txt'; Start-Sleep 3 }; reset={ Key-Ctrl 'a'; Start-Sleep -Milliseconds 150; Key-Backspace; Start-Sleep -Milliseconds 300 } }
  chrome  = @{ app='Chrome 158.0.8127.108'; field='textarea #a'; title='ls-spike fields'; start={ Guest { Get-Process chrome,msedge -EA SilentlyContinue | Stop-Process -Force }; Start-Sleep 2; & "$VmDir\guest-ui.ps1" -Exe $chrome -Arguments '--user-data-dir=C:\ls\chrome-prof file:///C:/ls/pages/fields.html'; Start-Sleep 5 }; reset={ Send-Scan ([byte[]](0x3F,0xBF)); Start-Sleep -Milliseconds 2200 } }
  edge    = @{ app='Edge 152.0.4191.66'; field='textarea #a'; title='ls-spike fields'; start={ Guest { Get-Process chrome,msedge -EA SilentlyContinue | Stop-Process -Force }; Start-Sleep 2; & "$VmDir\guest-ui.ps1" -Exe $edge -Arguments '--user-data-dir=C:\ls\edge-prof file:///C:/ls/pages/fields.html'; Start-Sleep 5 }; reset={ Send-Scan ([byte[]](0x3F,0xBF)); Start-Sleep -Milliseconds 2200 } }
  vstxt   = @{ app='VS Code 1.149.0'; field='vs1.txt (Plain Text)'; title='vs1.txt'; start={ }; reset={ Key-Ctrl 'a'; Start-Sleep -Milliseconds 150; Key-Backspace; Start-Sleep -Milliseconds 300 } }
  vsjs    = @{ app='VS Code 1.149.0'; field='vs2.js (JavaScript)'; title='vs2.js'; start={ }; reset={ Key-Ctrl 'a'; Start-Sleep -Milliseconds 150; Key-Backspace; Start-Sleep -Milliseconds 300 } }
}
foreach ($an in ($Apps -split ',')) {
  $d = $defs[$an]; & $d.start
  foreach ($case in @(@('abzac',$short), @('long',$long))) {
    $null = SpikeJ "activate $($d.title)"; & $d.reset
    $t = $case[1]; $inj = SpikeJ "inject 0 `"$t`" 10" 120; Start-Sleep -Milliseconds 700
    for ($i = 1; $i -le $Reps; $i++) {
      $r = SpikeJ 'read'
      $got = $r.text
      $ok = ($got -ceq $t); $pref = if ($got.Length -ge 1) { $t.StartsWith($got) } else { $false }
      Add-Rec ([ordered]@{ app=$d.app; field=$d.field; case=$case[0]; typed_chars=$t.Length; call=$i; source=$r.source; control_type=$r.control_type; class=$r.class; is_password=$r.is_password; read_chars=$got.Length; text_equal=$ok; read_is_prefix=$pref; ms=$r.ms; inject_total_ms=$inj.total_ms; note=$Note; input='ls-spike inject (SendInput Unicode, пауза 10 мс)'; verified_by='сравнение прочитанного текста с набранным (-ceq)' })
      "{0} {1} call{2}: source={3} chars={4}/{5} equal={6} prefix={7} ms={8} class={9}" -f $an,$case[0],$i,$r.source,$got.Length,$t.Length,$ok,$pref,$r.ms,$r.class
    }
  }
  Shot "b-s4b-$an"
}



