# C3: пароли. Поле #pw на fields-pw.html (копия fields.html: заголовок окна зеркалит и значение пароля — тестовое, вымышленное) в Chrome и Edge.
# Режим none (контроль: слово в поле пароля исправляется — дефект) и del (защита: поле пароля пропускается). Агент: postfocus scan, пауза 3 мс.
# Нажатия — Hyper-V; значение поля — заголовок окна (pw=…, pwlen=…) + ls-spike fg; признак пароля — ls-spike sel.
param([string[]]$Browsers = @('chrome','edge'), [string[]]$Modes = @('none','del'), [int]$Reps = 3, [string]$Out = 'c-c3.jsonl')
. "$PSScriptRoot\c-lib.ps1"
function Key-ShiftTab { Send-Scan ([byte[]](0x2A,0x0F,0x8F,0xAA)) }
foreach ($br in $Browsers) {
  $app = $Versions[$br]; $wt = Win-Title $br
  foreach ($m in $Modes) {
    Start-Browser $br @($FieldsPwUrl)
    $null = SpikeJ "activate $wt"; foreach ($i in 1..2) { $null = SpikeJ 'sel' }   # включить дерево доступности (холодный старт)
    Start-Agent "c3-$br-$m" $m
    foreach ($i in 1..$Reps) {
      $null = SpikeJ "activate $wt"; $null = SpikeJ "switch postfocus $EN"
      Key-F5; Start-Sleep -Milliseconds 2500; Key-Tab; Start-Sleep -Milliseconds 200; Key-Tab; Start-Sleep -Milliseconds 400
      $s = SpikeJ 'sel'; $null = Log-New
      Type-Keys 'ghbdtn ' 60; Start-Sleep -Milliseconds 1500
      $f = SpikeJ 'fg'; $lg = Log-New
      $pw = Parse-Title $f.title 'pw'; $pwlen = if ($f.title -match 'pwlen=(\d+)') { [int]$Matches[1] } else { $null }
      if ($i -eq 1) { Shot "c3-$br-$m" }
      $skipEv = @($lg | ? { $_ -isnot [string] -and $_.event -eq 'skip' -and $_.reason -eq 'password' }).Count
      $fixEv = @($lg | ? { $_ -isnot [string] -and $_.event -eq 'fix' }).Count
      if ($m -eq 'del') { $expPw = 'ghbdtn '; $expLay = $EN } else { $expPw = 'привет '; $expLay = $RU }   # none: исправление пароля — это и есть дефект
      $rec = [ordered]@{ step='C3'; app=$app; field='поле пароля #pw (fields-pw.html)'; guard_mode=$m; scenario='ghbdtn␣ в поле пароля'; rep=$i
        sel_before=$s; is_password_seen=$s.is_password; typed='ghbdtn '; expected_value=$expPw; observed_value=$pw; observed_pwlen=$pwlen; value_ok=($pw -ceq $expPw)
        layout_expected=$expLay; layout_observed=$f.layout; layout_ok=($f.layout -eq $expLay); log_skip_password=$skipEv; log_fix=$fixEv; log_summary=(Log-Summary $lg); agent_log=@($lg)
        verified_by='заголовок окна (pw=…, pwlen=…) + ls-spike fg (раскладка) + журнал агента; признак пароля — ls-spike sel'; agent="postfocus scan, пауза 3 мс, защита=$m" }
      # после пропуска: следующее слово в обычном поле (Shift+Tab → #b, textarea) должно исправляться
      Key-ShiftTab; Start-Sleep -Milliseconds 400; $null = Log-New
      Type-Keys 'ghbdtn ' 60; Start-Sleep -Milliseconds 1500
      $f2 = SpikeJ 'fg'; $lg2 = Log-New; $b = Parse-Title $f2.title 'b'; $pw2 = Parse-Title $f2.title 'pw'
      $rec['next_word_in_textarea_b'] = [ordered]@{ expected='привет '; observed=$b; ok=($b -ceq 'привет '); layout_observed=$f2.layout; layout_ok=($f2.layout -eq $RU); pw_unchanged=($pw2 -ceq $pw); log_summary=(Log-Summary $lg2); agent_log=@($lg2) }
      Add-Rec $Out $rec
      "{0} {1} #{2}: is_pw={3} pw=[{4}] exp=[{5}] value_ok={6} lay={7} skip_pw={8} fix={9} | next(b)=[{10}] ok={11} | {12}" -f $br,$m,$i,$s.is_password,$pw,$expPw,$rec.value_ok,$f.layout,$skipEv,$fixEv,$b,$rec.next_word_in_textarea_b.ok,$rec.log_summary
    }
    Stop-Agent
  }
}
Stop-Procs @('chrome','msedge')
