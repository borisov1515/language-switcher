# S2-диагностика: Unicode-пакеты SendInput в Notepad (ls-spike inject <n> <текст> <pace_ms>), без хука агента.
. "$PSScriptRoot\m2-lib.ps1"
$out = Join-Path $Repo 'spikes\results\s2-diag-inject.jsonl'
$s = 'Привет мир как дела сегодня хорошо'
function NP-Read { Key-Ctrl 's'; Start-Sleep -Milliseconds 900; ((Guest { Get-Content C:\ls\n1.txt -Raw -Encoding UTF8 }) -join '').TrimEnd("`r","`n") }
foreach ($pace in 0,1,3,10,30) { foreach ($i in 1..4) {
  $null = SpikeJ 'activate n1'; Key-Ctrl 'a'; Key-Backspace; Start-Sleep -Milliseconds 300
  $null = & "$VmDir\guest-ui.ps1" -Exe C:\ls\ls-spike.exe -Arguments "inject 0 `"$s`" $pace" -Wait; Start-Sleep -Milliseconds 700
  $got = NP-Read
  $r = [ordered]@{ app='Notepad (Windows 11)'; field='RichEditD2DPT'; pace_ms=$pace; rep=$i; text=$s; observed=$got; ok=($got -ceq $s); input='SendInput KEYEVENTF_UNICODE (ls-spike inject)'; verified_by='файл n1.txt после Ctrl+S' }
  ($r | ConvertTo-Json -Compress) | Add-Content $out -Encoding UTF8
  "pace={0} rep={1} ok={2} [{3}]" -f $pace,$i,$r.ok,$got
} }
