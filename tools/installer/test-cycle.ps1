#!/usr/bin/env pwsh
# Цикл установщика (NFR-08, ADR-042): установка, выбор автозапуска, обновление поверх
# работающей программы, удаление с данными и без, установка в папку с кириллицей.
#
# Всё идёт в тихом режиме (/S); страницы мастера проходит test-wizard.ps1.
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
. (Join-Path $PSScriptRoot 'common.ps1')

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
# Программа сама ведёт журнал работы (ADR-016): ждём его, чтобы обновление застало уже работающее исправление набора.
$journal = Join-Path $installDir 'journal\typoglot.jsonl'
Check 'программа начала журнал работы' (WaitUntil { Test-Path -LiteralPath $journal } 20)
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
# Программа работала на шаге обновления и сама вела журнал работы (ADR-016): он хранится вместе с настройками.
Check 'журнал работы сохранён' (Test-Path -LiteralPath $journal)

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
Check 'ярлык в меню «Пуск» ведёт на программу' ((Test-Path -LiteralPath $startLink) -and (LinkTarget $startLink) -eq $cyrExe) (LinkTarget $startLink)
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

Finish 'Цикл установщика' 'Режим тихий (/S).'
