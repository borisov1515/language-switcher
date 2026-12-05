# Раунд 3, B5 / С4: ls-spike context (чтение переписки над полем ввода) на chat.html?lang=en|ru|uk, холодный запуск браузера, 3 вызова подряд.
# Браузеры: chrome, edge (firefox — только после разрешения владельца на принятие условий, см. отчёт). Без учётных записей и сети.
param([string[]]$Browsers = @('edge','chrome'), [string[]]$Langs = @('uk','ru','en'), [string]$Out = 'c-b5.jsonl')
. "$PSScriptRoot\c-lib.ps1"
$msgs = @{ uk=@('Привіт! Завтра','Так, я принесу','Чудово, тоді'); ru=@('Привет! Завтра','Да, я принесу','Отлично, тогда'); en=@('Hi! Are we','Yes, I will bring','Great, see you') }
foreach ($br in $Browsers) {
  foreach ($l in $Langs) {
    Start-Browser $br @("file:///C:/ls/pages/chat.html?lang=$l")
    $null = SpikeJ "activate $(Win-Title $br)"
    $fg = SpikeJ 'fg'
    for ($i = 1; $i -le 3; $i++) {
      $c = SpikeJ 'context'
      $found = @($msgs[$l] | ? { $c.tail_above_input.Contains($_) }).Count
      $noise = @('Chats','Search','Settings','Оксана','Борис','Alice') | ? { $c.tail_above_input.Contains($_) }
      Add-Rec $Out ([ordered]@{ step='C4/B5'; app=$Versions[$br]; page="chat.html?lang=$l"; start='холодный (браузер только что запущен, профиль без истории)'; call=$i; fg_title=$fg.title; elements=$c.elements; text_elements=$c.text_elements; chars_total=$c.chars_total; chars_above_input=$c.chars_above_input; find_ms=$c.find_ms; total_ms=$c.total_ms; messages_found="$found/3"; noise_tokens=($noise -join ','); tail=$c.tail_above_input; verified_by='ls-spike context + сверка с текстом страницы + снимок'; })
      "{0} {1} call{2}: el={3} chars={4} find={5} total={6} msgs={7}/3 noise=[{8}]" -f $br,$l,$i,$c.elements,$c.chars_above_input,$c.find_ms,$c.total_ms,$found,($noise -join ',')
      Start-Sleep -Milliseconds 300
    }
    $null = Shot "c-b5-$br-$l"
  }
}
Stop-Procs @('chrome','msedge')
