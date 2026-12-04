# S4: чтение контекста ls-spike context в Edge (chat.html?lang=uk|ru|en), Notepad, Проводник. Результат: spikes/results/s4.jsonl
. "$PSScriptRoot\m2-lib.ps1"
$out = Join-Path $Repo 'spikes\results\s4.jsonl'
$edge = 'C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe'
$msgs = @{ uk=@('Привіт! Завтра','Так, я принесу','Чудово, тоді'); ru=@('Привет! Завтра','Да, я принесу','Отлично, тогда'); en=@('Hi! Are we','Yes, I will bring','Great, see you') }
function Add-Rec($o) { ($o | ConvertTo-Json -Compress -Depth 5) | Add-Content $out -Encoding UTF8 }
foreach ($l in 'uk','ru','en') {
  & "$VmDir\guest-ui.ps1" -Exe $edge -Arguments "--user-data-dir=C:\ls\edge-prof file:///C:/ls/pages/chat.html?lang=$l"; Start-Sleep 5
  $fg = SpikeJ 'fg'
  for ($i = 1; $i -le 3; $i++) {
    $c = SpikeJ 'context'
    $found = @($msgs[$l] | ? { $c.tail_above_input.Contains($_) }).Count
    $noise = @('Chats','favorites','Search','Settings','Оксана','Борис','Alice') | ? { $c.tail_above_input.Contains($_) }
    Add-Rec ([ordered]@{ app='Edge 152'; page="chat.html?lang=$l"; call=$i; fg_title=$fg.title; elements=$c.elements; text_elements=$c.text_elements; chars_total=$c.chars_total; chars_above_input=$c.chars_above_input; find_ms=$c.find_ms; total_ms=$c.total_ms; messages_found="$found/3"; noise_tokens=($noise -join ','); tail=$c.tail_above_input; verified_by='скриншот + сверка с текстом страницы'; input='нет (клавиши не использовались)' })
    "{0} call{1}: el={2} chars={3} find={4} total={5} msgs={6}/3 noise=[{7}]" -f $l,$i,$c.elements,$c.chars_above_input,$c.find_ms,$c.total_ms,$found,($noise -join ',')
  }
  Shot "s4-$l"
}
