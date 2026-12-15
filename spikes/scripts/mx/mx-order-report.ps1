# Сводка опытов mx-order.ps1 (15 декабря): по записям ord-results.jsonl, журналам mxw (w-*.txt) и журналам программы
# (diag-ord-*.jsonl). Пишет order-summary.md рядом с данными. Только коды, числа и время.
param([string]$Dir = (Join-Path $PSScriptRoot '..\..\results\chat-vm\mx-writer-order'))
$Dir = (Resolve-Path $Dir).Path
$rows = @(Get-Content (Join-Path $Dir 'ord-results.jsonl') | ? { $_ } | % { $_ | ConvertFrom-Json })
$out = New-Object Collections.Generic.List[string]
$out.Add('# Writer и порядок запуска: сводка опытов'); $out.Add('')
$out.Add('| Опыт | Программа | Вызов | До щелчка: элементов, документ, фокус | После щелчка: элементов, документ, абзацев, фокус |'); $out.Add('|---|---|---|---|---|')
foreach ($r in $rows) {
  $b = [regex]::Match([string]$r.before_click, 'all=(\d+) .*?documents_50030=(\d+) paragraphs_50025=(\d+) focus_type=(-?\d+)')
  $bs = if ($b.Success) { "$($b.Groups[1].Value), $($b.Groups[2].Value), $($b.Groups[4].Value)" } else { '—' }
  $st = [regex]::Match(($r.settings | Out-String), 'chat_language=\w+ paused=\w+').Value; $run = if ($r.PSObject.Properties['before_click']) { '' } else { ' (пробный прогон)' }; $wa = if ($r.writer_args -notlike '*nologo*') { ', с заставкой' } else { '' }; $dl = if ($r.PSObject.Properties['delay_ms'] -and $r.delay_ms) { " через $($r.delay_ms) мс" } else { '' }
  $out.Add("| $($r.trial)$run | $($r.program)$(if ($r.mode -in 'b','c') { " ($st)" })$wa | $($r.call)$dl | $bs | $($r.all), $($r.documents), $($r.paragraphs), $($r.focus_type) |")
}
$out.Add(''); $out.Add('## Что программа делала в первые секунды после выхода окна Writer вперёд'); $out.Add('')
foreach ($r in $rows | ? { $_.program -ne 'none' }) {
  $w = Join-Path $Dir "w-$($r.trial).txt"; $d = Join-Path $Dir "diag-ord-$($r.trial).jsonl"
  if (-not (Test-Path $d)) { continue }
  $fgT = 0; if (Test-Path $w) { $m = [regex]::Match((Get-Content $w -Raw), 't=(\d+) (new foreground window|foreground) hwnd=\d+ class=\[SALFRAME\]'); if ($m.Success) { $fgT = [long]$m.Groups[1].Value } }
  $out.Add("### $($r.trial): окно SALFRAME вперёд в t=$fgT"); $out.Add('```')
  foreach ($l in Get-Content $d) { $j = $l | ConvertFrom-Json; if (-not $j.t) { continue }; $dt = [long]$j.t - $fgT
    if ($fgT -and ($dt -lt -200 -or $dt -gt 5000) -and $r.mode -ne 'e') { continue }
    if ($r.mode -eq 'e' -and $j.app -ne 'soffice.bin') { continue }
    $s = "+$dt ms ev=$($j.ev) app=$($j.app)"; if ($j.ev -eq 'context') { $s += " why=$($j.why) cause=$($j.cause) status=$($j.status) kind=$($j.kind) trace=$($j.trace) nodes=$($j.nodes) ms=$($j.ms) wait_ms=$($j.wait_ms)" } else { $s += " reason=$($j.reason) ms=$($j.ms) ok=$($j.ok)" }
    $out.Add($s) }
  $out.Add('```')
}
[IO.File]::WriteAllLines((Join-Path $Dir 'order-summary.md'), $out, (New-Object Text.UTF8Encoding($false)))
$out
