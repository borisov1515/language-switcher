# S1: смена раскладки чужого окна. Для каждого приложения и способа (post/postfocus) и цели RU/UK/EN:
# ls-spike switch -> "s" с клавиатуры Hyper-V -> какая буква появилась. Результат: spikes/results/s1.jsonl
param([string[]]$Apps = @('notepad','edge','run'), [string[]]$Methods = @('post','postfocus'))
. "$PSScriptRoot\m2-lib.ps1"
$out = Join-Path $Repo 'spikes\results\s1.jsonl'
$targets = @(@('RU','04190419','ы'), @('UK','04220422','і'), @('EN','04090409','s'))

function Parse-Title($t, $f) { if ($t -match "$f=(`"(?:[^`"\\]|\\.)*`")") { $Matches[1] | ConvertFrom-Json } else { $null } }
$AppDefs = @{
  notepad = @{ title='n1.txt'; field='Notepad, поле RichEditD2DPT (WinUI)'
    reset = { Key-Ctrl 'a'; Start-Sleep -Milliseconds 100; Key-Backspace; Start-Sleep -Milliseconds 200 }
    read  = { Key-Ctrl 's'; Start-Sleep -Milliseconds 900; ((Guest { Get-Content C:\ls\n1.txt -Raw -Encoding UTF8 }) -join '').TrimEnd("`r","`n"); } ; verifier='файл n1.txt после Ctrl+S' }
  edge = @{ title='ls-spike fields'; field='Edge, textarea #a'
    reset = { Key-Ctrl 'a'; Start-Sleep -Milliseconds 100; Key-Backspace; Start-Sleep -Milliseconds 300 }
    read  = { Parse-Title (SpikeJ 'fg').title 'a' }; verifier='заголовок окна (a=...)' }
  run = @{ title='Run'; field='Диалог «Выполнить», Edit в ComboBox'
    reset = { Key-Ctrl 'a'; Start-Sleep -Milliseconds 100; Key-Backspace; Start-Sleep -Milliseconds 200 }
    read  = { (SpikeJ 'read').text }; verifier='ls-spike read (UIA Value)' }
}
foreach ($an in $Apps) {
  $a = $AppDefs[$an]
  foreach ($m in $Methods) {
    # старт с EN (не записывается)
    foreach ($tg in $targets) {
      $act = SpikeJ "activate $($a.title)"
      if (-not $act.ok) { throw "окно '$($a.title)' не найдено" }
      & $a.reset
      $sw = SpikeJ "switch $m $($tg[1])"
      Start-Sleep -Milliseconds 250
      Type-Keys 's'
      Start-Sleep -Milliseconds 400
      $got = & $a.read
      $rec = [ordered]@{ app=$an; field=$a.field; focus_class=$sw.focus_class; method=$m; target=$tg[0]; before=$sw.before; after=$sw.after; api_ok=$sw.ok; ms=$sw.ms
        expected=$tg[2]; observed=$got; letter_ok=($got -ceq $tg[2]); noop=($sw.before -eq $sw.requested); input='Hyper-V Msvm_Keyboard'; verified_by=$a.verifier }
      ($rec | ConvertTo-Json -Compress) | Add-Content $out -Encoding UTF8
      $rec | ConvertTo-Json -Compress
    }
    # вернуть EN между способами
    $null = SpikeJ "activate $($a.title)"; $null = SpikeJ 'switch postfocus 04090409'
  }
}

