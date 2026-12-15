#!/usr/bin/env pwsh
#requires -Version 7
# Обновление по воздуху от начала до конца (ADR-045, FR-24): установленная «старая» версия сама
# находит «новую» на пробном сервере, ничего не ставит без нажатия, отказывается от файла с
# подписью чужим ключом и с подписью от другой версии, а верно подписанный файл ставит по
# кнопке и запускается снова уже новой версией.
#
# Сборку и подписи готовит build-update-test.ps1. Сервер обновлений пробный и работает на этом
# же компьютере (update-server.mjs, нужен Node.js); в интернет проверка не ходит. Кнопки в окне
# настроек скрипт нажимает так же, как это делает экранный диктор: через UI Automation, без мыши
# и клавиатуры. Как и test-cycle.ps1, стирает настройки программы и работает только на чистой
# машине.
#
#   pwsh tools/installer/test-update.ps1 -BundleDir target/update-test
param(
    # Папка, которую заполнил build-update-test.ps1.
    [Parameter(Mandatory)][string]$BundleDir,
    # Тот же порт, что был у build-update-test.ps1: адрес сервера вшит в пробную сборку.
    [int]$Port = 8765,
    [string]$UpgradeVersion = '999.0.0',
    # Сколько раз повторить пару «проверить сразу после неудачной установки, поставить снова».
    [int]$Repeats = 8,
    [string]$Report
)
. (Join-Path $PSScriptRoot 'common.ps1')

Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
$AE = [System.Windows.Automation.AutomationElement]
$Scope = [System.Windows.Automation.TreeScope]
$windowTitle = 'Typoglot — настройки'
$notes = 'Пробная версия для проверки обновления.'
$journal = Join-Path $installDir 'journal\typoglot.jsonl'

$serve = Join-Path ([IO.Path]::GetTempPath()) "typoglot-update-test-$PID"
$requestsLog = Join-Path $serve 'requests.jsonl'
New-Item -ItemType Directory -Path $serve -Force | Out-Null
Copy-Item -LiteralPath $upgrade.FullName -Destination (Join-Path $serve 'setup.exe')

# Выложить на сервер описание новой версии с одной из трёх подписей.
function Publish([string]$signature) {
    $manifest = [ordered]@{
        version   = $UpgradeVersion
        notes     = $notes
        pub_date  = (Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ssZ')
        platforms = @{ 'windows-x86_64' = [ordered]@{
                url       = "http://127.0.0.1:$Port/setup.exe"
                signature = (Get-Content -LiteralPath (Join-Path $BundleDir "sig\$signature") -Raw).Trim()
            }
        }
    }
    # Сервер может в этот момент читать прежний файл: тогда Windows не даёт его перезаписать
    # (так было в CI на 9f86e39). Пишем во временный файл и подменяем, с повтором.
    $target = Join-Path $serve 'latest.json'
    $temp = Join-Path $serve 'latest.json.new'
    $manifest | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath $temp -Encoding utf8NoBOM
    for ($try = 1; ; $try++) {
        try { Move-Item -LiteralPath $temp -Destination $target -Force -ErrorAction Stop; break }
        catch { if ($try -ge 50) { throw }; Start-Sleep -Milliseconds 100 }
    }
}
# Что программа запросила у сервера с начала проверки.
function Requests {
    if (-not (Test-Path -LiteralPath $requestsLog)) { return @() }
    @(Get-Content -LiteralPath $requestsLog -Encoding utf8 | Where-Object { $_ } | ForEach-Object { $_ | ConvertFrom-Json })
}
function Asked([string]$url) { @(Requests | Where-Object { $_.url -eq $url }).Count }
function AppPids {
    @(Get-Process -Name typoglot -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $exe } | ForEach-Object { $_.Id })
}
function InstalledVersion { RegValue $uninstKey 'DisplayVersion' }

function SettingsWindow {
    $condition = New-Object System.Windows.Automation.PropertyCondition($AE::NameProperty, $windowTitle)
    $AE::RootElement.FindFirst($Scope::Children, $condition)
}
# Все надписи окна настроек. Пока окно строится или закрывается, часть дерева недоступна:
# тогда надписей просто нет, и вызывающий спросит ещё раз.
function WindowTexts {
    try {
        $window = SettingsWindow
        if ($null -eq $window) { return @() }
        $all = $window.FindAll($Scope::Descendants, [System.Windows.Automation.Condition]::TrueCondition)
        @($all | ForEach-Object { try { $_.Current.Name } catch { $null } } | Where-Object { $_ })
    } catch { @() }
}
function Seen([string]$text) { @(WindowTexts | Where-Object { $_.Contains($text) }).Count -gt 0 }
$pressError = ''
function Press([string]$label) {
    $script:pressError = 'кнопки нет в окне'
    $parts = [System.Windows.Automation.Condition[]]@(
        (New-Object System.Windows.Automation.PropertyCondition($AE::ControlTypeProperty, [System.Windows.Automation.ControlType]::Button)),
        (New-Object System.Windows.Automation.PropertyCondition($AE::NameProperty, $label)))
    $condition = [System.Windows.Automation.AndCondition]::new($parts)
    try {
        $window = SettingsWindow
        if ($null -eq $window) { return $false }
        $button = $window.FindFirst($Scope::Descendants, $condition)
        if ($null -eq $button) { return $false }
        $script:pressed = $button
        $script:pressedId = ($button.GetRuntimeId() -join '.')
        $button.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
        $script:pressError = ''
        $true
    } catch {
        # Кнопка ещё выключена или окно перестраивается: вызывающий попробует снова.
        $script:pressError = $_.Exception.Message
        $false
    }
}
# Дождаться надписи в окне. Если её нет, показать, что в окне на самом деле.
function WaitText([string]$name, [string]$text, [int]$seconds = 60) {
    $ok = WaitUntil { Seen $text } $seconds
    Check $name $ok "ждали «$text»"
    if (-not $ok) { Evidence }
}
# Жива ли нажатая кнопка. Окно настроек строит страницу заново на каждое изменение состояния;
# если кнопки, которую нашёл и нажал скрипт, на странице уже нет, нажатие пришлось на
# перерисовку. RuntimeId у новой кнопки другой.
$pressed = $null
$pressedId = ''
function PressedButton([string]$label) {
    $alive = try { $null -ne $pressed -and $pressed.Current.Name -ne $null } catch { $false }
    $now = try {
        $window = SettingsWindow
        $condition = New-Object System.Windows.Automation.PropertyCondition($AE::NameProperty, $label)
        ($window.FindFirst($Scope::Descendants, $condition).GetRuntimeId() -join '.')
    } catch { '(не найти)' }
    Write-Host "   нажатая кнопка: RuntimeId $pressedId, элемент жив: $alive, та же кнопка сейчас: $now"
}
# Что видно без текста: запросы к пробному серверу и конец журнала работы программы (в журнале
# только коды, числа и названия программ). По ним понятно, дошло ли нажатие до программы, ушёл
# ли запрос в сеть и не сменилась ли в этот момент раскладка или окно в фокусе.
function Evidence {
    Write-Host '   в окне настроек сейчас:'
    WindowTexts | Select-Object -Unique -First 80 | ForEach-Object { Write-Host "   | $_" }
    Write-Host '   окна верхнего уровня (имя, класс, процесс):'
    try {
        foreach ($w in $AE::RootElement.FindAll($Scope::Children, [System.Windows.Automation.Condition]::TrueCondition)) {
            $c = $w.Current
            $process = (Get-Process -Id $c.ProcessId -ErrorAction SilentlyContinue).ProcessName
            Write-Host "   w «$($c.Name)» $($c.ClassName) $process offscreen=$($c.IsOffscreen)"
        }
    } catch { Write-Host "   w не прочитать: $($_.Exception.Message)" }
    Write-Host '   запросы к серверу (время, метод, адрес):'
    Requests | ForEach-Object { Write-Host "   > $($_.at) $($_.method) $($_.url)" }
    if (Test-Path -LiteralPath $journal) {
        Write-Host '   конец журнала работы:'
        Get-Content -LiteralPath $journal -Tail 40 -Encoding utf8 | ForEach-Object { Write-Host "   j $_" }
    }
}
# Нажать кнопку, после которой программа обязательно обращается к серверу, и убедиться, что
# нажатие до неё дошло: пришёл новый запрос за файлом $url.
#
# Нажатие через UI Automation окно WebView2 выполняет не сразу, а отдельным сообщением, и
# дважды за пять прогонов CI оно до программы не дошло (PR 26, run 49483118403; PR 28 на
# 82cb172); причина ещё не найдена, её ищет шаг «повтор» ниже по журналу программы. Поэтому в
# остальных шагах, если за 10 секунд запроса нет, скрипт нажимает ещё раз
# (не больше трёх раз) и оставляет в CI предупреждение с подробностями: программа при этом
# проверяется так же строго, второе нажатие не засчитывается за первое молча.
function PressButton([string]$label, [string]$url) {
    $tries = 0
    $reached = $false
    while (-not $reached -and $tries -lt 3) {
        $tries++
        $before = Asked $url
        $pressed = WaitUntil { Press $label } 20
        Write-Host ("   {0:HH:mm:ss.fff} нажата «{1}» (раз {2}), запросов {3} до нажатия: {4}" -f (Get-Date), $label, $tries, $url, $before)
        if (-not $pressed) { break }
        $reached = WaitUntil { (Asked $url) -gt $before } 10
        if (-not $reached) { PressedButton $label; Evidence }
    }
    $script:lastTries = if ($reached) { $tries } else { 0 }
    $detail = if ($reached) { "запрос $url пришёл после нажатия $tries" } else { "запроса $url нет после $tries нажатий; $pressError" }
    Check "нажата кнопка «$label», программа обратилась к серверу" $reached $detail
    if ($reached -and $tries -gt 1) {
        Write-Host "::warning::Нажатие «$label» дошло до программы только с $tries-го раза; подробности выше в выводе шага."
    }
}
# Шаг, без которого остальные проверять бессмысленно.
function Need {
    if (@($results | Where-Object { -not $_.Ok }).Count -gt 0) { throw 'предыдущий шаг не прошёл, дальше проверять нечего' }
}

$server = $null
try {
    Stage 'пробный сервер обновлений'
    $serverScript = Join-Path $PSScriptRoot 'update-server.mjs'
    $server = Start-Process -FilePath 'node' -PassThru -WindowStyle Hidden `
        -ArgumentList @("`"$serverScript`"", "`"$serve`"", "$Port", "`"$requestsLog`"")
    $up = WaitUntil {
        try { (Invoke-WebRequest -Uri "http://127.0.0.1:$Port/ping" -TimeoutSec 2).StatusCode -eq 204 } catch { $false }
    } 20
    Check 'сервер отвечает' $up
    Need

    Stage "установка старой версии $version"
    $code = Run $installer.FullName @('/S')
    Check 'установщик завершился без ошибки' ($code -eq 0) "код $code"
    Check 'версия в «Установленных приложениях»' ((InstalledVersion) -eq $version) (InstalledVersion)
    # Настройка, отличная от значения по умолчанию: по ней видно, что обновление её не тронуло.
    Check 'автозапуск выключен человеком' ((Run $exe @('--autostart', 'off')) -eq 0 -and (SavedAutostart $settings) -eq $false)
    Need

    Stage 'программа сама находит новую версию'
    Publish 'wrong-key.sig'
    $startedAt = Get-Date
    Start-Process -FilePath $exe
    Check 'программа запущена' (WaitUntil { @(AppPids).Count -eq 1 } 20)
    Need
    $oldPid = @(AppPids)[0]
    WaitText 'окно настроек показывает раздел «Обновления»' "Установлена версия $version" 60
    Need
    if (((Get-Date) - $startedAt).TotalSeconds -lt 45) {
        Check 'в первую минуту программа в сеть не ходит' (@(Requests).Count -eq 0)
    }
    # Первая проверка идёт через минуту после запуска (FIRST_CHECK_AFTER), кнопок никто не нажимал.
    WaitText 'через минуту в окне появилось сообщение о новой версии' "Доступна версия $UpgradeVersion" 150
    Need
    Check 'описание версии показано' (Seen $notes)
    Start-Sleep -Seconds 5
    $asked = @(Requests)
    Check 'запрошен только файл с номером версии' ($asked.Count -eq 1 -and $asked[0].method -eq 'GET' -and $asked[0].url -eq '/latest.json') (($asked | ForEach-Object { $_.url }) -join ' ')
    Check 'без нажатия ничего не скачано и не поставлено' ((Asked '/setup.exe') -eq 0 -and (InstalledVersion) -eq $version -and @(AppPids) -contains $oldPid)

    Stage 'файл подписан чужим ключом'
    PressButton 'Установить и перезапустить' '/setup.exe'
    WaitText 'программа отказалась ставить' "Версия $UpgradeVersion не установлена" 120
    Check 'причина названа: подпись не подтвердилась' (Seen 'Подпись файла не подтвердилась')
    Check 'файл был скачан один раз' ((Asked '/setup.exe') -eq 1) "запросов: $(Asked '/setup.exe')"
    Start-Sleep -Seconds 3
    Check 'программа работает дальше, версия прежняя' ((InstalledVersion) -eq $version -and @(AppPids) -contains $oldPid)
    Need

    Stage 'файл подписан для другой версии'
    Publish 'wrong-version.sig'
    PressButton 'Проверить сейчас' '/latest.json'
    WaitText 'новая версия найдена снова' 'Установить и перезапустить' 60
    PressButton 'Установить и перезапустить' '/setup.exe'
    WaitText 'программа отказалась ставить' "Версия $UpgradeVersion не установлена" 120
    Check 'причина названа: подпись от другой версии' (Seen 'Файл подписан для другой версии')
    Start-Sleep -Seconds 3
    Check 'программа работает дальше, версия прежняя' ((InstalledVersion) -eq $version -and @(AppPids) -contains $oldPid)
    Need

    # Дважды из пяти прогонов CI «Проверить сейчас» сразу после неудачной установки не дошла
    # до программы с первого раза. Этот шаг повторяет именно такую пару нажатий, чтобы сбой,
    # если он есть, показался в каждом прогоне, а не изредка, и с журналом программы рядом.
    # Каждое нажатие должно дойти с первого раза: повторное нажатие здесь не прощается.
    Stage "повтор: проверка сразу после неудачной установки, $Repeats раз"
    $lost = 0
    for ($i = 1; $i -le $Repeats; $i++) {
        PressButton 'Проверить сейчас' '/latest.json'
        if ($lastTries -ne 1) { $lost++ }
        WaitText "круг $i`: новая версия найдена снова" 'Установить и перезапустить' 60
        PressButton 'Установить и перезапустить' '/setup.exe'
        if ($lastTries -ne 1) { $lost++ }
        WaitText "круг $i`: программа отказалась ставить" "Версия $UpgradeVersion не установлена" 120
        Need
    }
    # Итог по нажатиям подводится в конце, чтобы сбой нажатия не отменил проверку установки.
    Check 'программа работает дальше, версия прежняя' ((InstalledVersion) -eq $version -and @(AppPids) -contains $oldPid)
    Need

    Stage "верная подпись: установка $UpgradeVersion по кнопке"
    Publish 'good.sig'
    PressButton 'Проверить сейчас' '/latest.json'
    WaitText 'новая версия найдена снова' 'Установить и перезапустить' 60
    PressButton 'Установить и перезапустить' '/setup.exe'
    Check 'версия обновилась' (WaitUntil { (InstalledVersion) -eq $UpgradeVersion } 180) (InstalledVersion)
    Check 'прежняя программа закрылась' (WaitUntil { @(AppPids) -notcontains $oldPid } 60)
    Check 'программа запустилась снова сама' (WaitUntil { $now = @(AppPids); $now.Count -eq 1 -and $now[0] -ne $oldPid } 120) "процессов: $(@(AppPids).Count)"
    $stopped = (Test-Path -LiteralPath $journal) -and
        @(Select-String -LiteralPath $journal -SimpleMatch '"why":"update"').Count -gt 0
    Check 'в журнале работы причина остановки «update»' $stopped
    Check 'настройки человека сохранились' ((SavedAutostart $settings) -eq $false -and $null -eq (RegValue $runKey $product))
    Need
    WaitText 'окно новой версии открылось' "Установлена версия $UpgradeVersion" 60
    PressButton 'Проверить сейчас' '/latest.json'
    WaitText 'новая версия обновлений больше не находит' 'У вас последняя версия' 60

    Stage 'нажатия в окне настроек'
    Check 'в повторе каждое нажатие дошло до программы с первого раза' ($lost -eq 0) "дошли не с первого раза: $lost из $(2 * $Repeats)"

    Stage 'что программа отправила в сеть'
    $asked = @(Requests)
    $strange = @($asked | Where-Object { $_.method -ne 'GET' -or $_.url -notin '/latest.json', '/setup.exe' })
    Check 'только чтение двух файлов, без параметров в адресе' ($strange.Count -eq 0) (($strange | ForEach-Object { "$($_.method) $($_.url)" }) -join ' ')
    Write-Host "   запросов всего: $($asked.Count), файл версии: $(Asked '/latest.json'), установщик: $(Asked '/setup.exe')"
    $installs = 3 + $Repeats
    Check "установщик скачивался только по нажатию: $installs раз" ((Asked '/setup.exe') -eq $installs) "запросов: $(Asked '/setup.exe')"
    $headers = @($asked | ForEach-Object { $_.headers.PSObject.Properties.Name } | Sort-Object -Unique)
    $extra = @($headers | Where-Object { $_ -notin 'host', 'accept', 'user-agent', 'accept-encoding', 'connection' })
    Check 'в заголовках нет ничего сверх служебных' ($extra.Count -eq 0) ($headers -join ', ')
    $agents = @($asked | ForEach-Object { $agent = $_.headers.PSObject.Properties['user-agent']; if ($agent) { $agent.Value } else { '(нет)' } } | Sort-Object -Unique)
    Check 'программа называет себя только именем библиотеки обновлений' ($agents.Count -eq 1 -and $agents[0] -match '^tauri-plugin-updater/[0-9.]+$') ($agents -join ' | ')
} catch {
    Check 'проверка дошла до конца' $false $_.Exception.Message
} finally {
    Stage 'уборка'
    Get-Process -Name typoglot -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $exe } | Stop-Process -Force
    Start-Sleep -Seconds 2
    if ($null -ne $server -and -not $server.HasExited) { Stop-Process -Id $server.Id -Force }
    if (Test-Path -LiteralPath (Join-Path $installDir 'uninstall.exe')) {
        Uninstall $installDir @('/S', '/DELETEAPPDATA')
        Check 'папки программы и настроек нет' (WaitUntil { -not (Test-Path -LiteralPath $installDir) } 20)
    }
    Remove-Item -LiteralPath $serve -Recurse -Force -ErrorAction SilentlyContinue
}

Finish 'Обновление по воздуху' 'Сервер обновлений пробный, на этом же компьютере; кнопки нажаты через UI Automation.'
