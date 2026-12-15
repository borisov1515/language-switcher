# Задача 6 (15 декабря): сборка a4deae6 (= 5fb50c9, чтение абзацев Writer через LegacyIAccessible, + настройка read_own,
# по умолчанию выключена), только ВМ LS-Test. Снимок m4-apps восстанавливается один раз, дальше всё в той же ВМ:
#  1) Writer, документ w4-ru.odt и w4-en.odt: программа до Writer, запуск с заставкой и --nologo, по 3; после щелчка
#     раскладка через 1 с и строки context; Alt+Tab из Блокнота в тот же Writer (mx-order.ps1 -LangCheck);
#  2) короткая регрессия стенда: Edge и Chrome, пауза 400 мс, части chats, tall, hidden, controls, memory, метка app13w.
# В конце ВМ на снимок m3-pre и выключается. Журналы: mx-writer-order\run-a4-*.log и chat-vm\run-app13w.log.
# -Interop: сборка Interop.UIA.dll для mxq/mxw (создаётся на месте из UIAutomationCore.dll, в репозиторий не входит).
# -WriterOnly: только опыты в Writer, затем ВМ на m3-pre и выключить.
param([string]$Interop = (Join-Path $PSScriptRoot 'Interop.UIA.dll'), [switch]$WriterOnly)
$repo = (Resolve-Path (Join-Path $PSScriptRoot '..\..\..')).Path
$build = 'C:\Projects\Language Switcher\candidate-builds\typoglot-a4deae6.exe'
$env:LS_VM_ROOT = 'C:\Projects\Language Switcher\vm-data'
& "$PSScriptRoot\run-order.ps1" -Name a4-ru -Modes 'a~splash', 'a' -Reps 3 -Build $build -Prefix 'a4-ru-' -Doc ru -LangCheck -Interop $Interop
& "$PSScriptRoot\run-order.ps1" -Name a4-en -Modes 'a~splash', 'a' -Reps 3 -Build $build -Prefix 'a4-en-' -Doc en -LangCheck -NoRestore -Interop $Interop
$log = Join-Path $repo 'spikes\results\chat-vm\run-app13w.log'
if ($WriterOnly) { $log = Join-Path $repo 'spikes\results\chat-vm\mx-writer-order\run-a4-en.log' }
Set-Location $repo
if (-not $WriterOnly) { try {
  & .\spikes\scripts\chat-vm.ps1 -Parts chats,tall,hidden,controls,memory -Browsers edge,chrome -PauseMs 400 -InfoPauses @() -Tag app13w -AgentCommit a4deae6 `
    -App 'C:\ls\app\typoglot.exe' -CopyApp $build *>&1 | ForEach-Object { "$_" } | Out-File -Encoding utf8 $log
  "LAUNCHER: script returned $((Get-Date).ToUniversalTime().ToString('s'))Z" | Out-File -Encoding utf8 -Append $log
} catch { "LAUNCHER: script threw: $($_.Exception.Message) at $($_.InvocationInfo.ScriptLineNumber)" | Out-File -Encoding utf8 -Append $log } }
& "$repo\tools\vm\checkpoint.ps1" -Restore m3-pre *>&1 | Out-File -Encoding utf8 -Append $log
Stop-VM -Name 'LS-Test' -TurnOff -Force -ErrorAction SilentlyContinue
"LAUNCHER: VM restored to m3-pre and turned off; state $((Get-VM -Name 'LS-Test').State)" | Out-File -Encoding utf8 -Append $log