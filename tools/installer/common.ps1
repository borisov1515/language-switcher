# Общая часть проверок установщика: пути, записи реестра и мелкие помощники.
# Подключается через точку из test-cycle.ps1 и test-wizard.ps1 и читает их параметры
# $BundleDir, $UpgradeVersion и $Report.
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
# Куда ведёт ярлык. Через оболочку Windows, а не WScript.Shell: тот отдаёт путь в кодировке
# системы и на машине с английской Windows заменяет кириллицу вопросительными знаками.
function LinkTarget([string]$link) {
    $folder = (New-Object -ComObject Shell.Application).Namespace((Split-Path -Parent $link))
    $folder.ParseName((Split-Path -Leaf $link)).GetLink.Path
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

# Записать итог и выйти с ошибкой, если хоть одна проверка не прошла.
function Finish([string]$title, [string]$mode) {
    $failed = @($results | Where-Object { -not $_.Ok })
    if ($Report) {
        $lines = @(
            "## $title",
            '',
            "Установщик: ``$($installer.Name)``, пробное обновление: ``$($upgrade.Name)``. $mode",
            "Проверок: $($results.Count), не прошло: $($failed.Count).",
            '',
            '| Шаг | Проверка | Итог |',
            '|---|---|---|'
        )
        foreach ($r in $results) {
            $mark = if ($r.Ok) { 'да' } else { "**нет** $($r.Detail)" }
            $lines += "| $($r.Stage) | $($r.Name) | $mark |"
        }
        ($lines -join "`n") + "`n" | Out-File -FilePath $Report -Append -Encoding utf8
    }
    Write-Host "Проверок: $($results.Count), не прошло: $($failed.Count)"
    if ($failed.Count -gt 0) { exit 1 }
}
