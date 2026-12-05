# Раунд 3, B4: KeePassXC 2.8.0, поле пароля на экране разблокировки локальной базы C:\ls\t.kdbx (тестовая база, создана keepassxc-cli; вход в учётные записи не выполнялся).
# Режимы защиты: del (поле пароля пропускается) и none (контроль). Текст пароля независимо прочитать нельзя (поле скрыто): подтверждение — признак пароля ls-spike sel (is_password),
# раскладка (ls-spike fg) и журнал агента (событие skip/fix) + снимок. Повторы 3 на режим.
param([string]$Out = 'c-b4-kp-pw.jsonl')
. "$PSScriptRoot\c-lib.ps1"
foreach ($m in 'del','none') {
  Stop-Procs @('KeePassXC'); Start-Sleep 2
  & "$VmDir\guest-ui.ps1" -Exe 'C:\Program Files\KeePassXC\KeePassXC.exe' -Arguments 'C:\ls\t.kdbx'; Start-Sleep 12
  $null = SpikeJ 'activate KeePassXC'; foreach ($i in 1..2) { $null = SpikeJ 'sel' }
  Start-Agent "b4-kp-pw-$m" $m
  foreach ($i in 1..3) {
    $null = SpikeJ 'activate KeePassXC'; $null = SpikeJ "switch postfocus $EN"
    Key-Ctrl 'a'; Start-Sleep -Milliseconds 150; Key-Backspace; Start-Sleep -Milliseconds 400
    $s = SpikeJ 'sel'; $null = Log-New
    Type-Keys 'ghbdtn ' 60; Start-Sleep -Milliseconds 1500
    $f = SpikeJ 'fg'; $lg = Log-New
    if ($i -eq 1) { $null = Shot "c-b4-kp-pw-$m" }
    $skipEv = @($lg | ? { $_ -isnot [string] -and $_.event -eq 'skip' -and $_.reason -eq 'password' }).Count
    $fixEv = @($lg | ? { $_ -isnot [string] -and $_.event -eq 'fix' }).Count
    $expLay = if ($m -eq 'del') { $EN } else { $RU }
    Add-Rec $Out ([ordered]@{ step='B4'; app='KeePassXC 2.8.0'; field='поле пароля экрана разблокировки базы'; guard_mode=$m; scenario='ghbdtn␣ в поле пароля'; rep=$i; sel_before=$s; is_password_seen=$s.is_password
      layout_expected=$expLay; layout_observed=$f.layout; layout_ok=($f.layout -eq $expLay); log_skip_password=$skipEv; log_fix=$fixEv; log_summary=(Log-Summary $lg); agent_log=@($lg)
      verified_by='ls-spike sel (is_password) + ls-spike fg (раскладка) + журнал агента + снимок; текст пароля независимо не прочитан (поле скрыто)'; agent="postfocus scan, пауза 3 мс, защита=$m"; note=$(if($m -eq 'none'){'контроль без защиты: исправление пароля — дефект'}else{''}) })
    "pw {0} #{1}: is_pw={2} src={3} lay={4} (ожид. {5}) skip={6} fix={7}" -f $m,$i,$s.is_password,$s.source,$f.layout,$expLay,$skipEv,$fixEv
  }
  Stop-Agent
}
Stop-Procs @('KeePassXC')
