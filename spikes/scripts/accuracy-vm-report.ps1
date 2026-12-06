# Сводка прогона accuracy-vm.ps1: таблицы по программам, виды несовпадений, счётчики журнала диагностики.
#   accuracy-vm-report.ps1 [-Tag run1] [-Apps notepad,edge,chrome,vscode]  -> Markdown в стандартный вывод
# Читает spikes/results/accuracy-vm/<tag>-<программа>.jsonl, diag-<tag>-<программа>.jsonl и messages-*.jsonl.
# Для программ из -StrictApps (ядро включает для них строгий режим: code, cursor) эталон симулятора берётся из
# messages-*-app-code.jsonl (export_stream … code); в итоговой таблице такие программы идут двумя строками.
param([string]$Tag = 'run1', [string[]]$Apps = @('notepad','edge','chrome','vscode'), [string[]]$StrictApps = @('vscode'))
$ErrorActionPreference = 'Stop'
$Dir = Join-Path (Resolve-Path "$PSScriptRoot\..\..").Path 'spikes\results\accuracy-vm'
function Load([string]$f) { @(Get-Content (Join-Path $Dir $f) -Encoding UTF8 | ? { $_.Trim() } | % { $_ | ConvertFrom-Json }) }

# --- сообщения и таблицы «клавиша -> знак» из ядра (crates/core/src/layouts.rs: [en, EN, ru, RU, uk, UK])
$Msg = @{}; $Map = @{ en=@{}; ru=@{}; uk=@{} }
foreach ($line in (Get-Content (Join-Path $Dir '..\..\..\crates\core\src\layouts.rs') -Encoding UTF8)) {
  if ($line -notmatch '^\s*\((0x[0-9A-Fa-f]{2}), \[(.+)\]\),') { continue }
  $scan = [Convert]::ToInt32($Matches[1], 16)
  $ch = @([regex]::Matches($Matches[2], "'(\\.|[^'\\])'") | % { $v = $_.Groups[1].Value; if ($v.Length -eq 2) { $v.Substring(1) } else { $v } })
  if ($ch.Count -ne 6) { continue }
  $i = 0; foreach ($l in 'en','ru','uk') { $Map[$l]["$scan/0"] = $ch[$i]; $Map[$l]["$scan/1"] = $ch[$i + 1]; $i += 2 }
}
foreach ($f in 'messages-ru-start-en.jsonl','messages-en-start-ru.jsonl','messages-uk-start-en.jsonl') { foreach ($m in (Load $f)) { $Msg["$($m.lang)-start-$($m.start)/$($m.n)"] = $m } }
$Strict = @{}
foreach ($f in 'messages-ru-start-en-app-code.jsonl','messages-en-start-ru-app-code.jsonl','messages-uk-start-en-app-code.jsonl') { if (Test-Path (Join-Path $Dir $f)) { foreach ($m in (Load $f)) { $Strict["$($m.lang)-start-$($m.start)/$($m.n)"] = $m } } }
# Что дадут клавиши слова в раскладке $l (неизвестная клавиша — «?»)
function Render($keys, [string]$l) { -join ($keys | % { if ([int]$_[0] -eq 57) { ' ' } else { $c = $Map[$l]["$($_[0])/$($_[1])"]; if ($c) { $c } else { '?' } } }) }
function Words($m) { $w = @(); $cur = @(); foreach ($k in $m.keys) { if ([int]$k[0] -eq 57) { $w += ,@($cur); $cur = @() } else { $cur += ,$k } }; ,$w }
function IsSubseq([string]$a, [string]$b) { $i = 0; foreach ($ch in $b.ToCharArray()) { if ($i -lt $a.Length -and $a[$i] -ceq $ch) { $i++ } }; $i -eq $a.Length }

# Вид несовпадения поля с задуманным текстом
function Kind($m, [string]$got) {
  if ($got -ceq (Render $m.keys $m.start)) { return 'всё сообщение осталось в начальной раскладке' }
  $exp = @($m.text.TrimEnd(' ') -split ' '); $g = @($got.TrimEnd(' ') -split ' '); $w = Words $m
  if ($g.Count -eq $exp.Count) {
    $kinds = @()
    for ($i = 0; $i -lt $exp.Count; $i++) {
      if ($g[$i] -ceq $exp[$i]) { continue }
      $other = @('en','ru','uk' | ? { (Render $w[$i] $_) -ceq $g[$i] })
      if ($other.Count) { $kinds += "слово осталось в чужой раскладке ($($other -join '/'))" }
      elseif ($g[$i].ToLowerInvariant() -ceq $exp[$i].ToLowerInvariant()) { $kinds += 'неверный регистр' }
      elseif ($g[$i].Length -lt $exp[$i].Length -and (IsSubseq $g[$i] $exp[$i])) { $kinds += 'потерян знак' }
      elseif ($g[$i].Length -gt $exp[$i].Length -and (IsSubseq $exp[$i] $g[$i])) { $kinds += 'лишний знак' }
      else { $kinds += 'слово испорчено' }
    }
    if ($got.Length -ne $m.text.Length -and -not $kinds.Count) { $kinds += 'пробел в конце' }
    return (($kinds | Select-Object -Unique) -join ' + ')
  }
  if ($got.Length -lt $m.text.Length -and (IsSubseq $got $m.text)) { return 'потерян знак' }
  if ($got.Length -gt $m.text.Length -and (IsSubseq $m.text $got)) { return 'лишний знак' }
  'текст испорчен'
}

$Names = @{ notepad='Блокнот'; edge='Edge'; chrome='Chrome'; vscode='VS Code' }
$rows = @(); $gaps = @(); $kindRows = @(); $simGap = @(); $diagRows = @(); $other = @()
foreach ($a in $Apps) { foreach ($useStrict in $(if ($a -in $StrictApps -and $Strict.Count) { $false, $true } else { $false })) {
  $f = "$Tag-$a.jsonl"; if (-not (Test-Path (Join-Path $Dir $f))) { continue }
  $r = Load $f
  $label = $Names[$a]; $last = (-not ($a -in $StrictApps -and $Strict.Count)) -or $useStrict
  if ($a -in $StrictApps -and $Strict.Count) { $label += $(if ($useStrict) { ' (эталон: симулятор в строгом режиме, code)' } else { ' (эталон: симулятор в обычном режиме)' }) }
  if ($useStrict) {
    foreach ($x in $r) { $s = $Strict["$($x.set)/$($x.n)"]; $got = if ($x.ok_text) { $s.text } else { [string]$x.got }
      foreach ($kv in @{ ok_sim = ($got -ceq $s.sim); sim_ok = ($s.sim -ceq $s.text); sim = $s.sim; text = $s.text; got = $got }.GetEnumerator()) { $x | Add-Member -Force NoteProperty $kv.Key $kv.Value } }
  }
  $n = $r.Count; $okT = @($r | ? ok_text).Count; $okS = @($r | ? ok_sim).Count
  $both = @($r | ? { -not $_.ok_text -and -not $_.ok_sim -and -not $_.sim_ok }).Count   # и симулятор, и программа не дали задуманного, и по-разному
  $same = @($r | ? { -not $_.ok_text -and $_.ok_sim }).Count                              # программа повторила ошибку симулятора
  $better = @($r | ? { $_.ok_text -and -not $_.ok_sim }).Count                            # в программе верно, в симуляторе нет
  $worse = @($r | ? { -not $_.ok_text -and $_.sim_ok })                                   # симулятор исправил, программа нет
  $stand = @($r | ? { $_.start_tries -gt 1 -or $_.start_layout -ne @{ en='04090409'; ru='04190419'; uk='04220422' }[$_.start] }).Count
  $rows += "| $label | $n | $okT ({0:p1}) | $okS ({1:p1}) | $($worse.Count) | $same | $both | $better | $stand |" -f ($okT / $n), ($okS / $n)
  foreach ($set in ($r | Group-Object set)) { $gaps += "| $label | $($set.Name) | $($set.Count) | $(@($set.Group | ? ok_text).Count) | $(@($set.Group | ? ok_sim).Count) | {0:n0} |" -f (($set.Group | Measure-Object gap_ms -Average).Average) }
  if (-not $last) { continue }
  $kc = @{}
  foreach ($x in ($r | ? { -not $_.ok_text })) {
    $m = $Msg["$($x.set)/$($x.n)"]; $k = Kind $m ([string]$x.got); $kc[$k] = 1 + [int]$kc[$k]
    if ($x.sim_ok) {
      $codes = @($x.diag | ? { $_ -ne 'stats' }) -join ' '
      $simGap += "| $($Names[$a]) | $($x.set) #$($x.n) | ``$($x.text)`` | ``$($x.got)`` | $k | $codes |"
    } else { $other += "| $($Names[$a]) | $($x.set) #$($x.n) | ``$($x.text)`` | ``$($x.sim)`` | ``$($x.got)`` | $k |" }
  }
  foreach ($x in ($r | ? { $_.ok_text -and -not $_.ok_sim })) { $other += "| $($Names[$a]) | $($x.set) #$($x.n) | ``$($x.text)`` | ``$($x.sim)`` | ``$($x.got)`` | в программе верно |" }
  $kindRows += "| $($Names[$a]) | " + (($kc.GetEnumerator() | Sort-Object Value -Descending | % { "$($_.Key): $($_.Value)" }) -join '; ') + ' |'

  # --- журнал диагностики: записи во время сообщений (поле diag) и весь файл
  $ev = @($r | % { $_.diag } | ? { $_ -and $_ -ne 'stats' })
  $dec = $ev | ? { $_ -like 'decision:*' } | % { ($_ -split '[:/]')[1] } | Group-Object | Sort-Object Count -Descending
  $corr = ($dec | ? { $_.Name -like 'Corrected*' } | Measure-Object Count -Sum).Sum
  $skipd = ($dec | ? { $_.Name -notlike 'Corrected*' } | % { "$($_.Name) $($_.Count)" }) -join ', '
  $corrBy = ($dec | ? { $_.Name -like 'Corrected*' } | % { "$($_.Name) $($_.Count)" }) -join ', '
  $fix = @($ev | ? { $_ -like 'fix:*' }); $fixBad = @($fix | ? { $_ -like '*not_ok*' }).Count
  $fixMs = $fix | % { if ($_ -match '/(\d+)ms') { [int]$Matches[1] } } | Measure-Object -Average -Maximum -Minimum
  $late = @($ev | ? { $_ -like 'skip:late*' }).Count; $skipOther = ($ev | ? { $_ -like 'skip:*' -and $_ -notlike 'skip:late*' } | % { ($_ -split '[:/]')[1] } | Group-Object | % { "$($_.Name) $($_.Count)" }) -join ', '
  $unk = @($ev | ? { $_ -like 'decision:UnknownField*' }).Count
  function Cnt($list, $pat) { @($list | ? { $_ -like $pat }).Count }
  $all = @(Get-Content (Join-Path $Dir "diag-$Tag-$a.jsonl") -Encoding UTF8 | ? { $_.Trim() } | % { try { $_ | ConvertFrom-Json } catch { } })
  $pa = @($all | ? { $_.ev -eq 'probe' }); $fo = @($all | ? { $_.ev -eq 'focus' })
  $st = @($all | ? { $_.ev -eq 'stats' }) | Select-Object -Last 1
  $diagRows += [pscustomobject]@{ app=$Names[$a]; corrected=$corr; corr_by=$corrBy; skipped=$skipd; fix="$($fix.Count) (не подтверждена раскладка: $fixBad); мс: {0:n0}–{1:n0}, среднее {2:n0}" -f $fixMs.Minimum, $fixMs.Maximum, $fixMs.Average
    probe_msg="plain $(Cnt $ev 'probe:plain*'), password $(Cnt $ev 'probe:password*'), unknown $(Cnt $ev 'probe:unknown*'), stale $(Cnt $ev 'probe:stale*'), retry $(Cnt $ev 'probe:retry*')"
    probe_all="plain $(@($pa | ? note -eq 'plain').Count), password $(@($pa | ? note -eq 'password').Count), unknown $(@($pa | ? note -eq 'unknown').Count), stale $(@($pa | ? note -eq 'stale').Count), retry $(@($pa | ? note -eq 'retry').Count)"
    focus_msg=(($ev | ? { $_ -like 'focus:*' } | % { ($_ -split '[:/]')[1] } | Group-Object | % { "$($_.Name) $($_.Count)" }) -join ', ')
    unknown_field=$unk; late=$late; skip_other=$skipOther
    stats=$(if ($st) { "hook_calls $($st.hook_calls), hook_max_us $($st.hook_max_us), hook_over_1ms $($st.hook_over_1ms), hold_trips $($st.hold_trips), overflows $($st.overflows), hook_reinstalls $($st.hook_reinstalls), inspector_respawns $($st.inspector_respawns)" }) }
} }
'### Итог по программам'; ''
'| Программа | Сообщений | Совпало с задуманным | Совпало с симулятором | Симулятор верно, программа нет | Та же ошибка, что в симуляторе | Ошиблись оба, по-разному | В программе верно, в симуляторе нет | Сбой установки начальной раскладки |'
'|---|---|---|---|---|---|---|---|---|'; $rows; ''
'### По наборам'; ''; '| Программа | Набор | Сообщений | Совпало с задуманным | Совпало с симулятором | Средняя пауза между клавишами, мс |'; '|---|---|---|---|---|---|'; $gaps; ''
'### Несовпадения с задуманным по видам'; ''; '| Программа | Виды (сообщений) |'; '|---|---|'; $kindRows; ''
'### Журнал диагностики'; ''
'| Программа | Слов исправлено (решений Corrected*) | По причинам | Пропущено по причинам | Перенаборов fix | UnknownField | skip late (устаревший список клавиш) | Другие skip |'
'|---|---|---|---|---|---|---|---|'
$diagRows | % { "| $($_.app) | $($_.corrected) | $($_.corr_by) | $($_.skipped) | $($_.fix) | $($_.unknown_field) | $($_.late) | $($_.skip_other) |" }; ''
'| Программа | probe во время сообщений | probe за весь прогон (со сменой фокуса стенда) | focus во время сообщений | Счётчики перехвата (последняя запись stats) |'; '|---|---|---|---|---|'
$diagRows | % { "| $($_.app) | $($_.probe_msg) | $($_.probe_all) | $($_.focus_msg) | $($_.stats) |" }; ''
'### Симулятор исправил, а в программе не получилось'; ''; '| Программа | Сообщение | Задумано (и в симуляторе) | В поле | Вид | Журнал во время сообщения |'; '|---|---|---|---|---|---|'; $simGap; ''
'### Остальные расхождения (симулятор сам не дал задуманного текста)'; ''; '| Программа | Сообщение | Задумано | Симулятор | В поле | Вид |'; '|---|---|---|---|---|---|'; $other
