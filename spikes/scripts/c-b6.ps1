# Раунд 3, B6 / С7: распознавание текста с экрана (Windows.Media.Ocr через WinRT, сценарий c-ocr.ps1 в ВМ; Rust не используется).
# Части: list | chat | vscode | telegram.  Сеть ВМ выключена. Снимки окон — только в памяти ВМ; на диск (кроме спец. снимков стенда shots/) не пишутся.
param([string[]]$Parts = @('list','chat','vscode','telegram'), [string]$Out = 'c-b6.jsonl', [string]$VsCrop = '.07,.10,.91,.50')
. "$PSScriptRoot\c-lib.ps1"
$ocrOut = 'C:\ls\ocr-last.json'
$Texts = @{
  en = "Hi! Are we still meeting tomorrow at the office?`nYes, I will bring the documents and the laptop with me.`nGreat, see you around ten then."
  ru = "Привет! Завтра встречаемся в офисе, как договаривались?`nДа, я принесу документы и ноутбук, обсудим всё подробно.`nОтлично, тогда увидимся около десяти."
  uk = "Привіт! Завтра зустрічаємося в офісі, як домовлялися?`nТак, я принесу документи й ноутбук, обговоримо все докладніше.`nЧудово, тоді побачимося близько десятої."
}
$VsTexts = @{
  ru = $Texts.ru + "`nСпасибо за помощь, всё получилось.`nЖдём вас в субботу, будет много интересного.`nОбъём, ёлка, этот, цыплёнок, подъезд, съезд, шесть."
  uk = $Texts.uk + "`nДякуємо за допомогу, все вийшло.`nЧекаємо вас у суботу, буде багато цікавого.`nЇжак, єнот, ґанок, ґрунт, їжа, київ, джерело."
}
function Setup-Ocr {
  $null = & "$VmDir\guest.ps1" -CopyFrom (Join-Path $PSScriptRoot 'c-ocr.ps1') -CopyTo C:\ls\ocr\
  $tx = $Texts; $vs = $VsTexts
  Guest { $a = $using:tx; $b = $using:vs; $e = New-Object Text.UTF8Encoding($false)
          foreach ($k in $a.Keys) { [IO.File]::WriteAllText("C:\ls\ocr\exp-chat-$k.txt", $a[$k], $e) }
          foreach ($k in $b.Keys) { [IO.File]::WriteAllText("C:\ls\ocr\exp-vs-$k.txt", $b[$k], $e); [IO.File]::WriteAllText("C:\ls\ocr\vs-$k.txt", $b[$k], $e) } }
}
function Run-Ocr($name, $cropFrac, $expected, [string]$langs = 'ru,en,uk,profile', [switch]$ListOnly) {
  Guest { Remove-Item 'C:\ls\ocr-last.json' -EA SilentlyContinue }
  $a = "-NoProfile -ExecutionPolicy Bypass -File C:\ls\ocr\c-ocr.ps1 -Name $name -Langs $langs -Reps 3"
  if ($cropFrac) { $a += " -CropFrac $cropFrac" }; if ($expected) { $a += " -Expected $expected" }; if ($ListOnly) { $a += ' -ListOnly' }
  $o = & "$VmDir\guest-ui.ps1" -Exe powershell.exe -Arguments $a -Wait -TimeoutSec 120
  $j = (Guest { if (Test-Path 'C:\ls\ocr-last.json') { Get-Content 'C:\ls\ocr-last.json' -Raw -Encoding UTF8 } }) -join "`n"
  if (-not $j) { Add-Rec $Out ([ordered]@{ step='C7'; name=$name; error='нет результата'; console=$o; valid=$false }); return $null }
  $r = $j | ConvertFrom-Json
  $rec = [ordered]@{ step='C7'; name=$name; crop_frac=$cropFrac; result=$r; verified_by='WinRT OcrEngine (c-ocr.ps1) + сверка с известным текстом'; ocr_run_from='powershell.exe в интерактивной сессии ВМ (guest-ui.ps1)' }
  Add-Rec $Out $rec
  $r
}
function Summ($r) { if (-not $r) { return }; foreach ($e in $r.engines) { if ($e.created) { "{0} | {1} | ms1={2} med={3} | recall={4} | guess={5} | lat={6} cyr={7} ruOnly={8} ukOnly={9} | {10}" -f $r.name,$e.lang,$e.ms_first,$e.ms_median,$e.word_recall.recall,$e.features.language_guess,$e.features.latin_letters,$e.features.cyrillic_letters,$e.features.ru_only_letters,$e.features.uk_only_letters,(($e.lines | select -First 3) -join ' / ') } else { "{0} | {1} | распознаватель НЕ создан ({2})" -f $r.name,$e.lang,$e.error } } }

Setup-Ocr
if ($Parts -contains 'list') { $r = Run-Ocr 'list' '' '' -ListOnly; "доступные языки: " + ($r.available_recognizer_languages -join ',') }
if ($Parts -contains 'chat') {
  foreach ($l in 'en','ru','uk') {
    Start-Browser 'chrome' @("file:///C:/ls/pages/chat.html?lang=$l"); $null = SpikeJ 'activate Chrome'; Start-Sleep 1
    Summ (Run-Ocr "chat-$l-messages" '.25,.17,.70,.22' "C:\ls\ocr\exp-chat-$l.txt")
    Summ (Run-Ocr "chat-$l-window" '' "C:\ls\ocr\exp-chat-$l.txt")
  }
  Stop-Procs @('chrome')
}
if ($Parts -contains 'vscode') {
  Guest { New-Item -ItemType Directory -Force 'C:\ls\vsc-ud\User' | Out-Null; [IO.File]::WriteAllText('C:\ls\vsc-ud\User\settings.json', '{"telemetry.telemetryLevel":"off","workbench.startupEditor":"none","update.mode":"none","extensions.autoUpdate":false,"extensions.autoCheckUpdates":false,"workbench.enableExperiments":false,"security.workspace.trust.enabled":false,"files.encoding":"utf8"}', (New-Object Text.UTF8Encoding($false))) }
  foreach ($l in 'ru','uk') {
    Stop-Procs @('Code'); Start-Sleep 2
    & "$VmDir\guest-ui.ps1" -Exe 'C:\ls\apps\vscode\Code.exe' -Arguments "--user-data-dir=C:\ls\vsc-ud --extensions-dir=C:\ls\vsc-ext --disable-extensions --skip-welcome C:\ls\ocr\vs-$l.txt"; Start-Sleep 14
    $null = SpikeJ 'activate Visual Studio Code'; Start-Sleep 1; Shot "c-b6-vscode-$l"
    "vscode fg: " + ((SpikeJ 'fg') | ConvertTo-Json -Compress)
    Summ (Run-Ocr "vscode-$l-editor" $VsCrop "C:\ls\ocr\exp-vs-$l.txt")
    Summ (Run-Ocr "vscode-$l-window" '' "C:\ls\ocr\exp-vs-$l.txt")
  }
  Stop-Procs @('Code')
}
if ($Parts -contains 'telegram') {
  Stop-Procs @('Telegram'); Start-Sleep 1
  & "$VmDir\guest-ui.ps1" -Exe 'C:\ls\apps\tg\Telegram\Telegram.exe'; Start-Sleep 12
  $null = SpikeJ 'activate Telegram'; Start-Sleep 1; Shot 'c-b6-telegram'
  "telegram fg: " + ((SpikeJ 'fg') | ConvertTo-Json -Compress)
  Summ (Run-Ocr 'telegram-login-window' '' '' 'ru,en,profile')
  Stop-Procs @('Telegram')
}
