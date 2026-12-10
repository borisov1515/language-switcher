#!/usr/bin/env pwsh
# Цикл установщика (NFR-08, ADR-042): установка, выбор автозапуска, обновление поверх
# работающей программы, удаление с данными и без, установка в папку с кириллицей.
#
# Всё идёт в тихом режиме (/S), страницы мастера здесь не проверяются: их смотрят в ВМ.
# Скрипт ставит и удаляет программу в профиле текущего пользователя и стирает её настройки,
# поэтому запускается только на чистой машине (CI или тестовая ВМ) и сам отказывается работать,
# если Typoglot уже установлен или есть его настройки.
#
#   pwsh tools/installer/test-cycle.ps1 -BundleDir target/release/bundle/nsis
param(
    # Папка с двумя установщиками: обычным и пробным «новой версии» (см. upgrade-test.conf.json).
    [Parameter(Mandatory)][string]$BundleDir,
    [string]$UpgradeVersion = '999.0.0',
    # Куда записать итог в Markdown (в CI — $env:GITHUB_STEP_SUMMARY).
    [string]$Report
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

$product = 'Typoglot'
$publisher = 'Andrii Borysov'
$dataDir = Join-Path $env:LOCALAPPDATA $product
$installDir = $dataDir   # по умолчанию программа ставится туда же, где лежат настройки
$startLink = Join-Path $env:APPDATA "Microsoft\Windows\Start Menu\Programs\$product.lnk"
$desktopLink = Join-Path ([Environment]::GetFolderPath('Desktop')) "$product.lnk"
$uninstKey = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\$product"
$runKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
$approvedKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run'
$vendorKey = "HKCU:\Software\$publisher"
$webviewDir = Join-Path $env:LOCALAPPDATA 'com.typoglot.app'
# Коды выхода `typoglot.exe --autostart query` (crates/settings/src/autostart.rs).
$WANTED = 10; $NOT_WANTED = 11

$upgrade = Get-Item (Join-Path $BundleDir "${product}_${UpgradeVersion}_x64-setup.exe")
$installer = @(Get-ChildItem $BundleDir -Filter "${product}_*_x64-setup.exe" |
    Where-Object { $_.FullName -ne $upgrade.FullName })
if ($installer.Count -ne 1) { throw "В $BundleDir нужен ровно один обычный установщик, найдено: $($installer.Count)" }
$installer = $installer[0]
if ($installer.Name -notmatch "^${product}_(.+)_x64-setup\.exe$") { throw "Не разобрать версию: $($installer.Name)" }
$version = $Matches[1]

$results = [System.Collections.Generic.List[object]]::new()
$stage = ''
function Check([string]$name, [bool]$ok, [string]$detail = '') {
    $results.Add([pscustomobject]@{ Stage = $stage; Name = $name; Ok = $ok; Detail = $detail })
    $mark = if ($ok) { 'ok  ' } else { 'FAIL' }
    Write-Host ("[{0}] {1}: {2} {3}" -f $mark, $stage, $name, $detail)
}
function Stage([string]$name) { $script:stage = $name; Write-Host "== $name" }

function RegValue([string]$key, [string]$name) {
    if (-not (Test-Path -LiteralPath $key)) { return $null }
    (Get-Item -LiteralPath $key).GetValue($name)
}
function Run([string]$file, [string[]]$arguments) {
    $p = Start-Process -FilePath $file -ArgumentList $arguments -Wait -PassThru
    $p.ExitCode
}
function WaitUntil([scriptblock]$condition, [int]$seconds = 60) {
    $deadline = (Get-Date).AddSeconds($seconds)
    while ((Get-Date) -lt $deadline) {
        if (& $condition) { return $true }
        Start-Sleep -Milliseconds 500
    }
    [bool](& $condition)
}
function Uninstall([string]$dir, [string[]]$arguments) {
    # Удалитель копирует себя во временную папку и работает оттуда: ждём, пока исчезнут файлы.
    $code = Run (Join-Path $dir 'uninstall.exe') $arguments
    $gone = WaitUntil { -not (Test-Path -LiteralPath (Join-Path $dir 'typoglot.exe')) -and -not (Test-Path -LiteralPath $uninstKey) }
    Start-Sleep -Seconds 2
    Check 'удаление завершилось' ($code -eq 0 -and $gone) "код $code"
}
function LinkTarget([string]$link) {
    (New-Object -ComObject WScript.Shell).CreateShortcut($link).TargetPath
}
function AutostartOf([string]$exe) { '"{0}" --background' -f $exe }
# Сколько копий программы из этой папки работает.
function Running([string]$exe) {
    @(Get-Process -Name typoglot -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $exe }).Count
}
function SavedAutostart([string]$file) {
    if (-not (Test-Path -LiteralPath $file)) { return $null }
    (Get-Content -LiteralPath $file -Raw | ConvertFrom-Json).autostart
}

Stage 'чистая машина'
$dirty = @($installDir, $uninstKey, $webviewDir, $startLink) | Where-Object { Test-Path -LiteralPath $_ }
if ($dirty -or $null -ne (RegValue $runKey $product)) {
    throw "Typoglot уже установлен или остались его данные ($($dirty -join ', ')). Скрипт стирает настройки и работает только на чистой машине."
}
Check 'следов программы нет' $true

$exe = Join-Path $installDir 'typoglot.exe'
$settings = Join-Path $dataDir 'settings.json'

Stage "первая установка $version"
$code = Run $installer.FullName @('/S')
Check 'установщик завершился без ошибки' ($code -eq 0) "код $code"
foreach ($file in 'typoglot.exe', 'uninstall.exe', 'NOTICE.md') {
    Check "файл $file на месте" (Test-Path -LiteralPath (Join-Path $installDir $file))
}
Check 'ярлык в меню «Пуск» ведёт на программу' ((Test-Path -LiteralPath $startLink) -and (LinkTarget $startLink) -eq $exe)
Check 'ярлыка на рабочем столе нет' (-not (Test-Path -LiteralPath $desktopLink))
Check 'версия в «Установленных приложениях»' ((RegValue $uninstKey 'DisplayVersion') -eq $version) (RegValue $uninstKey 'DisplayVersion')
Check 'издатель в «Установленных приложениях»' ((RegValue $uninstKey 'Publisher') -eq $publisher) (RegValue $uninstKey 'Publisher')
Check 'автозапуск включён по умолчанию' ((RegValue $runKey $product) -eq (AutostartOf $exe)) (RegValue $runKey $product)
Check 'выбор записан в настройки' ((SavedAutostart $settings) -eq $true)
Check 'программа отвечает установщику «включён»' ((Run $exe @('--autostart', 'query')) -eq $WANTED)

Stage 'человек выключил автозапуск'
Check 'команда выполнена' ((Run $exe @('--autostart', 'off')) -eq 0)
Check 'записи автозапуска нет' ($null -eq (RegValue $runKey $product))
Check 'программа отвечает установщику «выключен»' ((Run $exe @('--autostart', 'query')) -eq $NOT_WANTED)

Stage "обновление до $UpgradeVersion поверх работающей программы"
Start-Process -FilePath $exe -ArgumentList '--background'
Check 'программа запущена' (WaitUntil { (Running $exe) -gt 0 } 20)
Start-Sleep -Seconds 3
$code = Run $upgrade.FullName @('/S')
Check 'установщик завершился без ошибки' ($code -eq 0) "код $code"
Check 'работавшая программа закрыта' ((Running $exe) -eq 0)
Check 'версия обновилась' ((RegValue $uninstKey 'DisplayVersion') -eq $UpgradeVersion) (RegValue $uninstKey 'DisplayVersion')
Check 'выключенный автозапуск остался выключенным' ($null -eq (RegValue $runKey $product) -and (SavedAutostart $settings) -eq $false)
Check 'ярлык в меню «Пуск» на месте' ((Test-Path -LiteralPath $startLink) -and (LinkTarget $startLink) -eq $exe)
Check 'ярлыка на рабочем столе нет' (-not (Test-Path -LiteralPath $desktopLink))

Stage 'удаление с сохранением настроек'
Uninstall $installDir @('/S')
foreach ($file in 'typoglot.exe', 'uninstall.exe', 'NOTICE.md') {
    Check "файла $file нет" (-not (Test-Path -LiteralPath (Join-Path $installDir $file)))
}
Check 'ярлыка в меню «Пуск» нет' (-not (Test-Path -LiteralPath $startLink))
Check 'записи в «Установленных приложениях» нет' (-not (Test-Path -LiteralPath $uninstKey))
Check 'записи автозапуска нет' ($null -eq (RegValue $runKey $product))
Check 'настройки сохранены' (Test-Path -LiteralPath $settings)

Stage 'повторная установка помнит выбор'
$code = Run $installer.FullName @('/S')
Check 'установщик завершился без ошибки' ($code -eq 0) "код $code"
Check 'автозапуск не включился сам' ($null -eq (RegValue $runKey $product) -and (Run $exe @('--autostart', 'query')) -eq $NOT_WANTED)
Check 'включение из программы' ((Run $exe @('--autostart', 'on')) -eq 0 -and (RegValue $runKey $product) -eq (AutostartOf $exe))
# Как если бы человек выключил запись в диспетчере задач: первый байт нечётный.
New-Item -Path $approvedKey -Force | Out-Null
New-ItemProperty -LiteralPath $approvedKey -Name $product -PropertyType Binary -Value ([byte[]](3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0)) -Force | Out-Null
Check 'выключение в диспетчере задач считается выбором «нет»' ((Run $exe @('--autostart', 'query')) -eq $NOT_WANTED)

Stage 'удаление вместе с данными'
Uninstall $installDir @('/S', '/DELETEAPPDATA')
Check 'папки программы и настроек нет' (WaitUntil { -not (Test-Path -LiteralPath $installDir) } 20)
Check 'папки данных окна настроек нет' (-not (Test-Path -LiteralPath $webviewDir))
Check 'ярлыков нет' (-not (Test-Path -LiteralPath $startLink) -and -not (Test-Path -LiteralPath $desktopLink))
Check 'записи в «Установленных приложениях» нет' (-not (Test-Path -LiteralPath $uninstKey))
Check 'записи автозапуска нет' ($null -eq (RegValue $runKey $product))
Check 'отметки диспетчера задач нет' ($null -eq (RegValue $approvedKey $product))
Check 'раздела издателя в реестре нет' (-not (Test-Path -LiteralPath $vendorKey))

# Учётная запись с кириллицей в имени даёт такие пути и для программы, и для настроек.
# Буквы собраны из кодов, чтобы файл скрипта не зависел от кодировки.
$cyrillic = -join [char[]](0x0410, 0x043D, 0x0434, 0x0440, 0x0456, 0x0439)   # «Андрій»
# Не в %TEMP%: там бывает короткое имя вида RUNNER~1, и пути перестают совпадать побуквенно.
$cyrRoot = Join-Path $env:USERPROFILE "tg-test $cyrillic"
$cyrInstall = Join-Path $cyrRoot 'Programs\Typoglot'
$cyrData = Join-Path $cyrRoot 'Local'
$cyrExe = Join-Path $cyrInstall 'typoglot.exe'

Stage 'папка с кириллицей и пробелом в пути'
New-Item -ItemType Directory -Path $cyrData -Force | Out-Null
$code = Run $installer.FullName @('/S', "/D=$cyrInstall")
Check 'установщик завершился без ошибки' ($code -eq 0) "код $code"
Check 'программа установлена в выбранную папку' (Test-Path -LiteralPath $cyrExe)
Check 'ярлык в меню «Пуск» ведёт на программу' ((Test-Path -LiteralPath $startLink) -and (LinkTarget $startLink) -eq $cyrExe)
Check 'автозапуск записан с этим путём' ((RegValue $runKey $product) -eq (AutostartOf $cyrExe)) (RegValue $runKey $product)
Start-Process -FilePath $cyrExe -ArgumentList '--background'
Check 'программа запускается из этой папки' (WaitUntil { (Running $cyrExe) -gt 0 } 20)
Start-Sleep -Seconds 3
Check 'и продолжает работать' ((Running $cyrExe) -gt 0)
# Настройки в папке с кириллицей: программа берёт её из LOCALAPPDATA.
$savedLocal = $env:LOCALAPPDATA
try {
    $env:LOCALAPPDATA = $cyrData
    $cyrSettings = Join-Path $cyrData 'Typoglot\settings.json'
    Check 'запись в реестре без файла настроек читается как «включён»' ((Run $cyrExe @('--autostart', 'query')) -eq $WANTED)
    Check 'настройки пишутся в папку с кириллицей' ((Run $cyrExe @('--autostart', 'on')) -eq 0 -and (SavedAutostart $cyrSettings) -eq $true)
} finally {
    $env:LOCALAPPDATA = $savedLocal
}
# Удаление закрывает работающую программу само.
Uninstall $cyrInstall @('/S', '/DELETEAPPDATA')
Check 'работавшая программа закрыта' ((Running $cyrExe) -eq 0)
Check 'папки программы нет' (WaitUntil { -not (Test-Path -LiteralPath $cyrInstall) } 20)
Check 'записи автозапуска нет' ($null -eq (RegValue $runKey $product))
Check 'папки настроек нет' (-not (Test-Path -LiteralPath $dataDir))
Remove-Item -LiteralPath $cyrRoot -Recurse -Force -ErrorAction SilentlyContinue

$failed = @($results | Where-Object { -not $_.Ok })
if ($Report) {
    $lines = @(
        '## Цикл установщика',
        '',
        "Установщик: ``$($installer.Name)``, пробное обновление: ``$($upgrade.Name)``. Режим тихий (/S).",
        "Проверок: $($results.Count), не прошло: $($failed.Count).",
        '',
        '| Шаг | Проверка | Итог |',
        '|---|---|---|'
    )
    foreach ($r in $results) {
        $mark = if ($r.Ok) { 'да' } else { "**нет** $($r.Detail)" }
        $lines += "| $($r.Stage) | $($r.Name) | $mark |"
    }
    $lines -join "`n" | Out-File -FilePath $Report -Append -Encoding utf8
}
Write-Host "Проверок: $($results.Count), не прошло: $($failed.Count)"
if ($failed.Count -gt 0) { exit 1 }
