# Раунд 3, B5 / С4 для Firefox 161.0.1: ls-spike context на chat.html?lang=en|ru|uk, холодный запуск браузера (профиль C:\ls\ff-prof), 3 вызова подряд. Без сети и учётных записей.
param([string[]]$Langs = @('uk','ru','en'), [string]$Out = 'c-b5.jsonl')
. "$PSScriptRoot\c-lib.ps1"
$msgs = @{ uk=@('Привіт! Завтра','Так, я принесу','Чудово, тоді'); ru=@('Привет! Завтра','Да, я принесу','Отлично, тогда'); en=@('Hi! Are we','Yes, I will bring','Great, see you') }
foreach ($l in $Langs) {
  Stop-Procs @('firefox'); Start-Sleep 3
  & "$VmDir\guest-ui.ps1" -Exe 'C:\Program Files\Mozilla Firefox\firefox.exe' -Arguments "-no-remote -profile C:\ls\ff-prof file:///C:/ls/pages/chat.html?lang=$l"; Start-Sleep 10
  $null = SpikeJ 'activate Firefox'
  $fg = SpikeJ 'fg'
  for ($i = 1; $i -le 3; $i++) {
    $c = SpikeJ 'context'
    $found = @($msgs[$l] | ? { $c.tail_above_input.Contains($_) }).Count
    $noise = @('Chats','Search','Settings','Оксана','Борис','Alice') | ? { $c.tail_above_input.Contains($_) }
    Add-Rec $Out ([ordered]@{ step='C4/B5'; app='Firefox 161.0.1'; page="chat.html?lang=$l"; start='холодный (Firefox только что запущен, профиль без истории)'; call=$i; fg_title=$fg.title; elements=$c.elements; text_elements=$c.text_elements; chars_total=$c.chars_total; chars_above_input=$c.chars_above_input; find_ms=$c.find_ms; total_ms=$c.total_ms; messages_found="$found/3"; noise_tokens=($noise -join ','); tail=$c.tail_above_input; verified_by='ls-spike context + сверка с текстом страницы + снимок' })
    "ff {0} call{1}: el={2} chars={3} find={4} total={5} msgs={6}/3 noise=[{7}]" -f $l,$i,$c.elements,$c.chars_above_input,$c.find_ms,$c.total_ms,$found,($noise -join ',')
    Start-Sleep -Milliseconds 300
  }
  $null = Shot "c-b5-firefox-$l"
}
Stop-Procs @('firefox')
