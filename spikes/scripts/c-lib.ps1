# Раунд 3 (опыты C6 и C3): общие функции. Подключение: . "$PSScriptRoot\c-lib.ps1"
# Всё исполняется в ВМ LS-Test; нажатия — только клавиатура Hyper-V (Msvm_Keyboard); программы запускает guest-ui.ps1.
$env:LS_VM_ROOT = 'C:\Projects\Language Switcher\vm-data'
. "$PSScriptRoot\m2-lib.ps1"
$EN='04090409'; $RU='04190419'; $UK='04220422'
$Chrome = 'C:\Program Files\Google\Chrome\Application\chrome.exe'
$Edge   = 'C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe'
$SeedUrl = 'http://ghbdtnabc.localhost:8099/'
$FieldsUrl = 'file:///C:/ls/pages/fields.html'
$FieldsPwUrl = 'file:///C:/ls/pages/fields-pw.html'
$ResDir = Join-Path $Repo 'spikes\results'
$LogDir = Join-Path $ResDir 'vm-logs\round3'
New-Item -ItemType Directory -Force $LogDir | Out-Null
# Сборка: коммит исходников ls-spike и SHA-256 exe, скопированного в ВМ (проверяется в ВМ при старте каждого скрипта)
$BuildCommit = (& git -C $Repo log -1 --format=%h -- spikes/ls-spike).Trim()
$BuildSha = ((Guest { (Get-FileHash C:\ls\ls-spike.exe).Hash }) | Select-Object -First 1)
$Versions = @{ chrome='Chrome 158.0.8127.108'; edge='Edge 152.0.4191.66'; notepad='Notepad 11.2605.34.0 (RichEditD2DPT)' }
function Add-Rec([string]$file, $o) { $o['build'] = "ls-spike $BuildCommit, exe sha256 $($BuildSha.Substring(0,12))"; $o['input'] = 'Hyper-V Msvm_Keyboard'; ($o | ConvertTo-Json -Compress -Depth 8) | Add-Content (Join-Path $ResDir $file) -Encoding UTF8 }

# --- клавиши
function Key-Delete { Send-Scan ([byte[]](0xE0,0x53,0xE0,0xD3)) }
function Key-Left   { Send-Scan ([byte[]](0xE0,0x4B,0xE0,0xCB)) }
function Key-ShiftLeft([int]$n=1) { foreach ($i in 1..$n) { Send-Scan ([byte[]](0x2A,0xE0,0x4B,0xE0,0xCB,0xAA)) } }
function Key-F5 { Send-Scan ([byte[]](0x3F,0xBF)) }
function Key-Win { Send-Scan ([byte[]](0xE0,0x5B,0xE0,0xDB)) }
function Key-CtrlL { Send-Scan ([byte[]](0x1D,0x26,0xA6,0x9D)) }
function Key-CtrlE { Send-Scan ([byte[]](0x1D,0x12,0x92,0x9D)) }
function Key-Ctrl2 { Send-Scan ([byte[]](0x1D,0x03,0x83,0x9D)) }
function Key-Alt4  { Send-Scan ([byte[]](0x38,0x3E,0xBE,0xB8)) }
function Omni-Reset { Key-CtrlL; Start-Sleep -Milliseconds 400; Key-Ctrl 'a'; Start-Sleep -Milliseconds 150; Key-Backspace; Start-Sleep -Milliseconds 500 }

# --- программы в ВМ
function Stop-Procs([string[]]$names) { Guest { foreach ($n in $using:names) { Get-Process $n -EA SilentlyContinue | Stop-Process -Force } } }
function Start-Browser([string]$which, [string[]]$urls) {
  $exe = if ($which -eq 'edge') { $Edge } else { $Chrome }
  $prof = if ($which -eq 'edge') { 'C:\ls\edge-prof' } else { 'C:\ls\chrome-prof' }
  Stop-Procs @('chrome','msedge'); Start-Sleep 2
  & "$VmDir\guest-ui.ps1" -Exe $exe -Arguments ("--user-data-dir=$prof --no-first-run --no-default-browser-check " + ($urls -join ' '))
  Start-Sleep 8
}
function Win-Title($which) { if ($which -eq 'edge') { 'Edge' } else { 'Chrome' } }
function Parse-Title($t, $f) { if ($t -match "$f=(`"(?:[^`"\\]|\\.)*`")") { $Matches[1] | ConvertFrom-Json } else { $null } }

# --- агент ls-spike: agent postfocus <log> 3 scan <guard>
$script:AgLog = $null; $script:AgPos = 0; $script:AgTag = $null
function Stop-Agent { if ($script:AgTag) { Save-AgentLog }; Guest { Get-Process ls-spike -EA SilentlyContinue | Stop-Process -Force }; $script:AgTag = $null }
function Start-Agent([string]$tag, [string]$guard = 'none', [int]$pace = 3) {
  Stop-Agent; Start-Sleep -Milliseconds 500
  $script:AgLog = "C:\ls\c-$tag.log"; $script:AgTag = $tag; $script:AgPos = 0
  $lp = $script:AgLog
  Guest { Remove-Item $using:lp -EA SilentlyContinue }
  & "$VmDir\guest-ui.ps1" -Exe C:\ls\ls-spike.exe -Arguments "agent postfocus $lp $pace scan $guard"
  Start-Sleep 4
  $null = Log-New   # строка start
}
function Log-New {
  $lp = $script:AgLog; if (-not $lp) { return @() }
  $all = @(Guest { if (Test-Path $using:lp) { Get-Content $using:lp -Encoding UTF8 } })
  $new = @($all | Select-Object -Skip $script:AgPos); $script:AgPos = $all.Count
  @($new | % { try { $_ | ConvertFrom-Json } catch { $_ } })
}
function Save-AgentLog {
  $lp = $script:AgLog; $tag = $script:AgTag
  $all = @(Guest { if (Test-Path $using:lp) { Get-Content $using:lp -Encoding UTF8 } })
  Set-Content (Join-Path $LogDir "agent-$tag.jsonl") $all -Encoding UTF8
}
function Log-Summary($lines) {
  # (исправлено после раунда C6/C3: внутри switch переменная $_ — это значение switch, поэтому поля читаем через $x)
  (@($lines) | % { $x = $_; if ($x -is [string]) { $x } else { switch ($x.event) { 'skip' { "skip($($x.reason),sel=$($x.selection_len))" } 'guard' { "guard(sel=$($x.selection_len),src=$($x.source),pre_delete=$($x.pre_delete))" } 'fix' { "fix($($x.typed)->$($x.fixed),$($x.total_ms)ms)" } 'undo' { "undo($($x.restored))" } default { "$($x.event)" } } } }) -join ' '
}
# --- Notepad
function Start-Notepad { Stop-Procs @('notepad'); Start-Sleep 1; & "$VmDir\guest-ui.ps1" -Exe notepad.exe -Arguments 'C:\ls\n1.txt'; Start-Sleep 4 }
function Notepad-Text { Key-Ctrl 's'; Start-Sleep -Milliseconds 900; ((Guest { Get-Content C:\ls\n1.txt -Raw -Encoding UTF8 }) -join '').TrimEnd("`r","`n") }
function Notepad-Reset { Key-Ctrl 'a'; Start-Sleep -Milliseconds 100; Key-Backspace; Start-Sleep -Milliseconds 300 }
