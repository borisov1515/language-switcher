# Часть B: адресная строка Chrome (омнибокс, автодополнение). Нажатия — Hyper-V; значение поля — ls-spike read (UIA), снимок экрана.
$env:LS_VM_ROOT = 'C:\Projects\Language Switcher\vm-data'
. "$PSScriptRoot\m2-lib.ps1"
$out = Join-Path $Repo 'spikes\results\b-omnibox-pace.jsonl'
$chrome = 'C:\Program Files\Google\Chrome\Application\chrome.exe'
$EN='04090409'; $RU='04190419'
function Add-Rec($o) { ($o | ConvertTo-Json -Compress -Depth 6) | Add-Content $out -Encoding UTF8 }
function Ctrl-L { Send-Scan ([byte[]](0x1D,0x26,0xA6,0x9D)) }
function Start-Chrome($url) { Guest { Get-Process chrome -EA SilentlyContinue | Stop-Process -Force }; Start-Sleep 2; & "$VmDir\guest-ui.ps1" -Exe $chrome -Arguments "--user-data-dir=C:\ls\chrome-prof $url"; Start-Sleep 6 }
function Start-Agent($tag, $pace, $mode) {
  Guest { Get-Process ls-spike -EA SilentlyContinue | Stop-Process -Force; Remove-Item C:\ls\b-omni-*.log -EA SilentlyContinue }; Start-Sleep 1
  & "$VmDir\guest-ui.ps1" -Exe C:\ls\ls-spike.exe -Arguments "agent postfocus C:\ls\b-omni-$tag.log $pace $mode"; Start-Sleep 4 }
function Stop-Agent { Guest { Get-Process ls-spike -EA SilentlyContinue | Stop-Process -Force } }
function Agent-Log($tag) { $p = "C:\ls\b-omni-$tag.log"; @(Guest { $tag = $using:tag;  if (Test-Path "C:\ls\b-omni-$tag.log") { Get-Content "C:\ls\b-omni-$tag.log" -Encoding UTF8 } }) | % { try { $_ | ConvertFrom-Json } catch { $_ } } }
function Omni-Reset { Ctrl-L; Start-Sleep -Milliseconds 400; Key-Ctrl 'a'; Start-Sleep -Milliseconds 150; Key-Backspace; Start-Sleep -Milliseconds 500 }
function Run($scn, $desc, $page, $agentOn, $typed, $afterKeys, $exp, $expLay) {
  $null = SpikeJ 'activate Chrome'; $null = SpikeJ "switch postfocus $EN"; Omni-Reset
  if ($agentOn) { $null = Agent-Log 'x' }
  Type-Keys $typed 60; Start-Sleep -Milliseconds 1500
  if ($afterKeys) { & $afterKeys; Start-Sleep -Milliseconds 1200 }
  $r = SpikeJ 'read'; $fg = SpikeJ 'fg'; Shot "b-omni-$scn"
  $lg = if ($agentOn) { Agent-Log $scn } else { @() }
  Add-Rec ([ordered]@{ app='Chrome 158.0.8127.108'; field='омнибокс (адресная строка)'; scenario=$scn; desc=$desc; page=$page; agent=$(if($agentOn){'scan, пауза 3 мс'}else{'нет (контроль)'}); typed=$typed; expected=$exp; observed_value=$r.text; read_source=$r.source; text_ok=($r.text -ceq $exp); layout_expected=$expLay; layout_observed=$fg.layout; layout_ok=($fg.layout -eq $expLay); agent_log=@($lg); input='Hyper-V Msvm_Keyboard'; run='pace-sweep'; verified_by='ls-spike read (UIA значение поля) + снимок экрана' })
  "{0}: got=[{1}] exp=[{2}] text_ok={3} lay={4}" -f $scn, $r.text, $exp, ($r.text -ceq $exp), $fg.layout
}
# Развёртка по паузе агента при автодополнении из истории (ghbdtnabc.localhost в истории): 3 повтора на значение. Агент scan.
Stop-Agent
foreach ($pace in 3, 15, 30, 60) {
  foreach ($rep in 1..3) {
    $tag = "p$pace-$rep"
    Start-Agent $tag $pace 'scan'
    Run "pace$pace-$rep" "ghbdtn_ с автодополнением из истории, пауза агента $pace мс (повтор $rep)" 'ghbdtnabc.localhost:8099 в истории' $true 'ghbdtn ' $null 'привет ' $RU
  }
}
Stop-Agent
