# Гостевая часть A1 (запускается в интерактивной сессии ВМ): по слову за вызов ls-spike, каждый раз со старта EN.
# Mode: uni (inject 0 "<рус> " <pace>) | scan (injectscan postfocus 04190419 "<US> " <pace>)
param([string]$Mode, [int]$Pace, [string]$OutFile)
$exe = 'C:\ls\ls-spike.exe'
$items = @(
 @('ghbdtn','привет'),@('cgfcb,j','спасибо'),@('hf,jnf','работа'),@('[jhjij','хорошо'),@('ctujlyz','сегодня'),
 @(';bpym','жизнь'),@("'nj",'это'),@('k.,jdm','любовь'),@(',elen','будут'),@('j,]zdktybt','объявление'),
 @('gjyznyj','понятно'),@('pfdnhf','завтра'),@('vfibyf','машина'),@('ntktajy','телефон'),@('rjvgm.nth','компьютер'),
 @('djghjc','вопрос'),@('jndtn','ответ'),@('crf;b','скажи'),@('xnj','что'),@('ult','где'),
 @('ghbdtn vbh rfr ltkf ctujlyz [jhjij','привет мир как дела сегодня хорошо'))
$res = New-Object System.Collections.ArrayList
foreach ($w in $items) {
  $null = & $exe switch postfocus 04090409
  $sw = [Diagnostics.Stopwatch]::StartNew()
  if ($Mode -eq 'uni') { $r = & $exe inject 0 ("$($w[1]) ") $Pace } else { $r = & $exe injectscan postfocus 04190419 ("$($w[0]) ") $Pace }
  $ms = $sw.ElapsedMilliseconds
  $tot = if ("$r" -match '"total_ms":(\d+)') { [int]$Matches[1] } else { -1 }
  [void]$res.Add([pscustomobject]@{ us = $w[0]; ru = $w[1]; wall_ms = $ms; inproc_ms = $tot })
  Start-Sleep -Milliseconds 400   # дать приложению разобрать очередь ввода до следующей смены раскладки (первый прогон без этого был испорчен нашим же switch)
}
$res | ConvertTo-Json -Compress | Set-Content $OutFile -Encoding UTF8

