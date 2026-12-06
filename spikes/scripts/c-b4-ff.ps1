# Раунд 3, B4: Firefox 161.0.1 (профиль C:\ls\ff-prof, условия использования приняты владельцем, вход в учётные записи не выполнялся).
# Поля: textarea fields.html (сценарии a–f), адресная строка без совпадения в истории и с совпадением (ghbdtnabc.localhost:8099), поле пароля (режимы del и none).
# Агент: postfocus, scan, пауза 3 мс. Нажатия — Hyper-V (Msvm_Keyboard). Подтверждение: заголовок окна (a=/b=/pw=) для страницы, ls-spike read (UIA) для адресной строки.
# Использование: c-b4-ff.ps1 -Parts ta,omni,pw [-Out c-b4-ff.jsonl]
param([string[]]$Parts = @('ta','omni','pw'), [string]$Out = 'c-b4-ff.jsonl', [string]$Guard = 'del')
. "$PSScriptRoot\c-lib.ps1"
$FF = 'Firefox 161.0.1'
$FFExe = 'C:\Program Files\Mozilla Firefox\firefox.exe'
function Key-ShiftTab { Send-Scan ([byte[]](0x2A,0x0F,0x8F,0xAA)) }
function Sel-All-Del { Key-Ctrl 'a'; Start-Sleep -Milliseconds 120; Key-Backspace; Start-Sleep -Milliseconds 300 }
function Start-FF([string[]]$urls) {
  Stop-Procs @('firefox'); Start-Sleep 3
  & "$VmDir\guest-ui.ps1" -Exe $FFExe -Arguments ("-no-remote -profile C:\ls\ff-prof " + ($urls -join ' '))
  Start-Sleep 10
  $null = SpikeJ 'activate Firefox'; foreach ($i in 1..2) { $null = SpikeJ 'sel' }   # включить дерево доступности (холодный старт)
}
function Ensure-Seed {
  $n = Guest { (Get-NetTCPConnection -LocalPort 8099 -State Listen -EA SilentlyContinue | measure).Count }
  if ([int]$n -eq 0) { & "$VmDir\guest-ui.ps1" -Exe powershell.exe -Arguments '-NoProfile -WindowStyle Hidden -ExecutionPolicy Bypass -File C:\ls\c-seed-server.ps1'; Start-Sleep 4 }
}
function Rec($step, $field, $scn, $rep, $typed, $exp, $got, $expLay, $lay, $lg, $how, $extra) {
  $r = [ordered]@{ step=$step; app=$FF; field=$field; scenario=$scn; rep=$rep; typed=$typed; expected=$exp; observed=$got; text_ok=($got -ceq $exp)
    layout_expected=$expLay; layout_observed=$lay; layout_ok=($lay -eq $expLay); log_summary=(Log-Summary $lg); agent_log=@($lg); verified_by=$how; agent="postfocus scan, пауза 3 мс, защита=$Guard" }
  if ($extra) { foreach ($k in $extra.Keys) { $r[$k] = $extra[$k] } }
  Add-Rec $Out $r
  "{0} {1} #{2}: text_ok={3} lay_ok={4} exp=[{5}] got=[{6}] | {7}" -f $step,$scn,$rep,$r.text_ok,$r.layout_ok,$exp,$got,$r.log_summary
}
$Scn = @(
  @{ id='a'; desc='ghbdtn␣ → привет␣ (EN→RU)'; typed='ghbdtn '; exp='привет '; start=$EN; lay=$RU; reps=3 }
  @{ id='b'; desc='ghbdtn␣, затем Backspace (отмена) → ghbdtn␣, EN'; typed='ghbdtn '; after='bs'; exp='ghbdtn '; start=$EN; lay=$EN; reps=3 }
  @{ id='c'; desc='cgfcb,j␣ → спасибо␣'; typed='cgfcb,j '; exp='спасибо '; start=$EN; lay=$RU; reps=3 }
  @{ id='d'; desc='abc␣ ghbdtn␣ → abc привет␣'; typed='abc ghbdtn '; exp='abc привет '; start=$EN; lay=$RU; reps=3 }
  @{ id='e'; desc='пакет ghbdtn ghbdtn␣ (Type-Burst)'; typed='ghbdtn ghbdtn '; burst=$true; exp='привет привет '; start=$EN; lay=$RU; reps=5 }
  @{ id='f'; desc='из RU: руддщ␣ → hello␣, EN'; typed='hello '; exp='hello '; start=$RU; lay=$EN; reps=3 }
)
function Type-Scn($sc) {
  if ($sc.burst) { $null = Type-Burst $sc.typed; Start-Sleep -Milliseconds 1800 }
  elseif ($sc.id -eq 'd') { Type-Keys 'abc ' 60; Start-Sleep -Milliseconds 500; Type-Keys 'ghbdtn ' 60; Start-Sleep -Milliseconds 1200 }
  else { Type-Keys $sc.typed 60; Start-Sleep -Milliseconds 1300 }
  if ($sc.after -eq 'bs') { Key-Backspace; Start-Sleep -Milliseconds 1300 }
}

if ($Parts -contains 'ta') {
  Start-FF @($FieldsUrl)
  $fg0 = SpikeJ 'fg'; $s1 = SpikeJ 'sel'; $s2 = SpikeJ 'sel'; $r1 = SpikeJ 'read'; $r2 = SpikeJ 'read'; $null = Shot 'c-b4-ff-ta-start'
  Add-Rec $Out ([ordered]@{ step='B4-diag'; app=$FF; field='textarea #a (fields.html)'; fg=$fg0; sel_first=$s1; sel_second=$s2; read_first=@{ source=$r1.source; control_type=$r1.control_type; class=$r1.class; chars=([string]$r1.text).Length; ms=$r1.ms }; read_second=@{ source=$r2.source; chars=([string]$r2.text).Length; ms=$r2.ms }; shot='shots/c-b4-ff-ta-start.png'; verified_by='ls-spike sel/read + снимок' })
  "ta diag: fg={0} sel1={1}/{2} sel2={3} read src={4}" -f $fg0.focus_class,$s1.selection_len,$s1.source,$s2.selection_len,$r1.source
  Start-Agent 'b4-ff-ta' $Guard
  foreach ($sc in $Scn) { foreach ($i in 1..$sc.reps) {
    $null = SpikeJ 'activate LS-Spike Fields'; $null = SpikeJ "switch postfocus $($sc.start)"
    Sel-All-Del; $null = Log-New
    Type-Scn $sc
    $f = SpikeJ 'fg'; $lg = Log-New; $got = Parse-Title $f.title 'a'
    if ($i -eq 1) { $null = Shot "c-b4-ff-ta-$($sc.id)" }
    Rec 'B4' 'textarea #a (fields.html)' $sc.desc $i $sc.typed $sc.exp $got $sc.lay $f.layout $lg 'заголовок окна (a=…) + ls-spike fg (раскладка)' @{ scenario_id=$sc.id; focus_class=$f.focus_class }
  } }
  Stop-Agent; Stop-Procs @('firefox')
}

if ($Parts -contains 'omni') {
  Ensure-Seed
  foreach ($variant in 'nohist','hist') {
    Start-FF @($(if ($variant -eq 'hist') { $SeedUrl } else { 'about:blank' }), $FieldsUrl)
    $field = if ($variant -eq 'hist') { 'адресная строка (в истории есть ghbdtnabc.localhost:8099)' } else { 'адресная строка (совпадений в истории нет)' }
    $sc2 = if ($variant -eq 'hist') { @($Scn | ? { $_.id -in 'a','b' }) } else { @($Scn | ? { $_.id -in 'a','b','c','f' }) }
    Start-Agent "b4-ff-omni-$variant" $Guard
    foreach ($sc in $sc2) { foreach ($i in 1..3) {
      $null = SpikeJ 'activate Firefox'; $null = SpikeJ "switch postfocus $($sc.start)"
      Omni-Reset; $null = Log-New
      Type-Scn $sc
      $r = SpikeJ 'read'; $f = SpikeJ 'fg'; $lg = Log-New
      if ($i -eq 1) { $null = Shot "c-b4-ff-omni-$variant-$($sc.id)" }
      Rec 'B4' $field $sc.desc $i $sc.typed $sc.exp $r.text $sc.lay $f.layout $lg 'ls-spike read (UIA значение) + ls-spike fg + снимок на повторе 1' @{ scenario_id=$sc.id; history_match=($variant -eq 'hist'); read_source=$r.source }
    } }
    Stop-Agent
  }
  Stop-Procs @('firefox')
}

if ($Parts -contains 'pw') {
  foreach ($m in 'del','none') {
    Start-FF @($FieldsPwUrl)
    Start-Agent "b4-ff-pw-$m" $m
    foreach ($i in 1..3) {
      $null = SpikeJ 'activate LS-Spike Fields'; $null = SpikeJ "switch postfocus $EN"
      Key-F5; Start-Sleep -Milliseconds 2500; Key-Tab; Start-Sleep -Milliseconds 200; Key-Tab; Start-Sleep -Milliseconds 300; Sel-All-Del
      $s = SpikeJ 'sel'; $null = Log-New
      Type-Keys 'ghbdtn ' 60; Start-Sleep -Milliseconds 1500
      $f = SpikeJ 'fg'; $lg = Log-New; $pw = Parse-Title $f.title 'pw'
      if ($i -eq 1) { $null = Shot "c-b4-ff-pw-$m" }
      $exp = if ($m -eq 'del') { 'ghbdtn ' } else { 'привет ' }; $expLay = if ($m -eq 'del') { $EN } else { $RU }
      $skipEv = @($lg | ? { $_ -isnot [string] -and $_.event -eq 'skip' -and $_.reason -eq 'password' }).Count
      Add-Rec $Out ([ordered]@{ step='B4'; app=$FF; field='поле пароля #pw (fields-pw.html)'; guard_mode=$m; scenario='ghbdtn␣ в поле пароля'; rep=$i; sel_before=$s; is_password_seen=$s.is_password; typed='ghbdtn '; expected=$exp; observed=$pw; text_ok=($pw -ceq $exp)
        layout_expected=$expLay; layout_observed=$f.layout; layout_ok=($f.layout -eq $expLay); log_skip_password=$skipEv; log_summary=(Log-Summary $lg); agent_log=@($lg); verified_by='заголовок окна (pw=…) + ls-spike fg + журнал агента; признак пароля — ls-spike sel'; agent="postfocus scan, пауза 3 мс, защита=$m"; note=$(if($m -eq 'none'){'контроль без защиты: исправление пароля — дефект'}else{''}) })
      "pw {0} #{1}: is_pw={2} got=[{3}] exp=[{4}] skip={5} lay={6}" -f $m,$i,$s.is_password,$pw,$exp,$skipEv,$f.layout
    }
    Stop-Agent
  }
  Stop-Procs @('firefox')
}
