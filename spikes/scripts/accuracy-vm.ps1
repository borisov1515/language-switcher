# Прогон точности «как в жизни» (уровень L2): сообщения из export_stream набираются клавиатурой Hyper-V
# в настоящих программах ВМ LS-Test при работающем ls-agent; поле читается независимо от агента и
# сравнивается с задуманным текстом (text) и с результатом симулятора (sim).
#
#   accuracy-vm.ps1 -Apps notepad,edge,chrome,vscode [-Sets ru,en,uk] [-Tag run1] [-Max 0] [-From 0]
#                   [-Suffix -after40] [-Repeat 20] [-AgentArgs '--after-switch 40'] [-NoShots]
# Файлы: <Tag>-<программа><Suffix>.jsonl и diag-<Tag>-<программа><Suffix>.jsonl. -Repeat N набирает каждое выбранное
# сообщение N раз с разным зерном пауз. В конце набора стенд ждёт очередную строку stats журнала (раз в 60 с):
# агент останавливается принудительно и строку stop не пишет, а в stats лежат счётчики (mod_settles и другие).
#
# Нажатия — только Msvm_Keyboard.TypeScancodes (для гостя это аппаратная клавиатура): клавиша — нажатие и
# отпускание одним вызовом, Shift — отдельные нажатие и отпускание вокруг клавиши, пауза между клавишами
# 40–80 мс (случайная, зерно в записи). Агент запускается без --accept-injected, с --diag-log.
# Начальная раскладка: ls-spike switch, затем фокус уходит в Проводник и возвращается (как Set-StartLayout
# в m3-vm.ps1): для агента это смена при смене фокуса, а не ручной выбор (ADR-009).
# Чтение: Блокнот и VS Code — файл после Ctrl+S; Edge и Chrome — заголовок окна страницы fields.html (a=…).
# Вызовы ls-spike идут через помощника в сессии пользователя ВМ (C:\ls\acc\acc-helper.ps1) и постоянное
# соединение PowerShell Direct: guest-ui.ps1 тратит 3–5 с на вызов, помощник — около 0,1 с.
param([string[]]$Apps = @('notepad'), [string[]]$Sets = @('ru','en','uk'), [string]$Tag = 'run1', [int]$Max = 0, [int]$From = 0, [string]$AgentArgs = '', [int]$SettleMs = 1000, [switch]$NoRun, [string]$Suffix = '', [int]$Repeat = 1, [int]$StatsWaitSec = 65, [switch]$NoShots, [string]$AgentCommit = '')
. "$PSScriptRoot\c-lib.ps1"
$ResAcc = Join-Path $ResDir 'accuracy-vm'
New-Item -ItemType Directory -Force $ResAcc | Out-Null
# Коммит исходников, из которых собран агент: после коммитов с данными HEAD уже другой, поэтому его можно задать явно (-AgentCommit; не $BuildCommit: это имя занято в c-lib.ps1 коммитом ls-spike).
$Commit = if ($AgentCommit) { $AgentCommit } else { (& git -C $Repo rev-parse HEAD).Trim() }
$Utf8 = New-Object Text.UTF8Encoding($false)
$SetDef = @{
  ru = @{ file='messages-ru-start-en.jsonl'; lang='ru'; start='en' }
  en = @{ file='messages-en-start-ru.jsonl'; lang='en'; start='ru' }
  uk = @{ file='messages-uk-start-en.jsonl'; lang='uk'; start='en' }
  # «чередование»: русские и английские слова через одно, каждое слово исправляется со сменой раскладки
  stress = @{ file='messages-stress-ru-start-en.jsonl'; lang='ru'; start='en' }
}
$Klid = @{ en=$EN; ru=$RU; uk=$UK }

# --- постоянное соединение с ВМ
$script:S = $null
function Sess { if (-not $script:S -or $script:S.State -ne 'Opened') { if ($script:S) { Remove-PSSession $script:S -EA SilentlyContinue }; $script:S = New-PSSession -VMName $VmName -Credential (Get-GuestCredential) }; $script:S }
function G([scriptblock]$sb, [object[]]$a = @()) {
  try { Invoke-Command -Session (Sess) -ScriptBlock $sb -ArgumentList $a }
  catch { Start-Sleep 1; $script:S = $null; Invoke-Command -Session (Sess) -ScriptBlock $sb -ArgumentList $a }
}

# --- помощник в сессии пользователя: выполняет подряд команды ls-spike и паузы, отвечает строками JSON
$HelperSrc = @'
$Dir = 'C:\ls\acc'
$enc = New-Object Text.UTF8Encoding($false)
function RunSpike($a) {
  $psi = New-Object Diagnostics.ProcessStartInfo 'C:\ls\ls-spike.exe', $a
  $psi.UseShellExecute = $false; $psi.RedirectStandardOutput = $true; $psi.CreateNoWindow = $true
  $psi.StandardOutputEncoding = [Text.Encoding]::UTF8
  $p = [Diagnostics.Process]::Start($psi); $o = $p.StandardOutput.ReadToEnd(); $p.WaitForExit(); $o.Trim()
}
while ($true) {
  $req = Join-Path $Dir 'req.txt'
  if (Test-Path $req) {
    try { $lines = [IO.File]::ReadAllLines($req, $enc); Remove-Item $req -Force } catch { Start-Sleep -Milliseconds 10; continue }
    $id = $lines[0]; $out = New-Object Collections.Generic.List[string]
    foreach ($l in ($lines | Select-Object -Skip 1)) {
      if ($l -match '^sleep (\d+)$') { Start-Sleep -Milliseconds ([int]$Matches[1]); $out.Add('{}') }
      elseif ($l -eq 'quit') { exit }
      else { try { $out.Add((RunSpike $l)) } catch { $out.Add('{"error":"spike failed"}') } }
    }
    [IO.File]::WriteAllLines((Join-Path $Dir "resp-$id.tmp"), $out, $enc)
    Rename-Item (Join-Path $Dir "resp-$id.tmp") "resp-$id.txt"
  } else { Start-Sleep -Milliseconds 15 }
}
'@
function Start-Helper {
  G { param($src) New-Item -ItemType Directory -Force C:\ls\acc | Out-Null; Remove-Item C:\ls\acc\*.txt, C:\ls\acc\*.tmp -EA SilentlyContinue
      Get-CimInstance Win32_Process -Filter "Name='powershell.exe'" | ? { $_.CommandLine -like '*acc-helper.ps1*' } | % { Stop-Process -Id $_.ProcessId -Force }
      [IO.File]::WriteAllText('C:\ls\acc\acc-helper.ps1', $src, (New-Object Text.UTF8Encoding($true))) } @($HelperSrc)
  & "$VmDir\guest-ui.ps1" -Exe powershell.exe -Arguments '-NoProfile -ExecutionPolicy Bypass -File C:\ls\acc\acc-helper.ps1'
  Start-Sleep 3
  $r = Ui @('fg'); if (-not $r[0].exe) { throw 'помощник в ВМ не отвечает' }
}
# Ui @('switch postfocus 04090409','sleep 200','fg') -> массив объектов (по одному на команду)
function Ui([string[]]$cmds, [int]$timeoutSec = 30) {
  $raw = @(G { param($cmds, $timeoutSec)
    $id = [guid]::NewGuid().ToString('N').Substring(0, 10); $enc = New-Object Text.UTF8Encoding($false)
    [IO.File]::WriteAllLines('C:\ls\acc\req.tmp', [string[]](@($id) + $cmds), $enc); Rename-Item C:\ls\acc\req.tmp req.txt
    $resp = "C:\ls\acc\resp-$id.txt"; $t0 = Get-Date
    while (-not (Test-Path $resp)) { if (((Get-Date) - $t0).TotalSeconds -gt $timeoutSec) { return 'TIMEOUT' }; Start-Sleep -Milliseconds 15 }
    $l = [IO.File]::ReadAllLines($resp, $enc); Remove-Item $resp -Force; $l
  } @($cmds, $timeoutSec))
  if ($raw.Count -eq 1 -and $raw[0] -eq 'TIMEOUT') { throw "помощник в ВМ не ответил на: $($cmds -join '; ')" }
  @($raw | % { try { $_ | ConvertFrom-Json } catch { [pscustomobject]@{ raw = $_ } } })
}
function FileText([string]$path) { [string](G { param($p) if (Test-Path $p) { [IO.File]::ReadAllText($p, [Text.Encoding]::UTF8) } else { '' } } @($path)) -replace "[\r\n]+$", '' }

# --- журнал диагностики агента (в нём только коды, длины и время): читается приращениями
$script:Diag = 'C:\ls\diag-acc.jsonl'; $script:DiagPos = [long]0
function Diag-New {
  $r = G { param($p, $pos) if (-not (Test-Path $p)) { return [pscustomobject]@{ pos = [long]0; text = '' } }
    $fs = [IO.File]::Open($p, 'Open', 'Read', 'ReadWrite'); try { if ($pos -gt $fs.Length) { $pos = 0 }; $null = $fs.Seek($pos, 'Begin'); $b = New-Object byte[] ($fs.Length - $pos); $n = $fs.Read($b, 0, $b.Length); [pscustomobject]@{ pos = [long]($pos + $n); text = [Text.Encoding]::UTF8.GetString($b, 0, $n) } } finally { $fs.Close() } } @($script:Diag, $script:DiagPos)
  $script:DiagPos = [long]$r.pos
  @(([string]$r.text) -split "`n" | % { $_.Trim() } | ? { $_ })
}
# Короткая запись строки журнала: ev:reason|note/kN/Nms
function Diag-Code([string]$line) {
  try { $x = $line | ConvertFrom-Json } catch { return 'bad_line' }
  if ($x.PSObject.Properties['t']) { $c = "$($x.ev):$(if ($x.note) { $x.note } else { $x.reason })"; if ($x.ev -in 'decision','fix','undo','skip') { $c += "/k$($x.keys)" }; if ($x.ev -in 'fix','undo','probe','focus') { $c += "/$($x.ms)ms" }; if ($x.ev -eq 'focus') { $c += "/el$($x.keys)" }; if ($x.ev -in 'fix','undo' -and -not $x.ok) { $c += '/not_ok' }; $c } else { "$($x.ev)" }
}
function Stop-LsAgent { G { Get-Process ls-agent, typoglot -EA SilentlyContinue | Stop-Process -Force }; Start-Sleep -Milliseconds 500 }
function Start-LsAgent {
  Stop-LsAgent; $null = Diag-New
  & "$VmDir\guest-ui.ps1" -Exe C:\ls\ls-agent.exe -Arguments "--diag-log $($script:Diag) $AgentArgs"
  Start-Sleep 4
  $alive = [bool](G { [bool](Get-Process ls-agent -EA SilentlyContinue) })
  if (-not $alive) { throw 'ls-agent не запустился' }
  $st = Diag-New
  "агент запущен; журнал: " + (($st | % { Diag-Code $_ }) -join ' ')
}

# --- ввод
function Key-AltF4 { Send-Scan ([byte[]](0x38,0x3E,0xBE,0xB8)) }
# Клавиши сообщения: пары [скан-код набора 1, shift]. Возвращает среднюю паузу между клавишами, мс.
function Type-Stream($keys, [Random]$rnd) {
  $sw = [Diagnostics.Stopwatch]::StartNew(); $n = 0
  foreach ($k in $keys) {
    $t0 = $sw.Elapsed.TotalMilliseconds; $gap = $rnd.Next(40, 81); $c = [byte]$k[0]
    if ([int]$k[1] -eq 1) {
      Send-Scan ([byte[]](0x2A)); Start-Sleep -Milliseconds $rnd.Next(15, 31)
      Send-Scan ([byte[]]($c, ($c -bor 0x80))); Start-Sleep -Milliseconds $rnd.Next(15, 31)
      Send-Scan ([byte[]](0xAA))
    } else { Send-Scan ([byte[]]($c, ($c -bor 0x80))) }
    $n++
    # Start-Sleep в Windows округляет до ~15 мс: грубая пауза и точное ожидание до нужного момента
    $rest = $gap - ($sw.Elapsed.TotalMilliseconds - $t0); if ($rest -gt 20) { Start-Sleep -Milliseconds ([int]($rest - 18)) }
    while ($sw.Elapsed.TotalMilliseconds - $t0 -lt $gap) { [Threading.Thread]::SpinWait(100) }
  }
  if ($n) { [math]::Round($sw.Elapsed.TotalMilliseconds / $n, 1) } else { 0 }
}
function Sel-All-Del { Key-Ctrl 'a'; Start-Sleep -Milliseconds 150; Key-Backspace; Start-Sleep -Milliseconds 350 }
# Начальная раскладка без «ручного выбора»: смена, фокус в Проводник, фокус назад. Возвращает fg.
function Set-StartLayout([string]$klid, [string]$win) {
  $r = Ui @("switch postfocus $klid", 'sleep 200', 'activate pages', 'sleep 300', "activate $win", 'sleep 350', 'fg')
  $r[-1]
}
function Ensure-Other { $t = (Ui @('activate pages'))[0]; if (-not $t.ok) { & "$VmDir\guest-ui.ps1" -Exe explorer.exe -Arguments 'C:\ls\pages'; Start-Sleep 4 } }
function AccShot([string]$name) { & "$VmDir\screenshot.ps1" -Out (Join-Path $ResAcc "$name.png") | Out-Null; "$name.png" }

# --- программы
function Read-Title { Parse-Title ((Ui @('fg'))[0].title) 'a' }
function Read-Stable([scriptblock]$read) { $a = & $read; foreach ($i in 1..8) { Start-Sleep -Milliseconds 300; $b = & $read; if ($b -ceq $a) { return $b }; $a = $b }; $a }
$AppDef = @{
 notepad = @{ app='Блокнот (Notepad, RichEditD2DPT)'; field='документ n1.txt'; proc=@('notepad'); win='n1.txt'; file='C:\ls\n1.txt'
   launch={ & "$VmDir\guest-ui.ps1" -Exe notepad.exe -Arguments 'C:\ls\n1.txt'; Start-Sleep 5 }
   read={ Key-Ctrl 's'; Start-Sleep -Milliseconds 700; Read-Stable { FileText 'C:\ls\n1.txt' } }; how='файл n1.txt после Ctrl+S' }
 edge = @{ app='Microsoft Edge'; field='textarea #a (fields.html)'; proc=@('msedge'); win='LS-Spike Fields'
   launch={ Start-Browser 'edge' @($FieldsUrl); $null = Ui @('activate LS-Spike Fields', 'sleep 500', 'sel', 'sel') }
   read={ Read-Stable { Read-Title } }; how='заголовок окна страницы (a=…), читается ls-spike fg без ввода' }
 chrome = @{ app='Google Chrome'; field='textarea #a (fields.html)'; proc=@('chrome'); win='LS-Spike Fields'
   launch={ Start-Browser 'chrome' @($FieldsUrl); $null = Ui @('activate LS-Spike Fields', 'sleep 500', 'sel', 'sel') }
   read={ Read-Stable { Read-Title } }; how='заголовок окна страницы (a=…), читается ls-spike fg без ввода' }
 vscode = @{ app='VS Code'; field='редактор файла vs-m3.txt (Plain Text)'; proc=@('Code'); win='vs-m3.txt'; file='C:\ls\vs-m3.txt'
   launch={ & "$VmDir\guest-ui.ps1" -Exe 'C:\ls\apps\vscode\Code.exe' -Arguments '--user-data-dir=C:\ls\vsc-ud --extensions-dir=C:\ls\vsc-ext --disable-extensions --skip-welcome C:\ls\vs-m3.txt'; Start-Sleep 14 }
   read={ Key-Ctrl 's'; Start-Sleep -Milliseconds 800; Read-Stable { FileText 'C:\ls\vs-m3.txt' } }; how='файл vs-m3.txt после Ctrl+S' }
}

function Run-App([string]$an) {
  $d = $AppDef[$an]; $out = Join-Path $ResAcc "$Tag-$an$Suffix.jsonl"
  $t0 = Get-Date
  Stop-LsAgent; Stop-Procs ($d.proc + @('KeePassXC')); Start-Sleep 2
  if ($d.file) { G { param($f) [IO.File]::WriteAllText($f, '', (New-Object Text.UTF8Encoding($false))) } @($d.file) }
  Ensure-Other
  & $d.launch
  $fg0 = (Ui @("activate $($d.win)", 'sleep 800', 'fg'))[-1]
  "{0}: окно {1} [{2}] фокус {3}" -f $an, $fg0.exe, $fg0.title, $fg0.focus_class
  if ($fg0.title -notlike "*$($d.win)*") { throw "$an`: окно программы не на переднем плане" }
  $script:Diag = "C:\ls\diag-acc-$Tag-$an$Suffix.jsonl"; $script:DiagPos = [long]0
  G { param($p) Remove-Item $p -EA SilentlyContinue } @($script:Diag)
  $agentSha = [string](G { (Get-FileHash C:\ls\ls-agent.exe).Hash })
  if (-not $NoShots) { $null = AccShot "$Tag-$an$Suffix-start" }
  foreach ($sn in $Sets) {
    $sd = $SetDef[$sn]
    $msgs = @(Get-Content (Join-Path $ResAcc $sd.file) -Encoding UTF8 | % { $_ | ConvertFrom-Json })
    # Новый набор — новый агент: в симуляторе каждый набор начинается с чистого состояния.
    "  набор $sn ($($msgs.Count) сообщений): " + (Start-LsAgent)
    $startKlid = $Klid[$sd.start]; $bad = 0   # не $klid: имена переменных PowerShell не различают регистр
    if ($startKlid -notmatch '^[0-9A-Fa-f]{8}$') { throw "нет раскладки для начала набора $sn" }
    foreach ($m in $msgs) {
      if ($m.n -lt $From) { continue }
      if ($Max -gt 0 -and $m.n -ge $From + $Max) { break }
     foreach ($rp in 0..($Repeat - 1)) {
      $tries = 0
      do { $tries++; $f0 = Set-StartLayout $startKlid $d.win } while (($f0.layout -ne $startKlid -or $f0.title -notlike "*$($d.win)*") -and $tries -lt 3)
      if ($f0.layout -ne $startKlid -or $f0.title -notlike "*$($d.win)*") { throw "стенд: начальная раскладка $startKlid не установлена за 3 попытки ($an $sn#$($m.n): раскладка $($f0.layout), окно [$($f0.title)])" }
      Sel-All-Del
      $pre = Diag-New   # всё, что было до сообщения (смена фокуса, очистка), к сообщению не относится
      $seed = 100000 * ([array]::IndexOf(@('notepad','edge','chrome','vscode'), $an) + 1) + 1000 * ([array]::IndexOf(@('ru','en','uk','stress'), $sn)) + $m.n + 1000000 * $rp
      $gapMs = Type-Stream $m.keys (New-Object Random $seed)
      Start-Sleep -Milliseconds $SettleMs
      $got = [string](& $d.read)
      $f1 = (Ui @('fg'))[0]
      $dg = @(Diag-New)
      $okText = ($got -ceq $m.text); $okSim = ($got -ceq $m.sim)
      $rec = [ordered]@{ app=$an; set=$(if ($sn -in 'ru','en','uk') { "$($sd.lang)-start-$($sd.start)" } else { "$sn-$($sd.lang)-start-$($sd.start)" }); n=$m.n; lang=$sd.lang; start=$sd.start
        start_layout=$f0.layout; start_tries=$tries; ok_text=$okText; ok_sim=$okSim; sim_ok=($m.sim -ceq $m.text) }
      if (-not ($okText -and $okSim)) { $rec['got'] = $got; $rec['text'] = $m.text; $rec['sim'] = $m.sim }
      $rec['layout_end'] = $f1.layout; $rec['fg_exe'] = $f1.exe; $rec['keys'] = $m.keys.Count; $rec['gap_ms'] = $gapMs; $rec['seed'] = $seed; if ($Repeat -gt 1) { $rec['rep'] = $rp }; if ($AgentArgs) { $rec['agent_args'] = $AgentArgs }
      $rec['diag'] = @($dg | % { Diag-Code $_ }); $rec['diag_before'] = @($pre | % { Diag-Code $_ } | ? { $_ -ne 'stats' })
      $rec['app_name'] = $d.app; $rec['field'] = $d.field; $rec['commit'] = $Commit; $rec['agent_sha256'] = $agentSha
      $rec['input'] = 'Hyper-V Msvm_Keyboard.TypeScancodes'; $rec['verified_by'] = $d.how; $rec['confirmed'] = 'автоматически'
      [IO.File]::AppendAllText($out, (($rec | ConvertTo-Json -Compress -Depth 6) + "`n"), $Utf8)
      if (-not $okText) { $bad++; if ($bad -le 3 -and -not $NoShots) { $null = AccShot "$Tag-$an$Suffix-$sn-$($m.n)-mismatch" } }
      "{0} {1}#{2}{7}: text={3} sim={4}{5} | {6}" -f $an, $sn, $m.n, $okText, $okSim, $(if (-not ($okText -and $okSim)) { " exp=[$($m.text)] sim=[$($m.sim)] got=[$got]" } else { '' }), (($rec['diag'] | ? { $_ -ne 'stats' }) -join ' '), $(if ($Repeat -gt 1) { "/r$rp" } else { '' })
     }
    }
    # Счётчики набора: ждём очередную строку stats
    $tw = Get-Date; $stLine = ''
    while (-not $stLine -and ((Get-Date) - $tw).TotalSeconds -lt $StatsWaitSec) { Start-Sleep 2; $stLine = @(Diag-New | ? { $_ -like '*"ev":"stats"*' }) | Select-Object -Last 1 }
    "  набор $sn, счётчики: $stLine"
  }
  Stop-LsAgent
  # Журнал агента целиком (без текста) — в данные прогона
  $all = [string](G { param($p) if (Test-Path $p) { [IO.File]::ReadAllText($p, [Text.Encoding]::UTF8) } else { '' } } @($script:Diag))
  [IO.File]::WriteAllText((Join-Path $ResAcc "diag-$Tag-$an$Suffix.jsonl"), ($all -replace "`r", ''), $Utf8)
  Stop-Procs $d.proc
  "{0}: готово за {1:n1} мин" -f $an, ((Get-Date) - $t0).TotalMinutes
}

if ($NoRun) { return }
Start-Helper
foreach ($a in $Apps) { Run-App $a }
