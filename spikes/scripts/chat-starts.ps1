# Функция 2: устойчивость запуска агента. Агент запускается -Starts раз подряд при фокусе в поле сообщения страницы
# chat.html (Edge, окно развёрнуто, открыт русский или английский чат); после каждого запуска записывается первая
# строка журнала ev=context (src, nodes, kind, trace, err), затем агент останавливается.
# Если первое чтение не src=near (неисправный экземпляр, см. spikes/results/chat-vm/README.md), до остановки агента
# дополнительно: щелчок по другому чату и Alt+Tab в Проводник и обратно; все строки журнала пишутся в запись.
#   chat-starts.ps1 [-Starts 20] [-Tag starts1] [-AgentCommit <хеш>] [-CopyAgent <путь на хосте>] [-Restore]
# Ввод — только клавиатура и мышь Hyper-V. К UI Automation стенд не обращается. Снимков экрана нет.
# Результат: spikes/results/chat-vm/<Tag>-starts.jsonl (строка на запуск).
param([int]$Starts = 20, [string]$Tag = 'starts1', [string]$AgentCommit = '', [string]$CopyAgent = '', [switch]$Restore, [string]$Snapshot = 'm3-pre')
$ErrorActionPreference = 'Stop'
if ($Restore) {
  $env:LS_VM_ROOT = 'C:\Projects\Language Switcher\vm-data'
  & "$PSScriptRoot\..\..\tools\vm\checkpoint.ps1" -Restore $Snapshot
  . "$PSScriptRoot\..\..\tools\vm\common.ps1"
  $ready = $false; $t0 = Get-Date
  while (-not $ready -and ((Get-Date) - $t0).TotalSeconds -lt 300) {
    try { $ready = [bool](Invoke-Command -VMName $VmName -Credential (Get-GuestCredential) -ErrorAction Stop -ScriptBlock { [bool](Get-Process explorer -ErrorAction SilentlyContinue) }) } catch { $ready = $false }
    if (-not $ready) { Start-Sleep 5 }
  }
  if (-not $ready) { throw "стенд: ВМ после восстановления снимка $Snapshot не ответила за 300 с" }
  Start-Sleep 10
}
. "$PSScriptRoot\accuracy-vm.ps1" -NoRun -Tag $Tag -AgentCommit $AgentCommit -NoShots
$ResChat = Join-Path $ResDir 'chat-vm'; New-Item -ItemType Directory -Force $ResChat | Out-Null
$OutFile = Join-Path $ResChat "$Tag-starts.jsonl"
$RunId = Get-Date -Format 'yyyyMMdd-HHmmss'
$OutsideWin = '"pages - File"'
# Точки мыши Hyper-V для развёрнутого окна Edge 1024x768, масштаб 100 % (калибровка chat-vm.ps1): кнопки чатов
$Pt = @{ en = @(124, 150); ru = @(124, 189); uk = @(124, 228) }
$script:Mouse = Get-CimAssociatedInstance -InputObject (Get-VmCim) -ResultClassName Msvm_SyntheticMouse
function Mouse-Click([int]$x, [int]$y) {
  Invoke-CimMethod -InputObject $script:Mouse -MethodName SetAbsolutePosition -Arguments @{ horizontalPosition = $x; verticalPosition = $y } | Out-Null
  Start-Sleep -Milliseconds 150
  Invoke-CimMethod -InputObject $script:Mouse -MethodName ClickButton -Arguments @{ buttonIndex = [uint32]1 } | Out-Null
}
function Key-AltTab { Send-Scan ([byte[]](0x38,0x0F,0x8F,0xB8)) }
function Title-Chat($t) { if ([string]$t -match '\|chat=([a-z]*)') { $Matches[1] } else { '' } }
function Open-Chat([string]$lang) {
  Mouse-Click $Pt[$lang][0] $Pt[$lang][1]; Start-Sleep -Milliseconds 900
  $f = (Ui @('fg'))[0]
  if ((Title-Chat $f.title) -ne $lang) { throw "стенд: щелчок по кнопке чата $lang не открыл его (впереди $($f.exe) [$($f.title)])" }
  $f
}
function Ctx-Of($lines) { @($lines | ? { $_ -like '*"ev":"context"*' } | % { $_ | ConvertFrom-Json }) }
function Ctx-Line($c) { "$($c.cause)/$($c.why)/$($c.src)/$($c.lang)/letters=$($c.letters)/nodes=$($c.nodes)/kind=$($c.kind)/trace=$($c.trace)/err=$($c.err)/ms=$($c.ms)/$($c.app)" }

# --- подготовка
Start-Helper
if ($CopyAgent) { Stop-LsAgent; Copy-Item -ToSession (Sess) -Path $CopyAgent -Destination 'C:\ls\ls-agent.exe' -Force }
$AgentSha = [string](G { (Get-FileHash C:\ls\ls-agent.exe).Hash })
G { New-Item -ItemType Directory -Force C:\ls\pages, C:\ls\f2 | Out-Null }
Copy-Item -ToSession (Sess) -Path (Join-Path $Repo 'spikes\pages\chat.html') -Destination 'C:\ls\pages\chat.html' -Force
Stop-LsAgent; Stop-Procs @('notepad', 'Code', 'KeePassXC')
if (-not (Ui @("activate $OutsideWin"))[0].ok) { & "$VmDir\guest-ui.ps1" -Exe explorer.exe -Arguments 'C:\ls\pages'; Start-Sleep 4; if (-not (Ui @("activate $OutsideWin"))[0].ok) { throw 'стенд: окно Проводника с папкой C:\ls\pages не найдено' } }
Start-Browser 'edge' @('--start-maximized', '--hide-crash-restore-bubble', 'file:///C:/ls/pages/chat.html?stand=ru')
if ((Ui @('activate "Restore pages"'))[0].ok) { Key-Esc; Start-Sleep -Milliseconds 800 }
# Порядок окон: Проводник, затем Edge, чтобы Alt+Tab переключал между ними
$null = Ui @("activate $OutsideWin", 'sleep 700', 'activate LS-Spike', 'sleep 900')
$f = (Ui @('fg'))[0]
if ($f.title -notlike '*LS-Spike Chat*') { throw "стенд: страница чата не на переднем плане ($($f.exe) [$($f.title)])" }
$edgeVer = [string](G { (Get-Item 'C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe').VersionInfo.ProductVersion })
"chat-starts: прогон $RunId, метка $Tag; агент: коммит $Commit, sha256 $AgentSha; Edge $edgeVer; впереди [$($f.title)] раскладка $($f.layout)"

$near = 0; $bad = 0
for ($n = 1; $n -le $Starts; $n++) {
  $chat = @('ru', 'en')[($n - 1) % 2]
  $f0 = Open-Chat $chat                               # агент остановлен; фокус в поле сообщения выбранного чата
  $script:Diag = "C:\ls\f2\diag-$Tag-$n.jsonl"; $script:DiagPos = [long]0
  G { param($p) Remove-Item $p -ErrorAction SilentlyContinue } @($script:Diag)
  & "$VmDir\guest-ui.ps1" -Exe C:\ls\ls-agent.exe -Arguments "--diag-log $($script:Diag) --chat"
  $lines = @(); $t0 = Get-Date
  while (-not (Ctx-Of $lines).Count -and ((Get-Date) - $t0).TotalSeconds -lt 12) { Start-Sleep -Milliseconds 400; $lines += @(Diag-New) }
  Start-Sleep -Milliseconds 900; $lines += @(Diag-New)   # повторные чтения первого входа, если были
  $ctx = @(Ctx-Of $lines); $first = if ($ctx.Count) { $ctx[0] } else { $null }
  $f1 = (Ui @('fg'))[0]
  $ok = [bool]($first -and $first.src -eq 'near')
  $extra = @(); $steps = @()
  if (-not $ok) {
    # неисправный экземпляр: ещё чтения в других местах, до остановки агента
    $other = @('uk', 'ru', 'en' | ? { $_ -ne $chat })[0]
    $g = Open-Chat $other; Start-Sleep -Milliseconds 700; $l = @(Diag-New); $steps += [ordered]@{ step = "щелчок по чату $other"; fg = "$($g.exe) $($g.layout)"; lines = $l }
    Key-AltTab; Start-Sleep -Milliseconds 1800; $g = (Ui @('fg'))[0]; $l = @(Diag-New); $steps += [ordered]@{ step = 'Alt+Tab из Edge'; fg = "$($g.exe) $($g.layout)"; lines = $l }
    Key-AltTab; Start-Sleep -Milliseconds 1800; $g = (Ui @('fg'))[0]; $l = @(Diag-New); $steps += [ordered]@{ step = 'Alt+Tab обратно'; fg = "$($g.exe) $($g.layout)"; lines = $l }
    $bad++
  } else { $near++ }
  $alive = [bool](G { [bool](Get-Process ls-agent -ErrorAction SilentlyContinue) })
  Stop-LsAgent
  $rec = [ordered]@{ part = 'starts'; n = $n; app = 'Microsoft Edge'; version = $edgeVer; field = 'textarea #inp (chat.html, режим стенда, окно развёрнуто)'; chat = $chat
    layout_before = $f0.layout; layout_after = $f1.layout; agent_alive = $alive; first_near = $ok
    first = $first; lines = @($lines); faulty_steps = @($steps)
    run = $RunId; commit = $Commit; agent_sha256 = $AgentSha; agent_args = '--chat'; input = 'Hyper-V Msvm_Keyboard.TypeScancodes / Msvm_SyntheticMouse'
    confirmed = 'автоматически, стендом (журнал диагностики агента и ls-spike fg)'; at = (Get-Date).ToString('s') }
  [IO.File]::AppendAllText($OutFile, (($rec | ConvertTo-Json -Compress -Depth 6) + "`n"), (New-Object Text.UTF8Encoding($false)))
  "запуск {0,2} чат {1} раскладка {2}->{3}: {4} | {5}" -f $n, $chat, $f0.layout, $f1.layout, $(if ($ok) { 'near' } elseif ($first) { 'НЕ near' } else { 'нет строки context' }), $(if ($first) { Ctx-Line $first } else { ($lines -join ' ') })
  foreach ($st in $steps) { "    $($st.step) [$($st.fg)]:"; foreach ($cx in (Ctx-Of $st.lines)) { "      " + (Ctx-Line $cx) } }
}
"итог: первое чтение src=near в $near из $Starts запусков; не near: $bad"
