# Регрессия стенда функции 2 на сборке be8be0b (метка app13, 15 декабря), только ВМ LS-Test: снимок m4-apps, программа
# candidate-builds\typoglot-be8be0b.exe, все части, Edge, Chrome и Firefox, пауза 400 мс и справочно 800 мс. В конце ВМ
# возвращается на снимок m3-pre и выключается. Вывод в spikes/results/chat-vm/run-app13.log.
$repo = (Resolve-Path (Join-Path $PSScriptRoot '..\..\..')).Path
$log = Join-Path $repo 'spikes\results\chat-vm\run-app13.log'
Set-Location $repo
$env:LS_VM_ROOT = 'C:\Projects\Language Switcher\vm-data'
try {
  & .\spikes\scripts\chat-vm.ps1 -Parts chats,canvas,listbox,tall,hidden,controls,immediate,windows,manual,memory,password,editor,load,word `
    -Browsers edge,chrome,firefox -PauseMs 400 -InfoPauses 800 -Tag app13 -AgentCommit be8be0b `
    -App 'C:\ls\app\typoglot.exe' -CopyApp 'C:\Projects\Language Switcher\candidate-builds\typoglot-be8be0b.exe' `
    -Restore -Snapshot m4-apps *>&1 | ForEach-Object { "$_" } | Out-File -Encoding utf8 $log
  "LAUNCHER: script returned $((Get-Date).ToUniversalTime().ToString('s'))Z" | Out-File -Encoding utf8 -Append $log
} catch { "LAUNCHER: script threw: $($_.Exception.Message) at $($_.InvocationInfo.ScriptLineNumber)" | Out-File -Encoding utf8 -Append $log }
& "$repo\tools\vm\checkpoint.ps1" -Restore m3-pre *>&1 | Out-File -Encoding utf8 -Append $log
Stop-VM -Name 'LS-Test' -TurnOff -Force -ErrorAction SilentlyContinue
"LAUNCHER: VM restored to m3-pre and turned off; state $((Get-VM -Name 'LS-Test').State)" | Out-File -Encoding utf8 -Append $log
