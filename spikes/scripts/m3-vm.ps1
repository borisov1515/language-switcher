# M3: проверка исправления набора (ls-agent и typoglot.exe из ветки M3) в ВМ LS-Test на настоящих программах.
# Нажатия — только клавиатура Hyper-V (Msvm_Keyboard), щелчки — мышь Hyper-V (Msvm_SyntheticMouse): для гостя это аппаратный ввод.
# Агент запускается без --accept-injected. Текст подтверждается независимо от агента: файл после Ctrl+S, заголовок окна страницы
# (a=/b=/pw=), ls-spike read (UIA); раскладка — ls-spike fg (окно с фокусом).
# Использование: m3-vm.ps1 -Parts notepad,edge,chrome,vscode,pw,watchdog,app [-Out m3-vm.jsonl]
param([string[]]$Parts = @('notepad'), [string]$Out = 'm3-vm.jsonl', [int]$Reps = 3, [string[]]$Only = @(), [string]$AgentArgs = '', [string]$Tag = 'm3', [string]$Browser = 'edge', [string[]]$Checks = @('first','tab','click'),
  # Часть app: какая программа (путь в ВМ) и какие сценарии. demo-vm.ps1 передаёт установленную установщиком копию.
  [string]$AppExe = 'C:\ls\typoglot.exe', [string[]]$AppScen = @('a','b'), [switch]$NoShots)
. "$PSScriptRoot\c-lib.ps1"
$ResM3 = Join-Path $ResDir 'm3-vm'
New-Item -ItemType Directory -Force $ResM3 | Out-Null
$Commit = (& git -C $Repo rev-parse --short HEAD).Trim()
$AgentSha = ((Guest { if (Test-Path C:\ls\ls-agent.exe) { (Get-FileHash C:\ls\ls-agent.exe).Hash } else { '' } }) | Select-Object -First 1)
$AppSha = ((Guest { if (Test-Path C:\ls\typoglot.exe) { (Get-FileHash C:\ls\typoglot.exe).Hash } else { '' } }) | Select-Object -First 1)
function Rec($o) {
  $o['commit'] = $Commit; $o['input'] = 'Hyper-V Msvm_Keyboard / Msvm_SyntheticMouse'
  ($o | ConvertTo-Json -Compress -Depth 8) | Add-Content (Join-Path $ResM3 $Out) -Encoding UTF8
}
function M3Shot([string]$name) { if ($NoShots) { return $null } & "$VmDir\screenshot.ps1" -Out (Join-Path $ResM3 "$name.png") | Out-Null; "$name.png" }

# --- мышь Hyper-V (координаты — пиксели экрана гостя 1024x768)
$script:Mouse = Get-CimAssociatedInstance -InputObject (Get-VmCim) -ResultClassName Msvm_SyntheticMouse
function Mouse-Click([int]$x, [int]$y) {
  Invoke-CimMethod -InputObject $script:Mouse -MethodName SetAbsolutePosition -Arguments @{ horizontalPosition = $x; verticalPosition = $y } | Out-Null
  Start-Sleep -Milliseconds 150
  Invoke-CimMethod -InputObject $script:Mouse -MethodName ClickButton -Arguments @{ buttonIndex = [uint32]1 } | Out-Null
}

# --- агент: ls-agent или typoglot, журнал диагностики в ВМ
$script:Diag = 'C:\ls\diag.jsonl'; $script:DiagPos = 0; $script:AgentProc = 'ls-agent'
function Diag-All { $dp = $script:Diag; @(Guest { if (Test-Path $using:dp) { Get-Content $using:dp -Encoding UTF8 } }) }
function Diag-New { $all = Diag-All; $new = @($all | Select-Object -Skip $script:DiagPos); $script:DiagPos = $all.Count; @($new | % { try { $_ | ConvertFrom-Json } catch { $_ } }) }
function Diag-Sum($lines) {
  (@($lines) | ? { $null -ne $_ } | % { $x = $_; if ($x -is [string]) { $x } elseif ($x.PSObject.Properties['t']) { "$($x.ev):$(if ($x.note) { $x.note } else { $x.reason })/k$($x.keys)/$($x.ms)ms/$($x.ok)" } else { "$($x.ev)" } }) -join ' '
}
function Stop-LsAgent { Guest { Get-Process ls-agent, typoglot -EA SilentlyContinue | Stop-Process -Force } ; Start-Sleep -Milliseconds 500 }
function Start-LsAgent([string]$extra = '', [string]$diag = 'C:\ls\diag.jsonl', [string]$exe = 'C:\ls\ls-agent.exe') {
  Stop-LsAgent
  $script:Diag = $diag; $script:AgentProc = [IO.Path]::GetFileNameWithoutExtension($exe)
  $null = Diag-New   # всё прежнее в журнале пропускаем
  & "$VmDir\guest-ui.ps1" -Exe $exe -Arguments "--diag-log $diag $extra"
  Start-Sleep 4
  $ap = $script:AgentProc; $alive = Guest { [bool](Get-Process $using:ap -EA SilentlyContinue) }
  $st = Diag-New
  "агент $exe $extra : процесс=$alive; журнал: $(Diag-Sum $st)"
}

# --- общие клавиши
# Начальная раскладка: ls-spike switch, затем смена окна (Проводник и назад). Смена раскладки в поле для агента —
# ручной выбор человека (ADR-009, причина ManualLayout), он снимается только сменой фокуса; без этого сценарии a–f
# проверяли бы блокировку, а не исправление (так прошёл недействительный первый прогон Блокнота, см. отчёт).
function Set-StartLayout([string]$klid, [string]$win) {
  $null = SpikeJ "switch postfocus $klid"; Start-Sleep -Milliseconds 300
  $null = SpikeJ 'activate pages'; Start-Sleep -Milliseconds 500
  $null = SpikeJ "activate $win"; Start-Sleep -Milliseconds 500
  (SpikeJ 'fg').layout
}
function Key-AltTab { Send-Scan ([byte[]](0x38,0x0F,0x8F,0xB8)) }
function Sel-All-Del { Key-Ctrl 'a'; Start-Sleep -Milliseconds 150; Key-Backspace; Start-Sleep -Milliseconds 400 }
function File-Text([string]$path) { ((Guest { Get-Content $using:path -Raw -Encoding UTF8 -EA SilentlyContinue }) -join '').TrimEnd("`r","`n") }
function Clean-Files { $null = Guest { foreach ($f in 'n1.txt','vs-m3.txt') { [IO.File]::WriteAllText("C:\ls\$f", '', (New-Object Text.UTF8Encoding($false))) } } }
# Окно для смены фокуса в сценарии f: окно Проводника с папкой C:\ls\pages
function Ensure-Other { $t = (SpikeJ 'activate pages'); if (-not $t -or "$t" -match 'not found|нет|false') { & "$VmDir\guest-ui.ps1" -Exe explorer.exe -Arguments 'C:\ls\pages'; Start-Sleep 3 } }

# --- программы
$Apps = @{
 notepad = @{ app='Блокнот (Notepad, RichEditD2DPT)'; field='документ n1.txt'; proc=@('notepad'); win='n1.txt'
   launch={ & "$VmDir\guest-ui.ps1" -Exe notepad.exe -Arguments 'C:\ls\n1.txt'; Start-Sleep 5 }
   reset={ Sel-All-Del }; read={ Key-Ctrl 's'; Start-Sleep -Milliseconds 900; File-Text 'C:\ls\n1.txt' }
   peek={ [string](SpikeJ 'read').text }; how='файл n1.txt после Ctrl+S; промежуточный текст в b — ls-spike read (UIA); раскладка — ls-spike fg' }
 edge = @{ app='Microsoft Edge'; field='textarea #a (fields.html)'; proc=@('msedge'); win='LS-Spike Fields'; web=$true
   launch={ Start-Browser 'edge' @($FieldsUrl); $null = SpikeJ 'activate LS-Spike Fields'; foreach ($i in 1..2) { $null = SpikeJ 'sel' } }
   reset={ Sel-All-Del }; read={ Parse-Title (SpikeJ 'fg').title 'a' }; peek={ Parse-Title (SpikeJ 'fg').title 'a' }
   how='заголовок окна страницы (a=…, b=…), читается ls-spike fg без ввода; раскладка — ls-spike fg' }
 chrome = @{ app='Google Chrome'; field='textarea #a (fields.html)'; proc=@('chrome'); win='LS-Spike Fields'; web=$true
   launch={ Start-Browser 'chrome' @($FieldsUrl); $null = SpikeJ 'activate LS-Spike Fields'; foreach ($i in 1..2) { $null = SpikeJ 'sel' } }
   reset={ Sel-All-Del }; read={ Parse-Title (SpikeJ 'fg').title 'a' }; peek={ Parse-Title (SpikeJ 'fg').title 'a' }
   how='заголовок окна страницы (a=…, b=…), читается ls-spike fg без ввода; раскладка — ls-spike fg' }
 vscode = @{ app='VS Code'; field='редактор файла vs-m3.txt (Plain Text)'; proc=@('Code'); win='vs-m3.txt'
   launch={ & "$VmDir\guest-ui.ps1" -Exe 'C:\ls\apps\vscode\Code.exe' -Arguments '--user-data-dir=C:\ls\vsc-ud --extensions-dir=C:\ls\vsc-ext --disable-extensions --skip-welcome C:\ls\vs-m3.txt'; Start-Sleep 14 }
   reset={ Sel-All-Del }; read={ Key-Ctrl 's'; Start-Sleep -Milliseconds 1000; File-Text 'C:\ls\vs-m3.txt' }; peek=$null
   how='файл vs-m3.txt после Ctrl+S; раскладка — ls-spike fg' }
}

$Scen = @(
 @{ id='a'; desc='EN: ghbdtn␣ → привет␣, RU'; start=$EN; keys='ghbdtn '; exp='привет '; lay=$RU }
 @{ id='b'; desc='EN: ghbdtn␣ (→ привет␣), через 1,5 с Backspace → ghbdtn␣, EN'; start=$EN; keys='ghbdtn '; after='bs'; exp='ghbdtn '; lay=$EN }
 # u — как b, но отмена горячей клавишей Pause (по умолчанию в программе; Backspace отменяет, только если это включено в настройках, ADR-010)
 @{ id='u'; desc='EN: ghbdtn␣ (→ привет␣), через 1,5 с клавиша отмены Pause → ghbdtn␣, EN'; start=$EN; keys='ghbdtn '; after='pause'; exp='ghbdtn '; lay=$EN }
 @{ id='c'; desc='RU: клавиши hello␣ (руддщ␣) → hello␣, EN'; start=$RU; keys='hello '; exp='hello '; lay=$EN }
 @{ id='d'; desc='EN: cgfcb,j␣ → спасибо␣, RU'; start=$EN; keys='cgfcb,j '; exp='спасибо '; lay=$RU }
 @{ id='e'; desc='EN: быстро ghbdtn vbh␣ (пауза 20 мс) → привет мир␣, RU'; start=$EN; keys='ghbdtn vbh '; delay=20; exp='привет мир '; lay=$RU }
 @{ id='f'; desc='EN: ghbdtn␣ (→ привет␣), смена окна (Alt+Tab и снова Alt+Tab), Backspace → привет (стёрт один знак)'; start=$EN; keys='ghbdtn '; after='switch'; mid='привет '; midlay=$RU; exp='привет'; lay=$RU }
 @{ id='n'; desc='Enter и сразу ghbdtn␣ → последняя строка привет␣, RU'; start=$EN; keys='ghbdtn '; pre='enter'; exp='привет '; lay=$RU; lastline=$true }
 @{ id='f2'; desc='EN: ghbdtn␣ в #a (→ привет␣), щелчок мышью в #b (там xy), Backspace → #b=x, #a=привет␣'; start=$EN; keys='ghbdtn '; after='click'; web=$true; mid='привет '; midlay=$RU; exp='привет '; expb='x'; lay=$RU }
)

function Run-App([string]$an, [string]$tag) {
  $d = $Apps[$an]
  Stop-Procs $d.proc; Start-Sleep 2; Clean-Files
  Ensure-Other
  & $d.launch
  $null = SpikeJ "activate $($d.win)"; Start-Sleep 1
  $fg0 = SpikeJ 'fg'
  "{0}: окно {1} {2} фокус {3}" -f $an, $fg0.exe, $fg0.title, $fg0.focus_class
  Start-LsAgent $AgentArgs
  $null = M3Shot "$tag-$an-start"
  foreach ($sc in $Scen) {
    if ($sc.web -and -not $d.web) { continue }
    if ($Only.Count -and $sc.id -notin $Only) { continue }
    foreach ($i in 1..$Reps) {
      $null = SpikeJ "activate $($d.win)"; Start-Sleep -Milliseconds 300
      if ($sc.after -eq 'click') {
        # подготовка #b: щелчок, очистка, «xy»; затем щелчок в #a и очистка
        Mouse-Click 300 $script:BY; Start-Sleep -Milliseconds 300; Sel-All-Del; Type-Keys 'xy' 60; Start-Sleep -Milliseconds 300
        Mouse-Click 300 $script:AY; Start-Sleep -Milliseconds 300
      }
      $lay0 = Set-StartLayout $sc.start $d.win
      & $d.reset; $null = Diag-New
      $delay = if ($sc.delay) { $sc.delay } else { 60 }
      if ($sc.pre -eq 'enter') { Key-Enter }
      Type-Keys $sc.keys $delay; Start-Sleep -Milliseconds 1500
      $mid = $null; $midlay = $null; $away = $null; $back = $null
      if ($sc.after) {
        if ($sc.mid) { $midlay = (SpikeJ 'fg').layout; if ($d.peek) { $mid = & $d.peek } }
        switch ($sc.after) {
          'bs'     { Key-Backspace }
          'switch' { Key-AltTab; Start-Sleep -Milliseconds 900; $away = (SpikeJ 'fg').exe; Key-AltTab; Start-Sleep -Milliseconds 900; $back = (SpikeJ 'fg').exe; Key-Backspace }
          'click'  { Mouse-Click 300 $script:BY; Start-Sleep -Milliseconds 500; Key-Backspace }
        }
        Start-Sleep -Milliseconds 1300
      }
      $f = SpikeJ 'fg'
      if ($sc.after -eq 'click') { $got = Parse-Title $f.title 'a'; $gotb = Parse-Title $f.title 'b' } else { $got = & $d.read; $gotb = $null }
      if ($sc.lastline) { $got = ([string]$got -split "
?
")[-1] }
      $dg = Diag-New
      $shot = $null; if ($i -eq 1) { $shot = M3Shot "$tag-$an-$($sc.id)" }
      $tok = ($got -ceq $sc.exp) -and (-not $sc.expb -or $gotb -ceq $sc.expb)
      $mok = (-not $sc.mid) -or (($null -eq $mid -or $mid -ceq $sc.mid) -and $midlay -eq $sc.midlay)
      $lok = ($f.layout -eq $sc.lay)
      if (-not ($tok -and $lok) -and $i -ne 1) { $shot = M3Shot "$tag-$an-$($sc.id)-fail$i" }
      Rec ([ordered]@{ step='M3'; agent_args=$AgentArgs; start_layout=$lay0; app=$d.app; exe=$f.exe; field=$d.field; scenario=$sc.id; desc=$sc.desc; rep=$i; keys=$sc.keys; expected=$sc.exp; observed=$got; expected_b=$sc.expb; observed_b=$gotb
        mid_expected=$sc.mid; mid_observed=$mid; mid_layout_expected=$sc.midlay; mid_layout_observed=$midlay
        switch_away=$away; switch_back=$back; text_ok=$tok; mid_ok=$mok; layout_expected=$sc.lay; layout_observed=$f.layout; layout_ok=$lok; focus_class=$f.focus_class
        diag=(Diag-Sum $dg); diag_lines=@($dg); shot=$shot; verified_by=$d.how; confirmed='автоматически' })
      "{0} {1}#{2}: text={3} mid={4} lay={5} exp=[{6}] got=[{7}]{8} | {9}" -f $an,$sc.id,$i,$tok,$mok,$lok,$sc.exp,$got,$(if ($sc.expb) { " b=[$gotb]" } else { '' }),(Diag-Sum $dg)
      # Отмена запоминает слово для программы до перезапуска (FR-12, причина RememberedByUser): после каждого
      # повтора b агент перезапускается, иначе следующие повторы с ghbdtn проверяли бы память, а не исправление.
      if ($sc.after -eq 'bs') { "  перезапуск агента после отмены (FR-12): " + (Start-LsAgent $AgentArgs) }
    }
  }
  Stop-LsAgent; Stop-Procs $d.proc
}

# Координаты полей страницы fields.html (экран 1024x768): задаются после снимка, см. отчёт
$script:AY = 0; $script:BY = 0
if ($env:M3_AY) { $script:AY = [int]$env:M3_AY; $script:BY = [int]$env:M3_BY }

Stop-Procs @('KeePassXC')
foreach ($p in $Parts) {
  switch ($p) {
    { $_ -in 'notepad','edge','chrome','vscode' } { Run-App $p $Tag }
    'pw' {
      Stop-Procs @('msedge'); Start-Sleep 1
      Start-Browser 'edge' @($FieldsPwUrl); $null = SpikeJ 'activate LS-Spike Fields'; foreach ($i in 1..2) { $null = SpikeJ 'sel' }
      Start-LsAgent
      foreach ($i in 1..$Reps) {
        $null = SpikeJ 'activate LS-Spike Fields'; $lay0 = Set-StartLayout $EN 'LS-Spike Fields'
        Key-F5; Start-Sleep -Milliseconds 2500; Key-Tab; Start-Sleep -Milliseconds 200; Key-Tab; Start-Sleep -Milliseconds 300; Sel-All-Del
        $s = SpikeJ 'sel'; $null = Diag-New
        Type-Keys 'ghbdtn ' 60; Start-Sleep -Milliseconds 1500
        $f = SpikeJ 'fg'; $dg = Diag-New; $pw = Parse-Title $f.title 'pw'
        $shot = $null; if ($i -eq 1) { $shot = M3Shot "$Tag-edge-g-pw" }
        $tok = ($pw -ceq 'ghbdtn '); $lok = ($f.layout -eq $EN)
        Rec ([ordered]@{ step='M3'; start_layout=$lay0; app='Microsoft Edge'; exe=$f.exe; field='input type=password #pw (fields-pw.html, тестовое значение)'; scenario='g'; desc='EN: ghbdtn␣ в поле пароля → без изменений, EN'; rep=$i; keys='ghbdtn '; expected='ghbdtn '; observed=$pw
          text_ok=$tok; layout_expected=$EN; layout_observed=$f.layout; layout_ok=$lok; focus_class=$f.focus_class; sel_before=$s; diag=(Diag-Sum $dg); diag_lines=@($dg); shot=$shot
          verified_by='заголовок окна страницы (pw=…), ls-spike fg; раскладка — ls-spike fg'; confirmed='автоматически' })
        "edge g#{0}: text={1} lay={2} got=[{3}] | {4}" -f $i,$tok,$lok,$pw,(Diag-Sum $dg)
      }
      Stop-LsAgent; Stop-Procs @('msedge')
    }
    'web3' {
      # Прогон 3: смена элемента в окне браузера и сразу слово. fields.html: #a, #b (textarea). Текст — заголовок окна (a=, b=).
      # first: #a, EN, ghbdtn␣ → #a привет␣. tab: #a в фокусе, EN, Tab и сразу ghbdtn␣ → #b привет␣.
      # click: #b в фокусе, EN, щелчок мышью в #a и сразу ghbdtn␣ → #a привет␣.
      $bn = if ($Browser -eq 'edge') { 'Microsoft Edge' } else { 'Google Chrome' }
      Stop-Procs @('msedge','chrome'); Start-Sleep 1; Ensure-Other
      Start-Browser $Browser @($FieldsUrl); $null = SpikeJ 'activate LS-Spike Fields'; foreach ($k in 1..2) { $null = SpikeJ 'sel' }
      Start-LsAgent $AgentArgs
      $null = M3Shot "$Tag-$Browser-web3-start"
      foreach ($ck in $Checks) {
        foreach ($i in 1..$Reps) {
          $null = SpikeJ 'activate LS-Spike Fields'; Start-Sleep -Milliseconds 300
          Mouse-Click 300 $script:BY; Start-Sleep -Milliseconds 300; Sel-All-Del
          Mouse-Click 300 $script:AY; Start-Sleep -Milliseconds 300; Sel-All-Del
          if ($ck -eq 'click') { Mouse-Click 300 $script:BY; Start-Sleep -Milliseconds 300 }
          # Прогон 4: tabpause — Tab, пауза 1,5 с, слово; splitclick/splittab — ghb в #a, щелчок/Tab в #b, dtn␣ (FR-13: без исправления)
          $lay0 = Set-StartLayout $EN 'LS-Spike Fields'
          $null = Diag-New
          switch ($ck) {
            'first' { Type-Keys 'ghbdtn ' 60 }
            'tab'   { Key-Tab; Type-Keys 'ghbdtn ' 60 }
            'click' { Mouse-Click 300 $script:AY; Type-Keys 'ghbdtn ' 60 }
            'tabpause'   { Key-Tab; Start-Sleep -Milliseconds 1500; Type-Keys 'ghbdtn ' 60 }
            'splitclick' { Type-Keys 'ghb' 60; Mouse-Click 300 $script:BY; Type-Keys 'dtn ' 60 }
            'splittab'   { Type-Keys 'ghb' 60; Key-Tab; Type-Keys 'dtn ' 60 }
          }
          Start-Sleep -Milliseconds 1500
          $f = SpikeJ 'fg'; $dg = Diag-New
          $ga = Parse-Title $f.title 'a'; $gb = Parse-Title $f.title 'b'
          $exp = @{ first=@('привет ',''); click=@('привет ',''); tab=@('','привет '); tabpause=@('','привет '); splitclick=@('ghb','dtn '); splittab=@('ghb','dtn ') }[$ck]
          $ea = $exp[0]; $eb = $exp[1]; $elay = if ($ck -like 'split*') { $EN } else { $RU }
          $tok = ($ga -ceq $ea) -and ($gb -ceq $eb); $lok = ($f.layout -eq $elay)
          $shot = $null; if ($i -eq 1 -or -not ($tok -and $lok)) { $shot = M3Shot "$Tag-$Browser-$ck-$i" }
          Rec ([ordered]@{ step='M3-web3'; agent_args=$AgentArgs; start_layout=$lay0; app=$bn; exe=$f.exe; field='textarea #a/#b (fields.html)'; scenario=$ck; rep=$i; keys=$(if ($ck -like 'split*') { 'ghb | dtn ' } else { 'ghbdtn ' })
            expected_a=$ea; observed_a=$ga; expected_b=$eb; observed_b=$gb; text_ok=$tok; layout_expected=$elay; layout_observed=$f.layout; layout_ok=$lok
            diag=(Diag-Sum $dg); diag_lines=@($dg); shot=$shot; verified_by='заголовок окна страницы (a=…, b=…) через ls-spike fg; раскладка — ls-spike fg'; confirmed='автоматически' })
          "{0} {1}#{2}: text={3} lay={4} a=[{5}] b=[{6}] | {7}" -f $Browser,$ck,$i,$tok,$lok,$ga,$gb,(Diag-Sum $dg)
        }
      }
      Stop-LsAgent; Stop-Procs @('msedge','chrome')
    }
    'idle25' {
      # Сторож без ввода: после запуска ls-agent 25 с ничего не нажимается (и ls-spike не вызывается: activate шлёт F24)
      $d = $Apps['notepad']
      Stop-Procs $d.proc; Start-Sleep 1; Clean-Files; & $d.launch; $null = SpikeJ "activate $($d.win)"
      Stop-LsAgent; $null = Diag-New
      $sw = [Diagnostics.Stopwatch]::StartNew()
      & "$VmDir\guest-ui.ps1" -Exe C:\ls\ls-agent.exe -Arguments "--diag-log $($script:Diag) $AgentArgs"
      $launched = $sw.Elapsed.TotalSeconds
      while ($sw.Elapsed.TotalSeconds -lt $launched + 27) { Start-Sleep -Milliseconds 200 }
      $dg = Diag-New; $re = @($dg | ? { $_.note -eq 'hooks_reinstalled' })
      Rec ([ordered]@{ step='M3-idle25'; agent_args=$AgentArgs; launched_s=[math]::Round($launched,1); waited_s=[math]::Round($sw.Elapsed.TotalSeconds,1); hooks_reinstalled=$re.Count; ok=($re.Count -eq 0); diag=(Diag-Sum $dg); diag_lines=@($dg); verified_by='diag.jsonl'; input='нет ввода 27 с после запуска' })
      "idle25: hooks_reinstalled=$($re.Count) | $(Diag-Sum $dg)"
      Stop-LsAgent; Stop-Procs $d.proc
    }
    'appfocus10' {
      # Сбой 4: typoglot.exe запускается с нуля, окно настроек впереди; Alt+Tab в Блокнот, сразу сценарий a. 10 запусков.
      $d = $Apps['notepad']
      Stop-LsAgent; Stop-Procs $d.proc; Start-Sleep 1; Clean-Files; Ensure-Other; & $d.launch
      foreach ($i in 1..$Reps) {
        Stop-LsAgent
        $lay0 = Set-StartLayout $EN $d.win; & $d.reset
        $script:Diag = 'C:\ls\diag-app.jsonl'; $null = Diag-New
        & "$VmDir\guest-ui.ps1" -Exe C:\ls\typoglot.exe -Arguments '--diag-log C:\ls\diag-app.jsonl'
        Start-Sleep 5
        $fg1 = SpikeJ 'fg'
        Key-AltTab; Start-Sleep -Milliseconds 900
        $fg2 = SpikeJ 'fg'
        $null = Diag-New
        Type-Keys 'ghbdtn ' 60; Start-Sleep -Milliseconds 1500
        $f = SpikeJ 'fg'; $got = & $d.read; $dg = Diag-New
        $shot = $null; if ($i -eq 1 -or $got -cne 'привет ') { $shot = M3Shot "$Tag-appfocus-$i" }
        $tok = ($got -ceq 'привет '); $lok = ($f.layout -eq $RU)
        Rec ([ordered]@{ step='M3-appfocus'; rep=$i; start_layout=$lay0; before_alttab=@{ exe=$fg1.exe; title=$fg1.title; layout=$fg1.layout }; after_alttab=@{ exe=$fg2.exe; layout=$fg2.layout }; app=$d.app; field=$d.field; agent='typoglot.exe --diag-log C:\ls\diag-app.jsonl (запуск с нуля)'; scenario='a'; expected='привет '; observed=$got
          text_ok=$tok; layout_expected=$RU; layout_observed=$f.layout; layout_ok=$lok; diag=(Diag-Sum $dg); diag_lines=@($dg); shot=$shot; verified_by=$d.how; confirmed='автоматически' })
        "appfocus #{0}: до Alt+Tab {1} [{2}] lay={3}; после {4} lay={5}; text={6} lay={7} got=[{8}] | {9}" -f $i,$fg1.exe,$fg1.title,$fg1.layout,$fg2.exe,$fg2.layout,$tok,$lok,$got,(Diag-Sum $dg)
      }
      Stop-LsAgent; Stop-Procs $d.proc
    }
    'app' {
      # Полная программа typoglot.exe (трей, плашка, настройки): a и b в Блокноте, снимки с плашкой
      $d = $Apps['notepad']
      Stop-Procs $d.proc; Start-Sleep 1; Clean-Files; Ensure-Other; & $d.launch
      "старт: " + (Start-LsAgent '' 'C:\ls\diag-app.jsonl' $AppExe)
      Start-Sleep 3; $null = M3Shot 'm3-app-start'
      $fgs = SpikeJ 'fg'; "окно после запуска: $($fgs.exe) [$($fgs.title)]"
      foreach ($sc in @($Scen | ? { $_.id -in $AppScen -and -not $_.web })) {
        # Каждый сценарий — с чистой памятью языка окна: после трёх слов одного языка программа
        # сама включает этот язык при входе в окно (функция 2, память чата), и стенд не смог бы
        # начать следующий сценарий в чужой раскладке. Поле очищается до выбора раскладки, чтобы
        # при входе в окно в нём не было текста прошлого сценария.
        if ($sc -ne @($Scen | ? { $_.id -in $AppScen -and -not $_.web })[0]) { "  перезапуск typoglot перед сценарием $($sc.id): " + (Start-LsAgent '' 'C:\ls\diag-app.jsonl' $AppExe); Start-Sleep 2 }
        foreach ($i in 1..$Reps) {
          $null = SpikeJ "activate $($d.win)"; Start-Sleep -Milliseconds 300; & $d.reset
          $lay0 = Set-StartLayout $sc.start $d.win; $null = Diag-New
          Type-Keys $sc.keys 60
          $badge = $null; if ($i -eq 1) { Start-Sleep -Milliseconds 250; $badge = M3Shot "m3-app-$($sc.id)-badge" }
          Start-Sleep -Milliseconds 1500
          if ($sc.after -eq 'bs') { Key-Backspace; Start-Sleep -Milliseconds 300; if ($i -eq 1) { $null = M3Shot "m3-app-b-after-undo" }; Start-Sleep -Milliseconds 1000 }
          if ($sc.after -eq 'pause') { Send-Scan ([byte[]](0xE1,0x1D,0x45,0xE1,0x9D,0xC5)); Start-Sleep -Milliseconds 1300 }
          $f = SpikeJ 'fg'; $got = & $d.read; $dg = Diag-New
          $tok = ($got -ceq $sc.exp); $lok = ($f.layout -eq $sc.lay)
          Rec ([ordered]@{ step='M3-app'; start_layout=$lay0; app=$d.app; exe=$f.exe; field=$d.field; agent="$AppExe --diag-log C:\ls\diag-app.jsonl"; scenario=$sc.id; desc=$sc.desc; rep=$i; keys=$sc.keys; expected=$sc.exp; observed=$got
            text_ok=$tok; layout_expected=$sc.lay; layout_observed=$f.layout; layout_ok=$lok; focus_class=$f.focus_class; diag=(Diag-Sum $dg); diag_lines=@($dg); shot=$badge; verified_by=$d.how; confirmed='автоматически; плашка — по снимку' })
          "app {0}#{1}: text={2} lay={3} exp=[{4}] got=[{5}] | {6}" -f $sc.id,$i,$tok,$lok,$sc.exp,$got,(Diag-Sum $dg)
          if ($sc.after -in 'bs', 'pause') { "  перезапуск typoglot после отмены (FR-12): " + (Start-LsAgent '' 'C:\ls\diag-app.jsonl' $AppExe); Start-Sleep 2 }
        }
      }
      Stop-LsAgent; Stop-Procs $d.proc
    }
    'watchdog2' {
      # Вторая постановка проверки сторожа: в первой прогон «до» начался позже 20 с, а перехват вернула
      # повторная установка, вызванная запуском (см. отчёт). Здесь клавиши нажимаются до снятия (каждые ~5 с),
      # после снятия — три клавиши, 12 с ожидания, затем сценарий a ×3. Время — по часам хоста от запуска агента.
      $d = $Apps['notepad']
      Stop-Procs $d.proc; Start-Sleep 1; Clean-Files; & $d.launch; $null = SpikeJ "activate $($d.win)"
      $lay0 = Set-StartLayout $EN $d.win
      Stop-LsAgent; $null = Diag-New
      $sw = [Diagnostics.Stopwatch]::StartNew()
      & "$VmDir\guest-ui.ps1" -Exe C:\ls\ls-agent.exe -Arguments '--diag-log C:\ls\diag.jsonl --drop-hooks-after 20'
      $launched = $sw.Elapsed.TotalSeconds
      $marks = [ordered]@{ launched_s = [math]::Round($launched, 1) }
      foreach ($at in 4, 9, 14, 18) { while ($sw.Elapsed.TotalSeconds -lt $launched + $at) { Start-Sleep -Milliseconds 100 }; Type-Keys 'x' 0; $marks["x_at_$at"] = [math]::Round($sw.Elapsed.TotalSeconds, 1) }
      while ($sw.Elapsed.TotalSeconds -lt $launched + 27) { Start-Sleep -Milliseconds 100 }
      $marks['zzz_s'] = [math]::Round($sw.Elapsed.TotalSeconds, 1); Type-Keys 'zzz' 150
      Start-Sleep -Seconds 12
      $dg = Diag-New
      $txt = & $d.read
      $re = @($dg | ? { $_.note -eq 'hooks_reinstalled' })
      Rec ([ordered]@{ step='M3-watchdog2'; phase='до снятия x×4, после снятия zzz, ожидание 12 с'; marks=$marks; text_after=$txt; hooks_reinstalled=$re.Count; diag=(Diag-Sum $dg); diag_lines=@($dg); verified_by='diag.jsonl (t, hook_calls в stats) + файл n1.txt' })
      "watchdog2: marks=$($marks | ConvertTo-Json -Compress) text=[$txt] | $(Diag-Sum $dg)"
      foreach ($i in 1..$Reps) {
        $lay0 = Set-StartLayout $EN $d.win; & $d.reset; $null = Diag-New
        Type-Keys 'ghbdtn ' 60; Start-Sleep -Milliseconds 1500
        $f = SpikeJ 'fg'; $got = & $d.read; $dg = Diag-New
        Rec ([ordered]@{ step='M3-watchdog2'; phase='после восстановления'; start_layout=$lay0; app=$d.app; field=$d.field; scenario='a'; rep=$i; expected='привет '; observed=$got; text_ok=($got -ceq 'привет '); layout_expected=$RU; layout_observed=$f.layout; layout_ok=($f.layout -eq $RU); diag=(Diag-Sum $dg); diag_lines=@($dg); verified_by=$d.how; confirmed='автоматически' })
        "watchdog2 после a#{0}: [{1}] lay={2} | {3}" -f $i,$got,$f.layout,(Diag-Sum $dg)
      }
      Stop-LsAgent; Stop-Procs $d.proc
    }
    'watchdog' {
      $d = $Apps['notepad']
      Stop-Procs $d.proc; Start-Sleep 1; Clean-Files; & $d.launch; $null = SpikeJ "activate $($d.win)"
      $t0 = Get-Date
      Start-LsAgent '--drop-hooks-after 20'
      # до снятия: один прогон a
      $lay0 = Set-StartLayout $EN $d.win; & $d.reset; $null = Diag-New; Type-Keys 'ghbdtn ' 60; Start-Sleep -Milliseconds 1500
      $f = SpikeJ 'fg'; $got = & $d.read; $dg = Diag-New
      Rec ([ordered]@{ step='M3-watchdog'; phase='до снятия перехвата'; app=$d.app; field=$d.field; scenario='a'; expected='привет '; observed=$got; text_ok=($got -ceq 'привет '); layout_observed=$f.layout; layout_ok=($f.layout -eq $RU); diag=(Diag-Sum $dg); diag_lines=@($dg); verified_by=$d.how })
      "watchdog до: [$got] lay=$($f.layout) | $(Diag-Sum $dg)"
      $wait = 20 + 4 + 2 - ((Get-Date) - $t0).TotalSeconds; if ($wait -gt 0) { Start-Sleep -Seconds ([int][math]::Ceiling($wait)) }
      $lay0 = Set-StartLayout $EN $d.win
      & $d.reset; $null = Diag-New
      # после снятия: несколько клавиш (система их видит, перехват — нет)
      $tk = Get-Date; Type-Keys 'ghbdtn ' 60; Start-Sleep -Milliseconds 1500
      $f = SpikeJ 'fg'; $got = & $d.read; $dg = Diag-New
      Rec ([ordered]@{ step='M3-watchdog'; phase='после снятия, до восстановления'; app=$d.app; field=$d.field; scenario='клавиши ghbdtn␣ без перехвата'; expected='ghbdtn '; observed=$got; text_ok=($got -ceq 'ghbdtn '); layout_observed=$f.layout; diag=(Diag-Sum $dg); diag_lines=@($dg); verified_by=$d.how })
      "watchdog без перехвата: [$got] lay=$($f.layout) | $(Diag-Sum $dg)"
      Start-Sleep -Seconds 12
      $dg = Diag-New
      "watchdog за 12 с: $(Diag-Sum $dg)"
      $re = @($dg | ? { $_.note -eq 'hooks_reinstalled' })
      Rec ([ordered]@{ step='M3-watchdog'; phase='ожидание 12 с'; hooks_reinstalled=$re.Count; diag=(Diag-Sum $dg); diag_lines=@($dg); verified_by='diag.jsonl' })
      foreach ($i in 1..$Reps) {
        $lay0 = Set-StartLayout $EN $d.win; & $d.reset; $null = Diag-New
        Type-Keys 'ghbdtn ' 60; Start-Sleep -Milliseconds 1500
        $f = SpikeJ 'fg'; $got = & $d.read; $dg = Diag-New
        Rec ([ordered]@{ step='M3-watchdog'; phase='после восстановления'; app=$d.app; field=$d.field; scenario='a'; rep=$i; expected='привет '; observed=$got; text_ok=($got -ceq 'привет '); layout_expected=$RU; layout_observed=$f.layout; layout_ok=($f.layout -eq $RU); diag=(Diag-Sum $dg); diag_lines=@($dg); verified_by=$d.how; confirmed='автоматически' })
        "watchdog после a#{0}: [{1}] lay={2} | {3}" -f $i,$got,$f.layout,(Diag-Sum $dg)
      }
      Stop-LsAgent; Stop-Procs $d.proc
    }
  }
}
