# Часть B: адресная строка Chrome (омнибокс, автодополнение). Нажатия — Hyper-V; значение поля — ls-spike read (UIA), снимок экрана.
$env:LS_VM_ROOT = 'C:\Projects\Language Switcher\vm-data'
. "$PSScriptRoot\m2-lib.ps1"
$out = Join-Path $Repo 'spikes\results\b-omnibox.jsonl'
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
  Add-Rec ([ordered]@{ app='Chrome 158.0.8127.108'; field='омнибокс (адресная строка)'; scenario=$scn; desc=$desc; page=$page; agent=$(if($agentOn){'scan, пауза 3 мс'}else{'нет (контроль)'}); typed=$typed; expected=$exp; observed_value=$r.text; read_source=$r.source; text_ok=($r.text -ceq $exp); layout_expected=$expLay; layout_observed=$fg.layout; layout_ok=($fg.layout -eq $expLay); agent_log=@($lg); input='Hyper-V Msvm_Keyboard'; run='2 (журнал агента снят)'; verified_by='ls-spike read (UIA значение поля) + снимок экрана' })
  "{0}: got=[{1}] exp=[{2}] text_ok={3} lay={4}" -f $scn, $r.text, $exp, ($r.text -ceq $exp), $fg.layout
}
# --- 1. без совпадений в истории
Start-Chrome 'file:///C:/ls/pages/fields.html'
$null = SpikeJ 'activate Chrome'
foreach ($i in 1..2) { $null = SpikeJ 'read' }
Start-Agent 'o1' 3 'scan'
Run 'o1' 'ghbdtn_ в пустой адресной строке (история без совпадений)' 'fields.html' $true 'ghbdtn ' $null 'привет ' $RU
Start-Agent 'o1u' 3 'scan'
Run 'o1u' 'ghbdtn_ -> Backspace (отмена) в адресной строке' 'fields.html' $true 'ghbdtn ' { Key-Backspace } 'ghbdtn ' $EN
Start-Agent 'o1c' 3 'scan'
Run 'o1c' 'cgfcb,j_ (запятая — буква) в адресной строке' 'fields.html' $true 'cgfcb,j ' $null 'спасибо ' $RU
# --- 2. в истории есть ghbdtnabc.localhost — инлайн-автодополнение
Start-Chrome 'http://ghbdtnabc.localhost:8099/'
Stop-Agent
Run 'o2ctl' 'КОНТРОЛЬ без агента: набор ghbdtn (без пробела), в истории ghbdtnabc.localhost' 'ghbdtnabc.localhost:8099' $false 'ghbdtn' $null 'ghbdtn' $EN
Start-Agent 'o2' 3 'scan'
Run 'o2' 'ghbdtn_ при автодополнении из истории (ghbdtnabc.localhost)' 'ghbdtnabc.localhost:8099' $true 'ghbdtn ' $null 'привет ' $RU
Start-Agent 'o2u' 3 'scan'
Run 'o2u' 'ghbdtn_ при автодополнении -> Backspace' 'ghbdtnabc.localhost:8099' $true 'ghbdtn ' { Key-Backspace } 'ghbdtn ' $EN
Stop-Agent


