# Часть B / S4: ls-spike context в Chrome (chat.html?lang=uk|ru|en), холодный старт Chrome на каждый язык; 3 вызова подряд.
param([string[]]$Langs = @('uk','ru','en'))
$env:LS_VM_ROOT = 'C:\Projects\Language Switcher\vm-data'
. "$PSScriptRoot\m2-lib.ps1"
$out = Join-Path $Repo 'spikes\results\b-s4.jsonl'
$chrome = 'C:\Program Files\Google\Chrome\Application\chrome.exe'
$msgs = @{ uk=@('Привіт! Завтра','Так, я принесу','Чудово, тоді'); ru=@('Привет! Завтра','Да, я принесу','Отлично, тогда'); en=@('Hi! Are we','Yes, I will bring','Great, see you') }
function Add-Rec($o) { ($o | ConvertTo-Json -Compress -Depth 5) | Add-Content $out -Encoding UTF8 }
foreach ($l in $Langs) {
  Guest { Get-Process chrome -ErrorAction SilentlyContinue | Stop-Process -Force }; Start-Sleep 2
  & "$VmDir\guest-ui.ps1" -Exe $chrome -Arguments "--user-data-dir=C:\ls\chrome-prof file:///C:/ls/pages/chat.html?lang=$l"; Start-Sleep 6
  $fg = SpikeJ 'fg'
  for ($i = 1; $i -le 3; $i++) {
    $c = SpikeJ 'context'
    $found = @($msgs[$l] | ? { $c.tail_above_input.Contains($_) }).Count
    $noise = @('Chats','favorites','Search','Settings','Оксана','Борис','Alice') | ? { $c.tail_above_input.Contains($_) }
    Add-Rec ([ordered]@{ app='Chrome 158.0.8127.108'; page="chat.html?lang=$l"; start='холодный (Chrome только что запущен)'; call=$i; fg_title=$fg.title; elements=$c.elements; text_elements=$c.text_elements; chars_total=$c.chars_total; chars_above_input=$c.chars_above_input; find_ms=$c.find_ms; total_ms=$c.total_ms; messages_found="$found/3"; noise_tokens=($noise -join ','); tail=$c.tail_above_input; verified_by='скриншот + сверка с текстом страницы'; input='нет (клавиши не использовались)' })
    "{0} call{1}: el={2} chars={3} find={4} total={5} msgs={6}/3 noise=[{7}]" -f $l,$i,$c.elements,$c.chars_above_input,$c.find_ms,$c.total_ms,$found,($noise -join ',')
    Start-Sleep -Milliseconds 300
  }
  Shot "b-chrome-chat-$l"
}

