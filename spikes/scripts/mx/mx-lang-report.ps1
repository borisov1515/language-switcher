# Сводка проверки языка в LibreOffice Writer (mx-order.ps1 -LangCheck): по строкам ord-results.jsonl с полем lang.
# Пишет lang-summary.md рядом с ord-results.jsonl. -Prefix: только опыты с этой приставкой (например a4-).
param([string]$Dir = (Join-Path $PSScriptRoot '..\..\results\chat-vm\mx-writer-order'), [string]$Prefix = '')
$rows = @(Get-Content (Join-Path $Dir 'ord-results.jsonl') -Encoding UTF8 | ? { $_ } | % { $_ | ConvertFrom-Json } | ? { $_.lang -and $_.trial -like "$Prefix*" })
function C($b) { (@($b) | % { "$($_.cause)/$($_.why)/$($_.src)/$($_.lang)/k$($_.kind)/t$($_.trace)$(if ($_.paragraph) { ' PARAGRAPH' })/$($_.ms) мс" }) -join '; ' }
$md = @("### Writer: язык после щелчка и после Alt+Tab из Блокнота ($($rows.Count) опытов)", '',
  '| Опыт | Документ | Запуск Writer | Элементов / фокус после щелчка | Щелчок: раскладка до → через 1 с | context после щелчка | Alt+Tab: раскладка до → через 1 с | context после Alt+Tab |',
  '|---|---|---|---|---|---|---|---|')
foreach ($r in $rows) {
  $l = $r.lang
  $md += "| $($r.trial) | $($l.doc) | $($r.writer_args) | $($r.all) / $($r.focus_type) | $($l.click_before) → **$($l.click_after_1s)** $(if ($l.click_ok) { 'верно' } else { 'НЕВЕРНО' }) | $(C $l.click_ctx) | $($l.alttab_before) → **$($l.alttab_after_1s)** $(if ($l.alttab_ok) { 'верно' } elseif (-not $l.alttab_title_ok) { 'окно не Writer' } else { 'НЕВЕРНО' }) | $(C $l.alttab_ctx) |"
}
$okc = @($rows | ? { $_.lang.click_ok }).Count; $oka = @($rows | ? { $_.lang.alttab_ok }).Count
$md += ''; $md += "Итог: после щелчка верная раскладка в $okc из $($rows.Count), после Alt+Tab в $oka из $($rows.Count)."
$md += 'Раскладка — по переднему окну (ls-spike fg, независимо от программы); context — строки журнала программы (--diag-log) между действием и замером; бит PARAGRAPH = 1<<30 (абзац Writer прочитан через LegacyIAccessible).'
[IO.File]::WriteAllText((Join-Path $Dir 'lang-summary.md'), ($md -join "`n") + "`n", (New-Object Text.UTF8Encoding($true)))
$md -join "`n"
