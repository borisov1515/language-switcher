# Показ программы целиком в ВМ LS-Test: то, что увидит человек, который скачал установщик.
# Владелец 15 декабря: «доведи эту версию до ума, чтобы все работало, хотя бы в демо режиме, полноценно».
# ЧЕРНОВИК: написан без запуска (в среде автора нет PowerShell с Hyper-V); первый прогон проверяет и сам стенд.
#
# Шаги (каждый пишет строки в spikes/results/demo-vm/<Tag>.jsonl и итог в <Tag>-summary.md):
#   1. install  — установщик из -Setup ставится в ВМ молча (/S), как у человека: в %LOCALAPPDATA%\Typoglot;
#                 проверяется программа, запись в «Установленных приложениях», ярлык в меню «Пуск».
#   2. words    — исправление слов (функция 1) установленной программой в Блокноте: m3-vm.ps1 -Parts app
#                 со сценариями a, u, c, d, e (привет, отмена клавишей Pause, hello, спасибо, быстрый набор двух слов).
#   3. windows  — язык окна до первой буквы (функция 2) установленной программой в Edge и Chrome:
#                 chat-vm.ps1 -App <установленная программа> с частями chats, windows, manual, memory, password.
#   4. uninstall — удалитель /S: программы, записи и ярлыка нет.
# Нажатия и щелчки только клавиатурой и мышью Hyper-V (для гостя это настоящий ввод); текст и раскладку
# стенды подтверждают независимо от программы (файл, заголовок окна, ls-spike fg). Снимков экрана нет.
#
#   demo-vm.ps1 -Setup <путь к установщику на хосте> | -CopyApp <typoglot.exe на хосте> [-Tag demo1] [-Reps 3] [-Steps install,words,windows,uninstall]
#               [-Browsers edge,chrome] [-Restore] [-Finish]
# -Restore: перед началом вернуть ВМ к снимку m3-pre; -Finish: после конца вернуть к m3-pre и выключить.
# Один прогон ВМ за раз: перед запуском договориться с другим потоком проекта.
# Переменные PowerShell не различают регистр: имя $tag совпало бы с $Tag, поэтому метка части — $sub.
param([string]$Setup = '',
  # Без установщика: эта программа с хоста копируется в ВМ (C:\ls\demo\typoglot.exe), шаги install и uninstall пропускаются.
  [string]$CopyApp = '', [string]$Tag = 'demo1', [int]$Reps = 3,
  [string[]]$Steps = @('install','words','windows','uninstall'), [string[]]$Browsers = @('edge','chrome'),
  [string]$Snapshot = 'm3-pre', [switch]$Restore, [switch]$Finish)
$ErrorActionPreference = 'Stop'
$Repo = (Resolve-Path "$PSScriptRoot\..\..").Path
$VmDir = Join-Path $Repo 'tools\vm'
. (Join-Path $VmDir 'common.ps1')
$Res = Join-Path $Repo 'spikes\results\demo-vm'
New-Item -ItemType Directory -Force $Res | Out-Null
$Out = Join-Path $Res "$Tag.jsonl"
$Utf8 = New-Object Text.UTF8Encoding($false)
$Commit = (& git -C $Repo rev-parse --short HEAD).Trim()
if (-not $Setup -and -not $CopyApp) { throw 'нужен -Setup (установщик) или -CopyApp (программа)' }
$SetupSha = if ($Setup) { (Get-FileHash -LiteralPath $Setup).Hash } else { 'без установщика, программа ' + (Get-FileHash -LiteralPath $CopyApp).Hash }
if (-not $Setup) { $Steps = @($Steps | Where-Object { $_ -notin 'install', 'uninstall' }) }
$results = [System.Collections.Generic.List[object]]::new()

function Guest([scriptblock]$sb, [object[]]$a = @()) { Invoke-Command -VMName $VmName -Credential (Get-GuestCredential) -ScriptBlock $sb -ArgumentList $a }
function Rec([string]$step, [string]$name, [bool]$ok, [string]$detail = '') {
  $o = [ordered]@{ step = $step; check = $name; ok = $ok; detail = $detail; commit = $Commit; setup_sha256 = $SetupSha
    input = 'Hyper-V Msvm_Keyboard / Msvm_SyntheticMouse'; confirmed = 'автоматически, стенд' }
  [IO.File]::AppendAllText($Out, (($o | ConvertTo-Json -Compress) + "`n"), $Utf8)
  $results.Add($o)
  Write-Host ("[{0}] {1}: {2} {3}" -f $(if ($ok) { 'ok  ' } else { 'FAIL' }), $step, $name, $detail)
}
# Итог дочернего стенда: сколько строк его файла прошло. Поля успеха у стендов разные, поэтому
# их называют здесь ($fields): строка прошла, если все названные поля true. $take отбирает строки,
# которые считаются (у стенда функции 2 — действительные попытки на основной паузе, как в его отчёте).
function Count-Ok([string]$file, [string[]]$fields, [scriptblock]$take = { $true }) {
  if (-not (Test-Path -LiteralPath $file)) { return @{ all = 0; ok = 0 } }
  $rows = @(Get-Content -LiteralPath $file -Encoding UTF8 | Where-Object { $_ } | ForEach-Object { $_ | ConvertFrom-Json } | Where-Object $take)
  $ok = @($rows | Where-Object { $r = $_; @($fields | Where-Object { $r.PSObject.Properties[$_] -and -not $r.$_ }).Count -eq 0 })
  @{ all = $rows.Count; ok = $ok.Count }
}

if ($Restore) { & "$VmDir\checkpoint.ps1" -Restore $Snapshot; Start-Sleep 20 }

# Где программа окажется у пользователя ВМ после установки.
$paths = Guest {
  $d = Join-Path $env:LOCALAPPDATA 'Typoglot'
  @{ dir = $d; exe = (Join-Path $d 'typoglot.exe'); link = (Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs\Typoglot.lnk') }
}
$AppExe = $paths.exe
if ($CopyApp) {
  $AppExe = 'C:\ls\demo\typoglot.exe'
  Guest { New-Item -ItemType Directory -Force 'C:\ls\demo' | Out-Null; Get-Process typoglot -EA SilentlyContinue | Stop-Process -Force }
  $s = New-PSSession -VMName $VmName -Credential (Get-GuestCredential)
  try { Copy-Item -ToSession $s -LiteralPath $CopyApp -Destination $AppExe -Force } finally { Remove-PSSession $s }
  Rec 'copy' 'программа скопирована в ВМ' $true "$CopyApp -> $AppExe"
}

if ('install' -in $Steps) {
  Guest { Get-Process typoglot, ls-agent -EA SilentlyContinue | Stop-Process -Force }
  $s = New-PSSession -VMName $VmName -Credential (Get-GuestCredential)
  try { Copy-Item -ToSession $s -LiteralPath $Setup -Destination 'C:\ls\typoglot-setup.exe' -Force } finally { Remove-PSSession $s }
  $code = Guest { (Start-Process -FilePath 'C:\ls\typoglot-setup.exe' -ArgumentList '/S' -Wait -PassThru).ExitCode }
  Rec 'install' 'установщик завершился без ошибки' ($code -eq 0) "код $code"
  $st = Guest { param($p)
    $key = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Typoglot'
    @{ exe = (Test-Path $p.exe); key = (Test-Path $key); link = (Test-Path $p.link)
       version = $(if (Test-Path $key) { (Get-ItemProperty $key).DisplayVersion } else { '' })
       sha = $(if (Test-Path $p.exe) { (Get-FileHash $p.exe).Hash } else { '' }) } } @($paths)
  Rec 'install' 'программа на месте' $st.exe $AppExe
  Rec 'install' 'запись в «Установленных приложениях»' $st.key "версия $($st.version)"
  Rec 'install' 'ярлык в меню «Пуск»' $st.link
  Write-Host "   typoglot.exe sha256 $($st.sha)"
  # Установщик может сам запустить программу: стенды ниже запускают её сами.
  Guest { Get-Process typoglot -EA SilentlyContinue | Stop-Process -Force }
}

if ('words' -in $Steps) {
  $sub = "$Tag-words"
  & (Join-Path $PSScriptRoot 'm3-vm.ps1') -Parts app -AppExe $AppExe -AppScen a,u,c,d,e -NoShots -Reps $Reps -Tag $sub -Out "$sub.jsonl"
  $c = Count-Ok (Join-Path $Repo "spikes\results\m3-vm\$sub.jsonl") @('text_ok', 'layout_ok')
  Rec 'words' 'исправление слов в Блокноте: текст и раскладка верны' ($c.all -gt 0 -and $c.ok -eq $c.all) "$($c.ok) из $($c.all)"
}

if ('windows' -in $Steps) {
  $sub = "$Tag-windows"
  & (Join-Path $PSScriptRoot 'chat-vm.ps1') -App $AppExe -Parts chats,windows,manual,memory,password -Browsers $Browsers -Reps $Reps -Tag $sub
  foreach ($part in 'chats', 'windows', 'manual', 'memory', 'password') {
    $c = Count-Ok (Join-Path $Repo "spikes\results\chat-vm\$sub-$part.jsonl") @('ok') {
      $_.valid -and -not $_.skipped -and -not ($_.PSObject.Properties['pause_ms'] -and $_.PSObject.Properties['cold'] -and $_.part -eq 'chats' -and -not $_.cold -and [int]$_.pause_ms -ne 400) }
    Rec 'windows' "язык окна, часть $part" ($c.all -gt 0 -and $c.ok -eq $c.all) "$($c.ok) из $($c.all)"
  }
}

if ('uninstall' -in $Steps) {
  Guest { Get-Process typoglot -EA SilentlyContinue | Stop-Process -Force }
  $code = Guest { param($p) (Start-Process -FilePath (Join-Path $p.dir 'uninstall.exe') -ArgumentList '/S' -Wait -PassThru).ExitCode } @($paths)
  $gone = Guest { param($p)
    $key = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Typoglot'
    foreach ($i in 1..30) { if (-not (Test-Path $p.exe) -and -not (Test-Path $key)) { break }; Start-Sleep 1 }
    @{ exe = (Test-Path $p.exe); key = (Test-Path $key); link = (Test-Path $p.link) } } @($paths)
  Rec 'uninstall' 'удалитель завершился без ошибки' ($code -eq 0) "код $code"
  Rec 'uninstall' 'программы, записи и ярлыка нет' (-not $gone.exe -and -not $gone.key -and -not $gone.link)
}

if ($Finish) { & "$VmDir\checkpoint.ps1" -Restore $Snapshot; Stop-VM -Name $VmName -TurnOff -Force }

$bad = @($results | Where-Object { -not $_.ok })
$lines = @("# Показ программы в ВМ: $Tag", '', "Сборка: коммит $Commit, установщик sha256 $SetupSha. Ввод: клавиатура и мышь Hyper-V. Подтверждено автоматически стендом.", '',
  '| Шаг | Проверка | Итог | Подробности |', '|---|---|---|---|')
$lines += $results | ForEach-Object { "| $($_.step) | $($_.check) | $(if ($_.ok) { 'да' } else { '**нет**' }) | $($_.detail) |" }
$lines += '', "Проверок: $($results.Count), не прошло: $($bad.Count)"
[IO.File]::WriteAllText((Join-Path $Res "$Tag-summary.md"), ($lines -join "`n") + "`n", $Utf8)
Write-Host "Проверок: $($results.Count), не прошло: $($bad.Count)"
