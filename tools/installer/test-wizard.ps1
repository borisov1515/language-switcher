#!/usr/bin/env pwsh
# Мастер установки по страницам (ADR-042): первая установка, обновление поверх работающей
# программы через «удалить перед установкой», мастер удаления вместе с данными.
#
# Скрипт сам нажимает кнопки мастера (сообщением WM_COMMAND окну, без мыши и клавиатуры),
# читает и ставит галочки и сохраняет снимок каждой страницы в папку -Shots. Тексты страниц
# ищутся по-английски: так мастер выглядит на машине CI. Как и test-cycle.ps1, стирает
# настройки программы и работает только на чистой машине.
#
#   pwsh tools/installer/test-wizard.ps1 -BundleDir target/release/bundle/nsis -Shots wizard-shots
param(
    [Parameter(Mandatory)][string]$BundleDir,
    [string]$UpgradeVersion = '999.0.0',
    # Папка для снимков страниц.
    [Parameter(Mandatory)][string]$Shots,
    [string]$Report,
    # Дополнительно вывести снимки в журнал (base64): для разбора там, где артефакт не скачать.
    [switch]$LogShots
)
. (Join-Path $PSScriptRoot 'common.ps1')

Add-Type -AssemblyName System.Drawing
Add-Type -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;

public static class TgWin
{
    public delegate bool EnumProc(IntPtr hwnd, IntPtr lparam);

    [StructLayout(LayoutKind.Sequential)]
    public struct RECT { public int Left, Top, Right, Bottom; }

    [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc cb, IntPtr lparam);
    [DllImport("user32.dll")] static extern bool EnumChildWindows(IntPtr parent, EnumProc cb, IntPtr lparam);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr hwnd, StringBuilder text, int max);
    [DllImport("user32.dll", CharSet = CharSet.Unicode, EntryPoint = "SendMessageTimeoutW")]
    static extern IntPtr SendText(IntPtr hwnd, uint msg, IntPtr wparam, StringBuilder lparam, uint flags, uint ms, out IntPtr result);
    [DllImport("user32.dll", EntryPoint = "SendMessageTimeoutW")]
    static extern IntPtr SendInt(IntPtr hwnd, uint msg, IntPtr wparam, IntPtr lparam, uint flags, uint ms, out IntPtr result);
    [DllImport("user32.dll", EntryPoint = "PostMessageW")] public static extern bool PostMessage(IntPtr hwnd, uint msg, IntPtr wparam, IntPtr lparam);
    [DllImport("user32.dll")] public static extern IntPtr GetDlgItem(IntPtr hwnd, int id);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr hwnd);
    [DllImport("user32.dll")] public static extern bool IsWindowEnabled(IntPtr hwnd);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hwnd, out RECT rect);
    [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr hwnd, IntPtr hdc, uint flags);

    const uint WM_GETTEXT = 0x000D;
    const uint SMTO_ABORTIFHUNG = 0x0002;

    public static string Class(IntPtr hwnd)
    {
        var text = new StringBuilder(256);
        GetClassName(hwnd, text, 256);
        return text.ToString();
    }

    // Текст окна или элемента. Пока мастер занят (копирует файлы, ждёт программу), ответа нет:
    // тогда пустая строка, и вызывающий просто спросит ещё раз.
    public static string Text(IntPtr hwnd)
    {
        var text = new StringBuilder(4096);
        IntPtr result;
        SendText(hwnd, WM_GETTEXT, (IntPtr)4096, text, SMTO_ABORTIFHUNG, 1000, out result);
        return text.ToString();
    }

    public static int Message(IntPtr hwnd, uint msg, int wparam)
    {
        IntPtr result;
        if (SendInt(hwnd, msg, (IntPtr)wparam, IntPtr.Zero, SMTO_ABORTIFHUNG, 1000, out result) == IntPtr.Zero) return -1;
        return (int)result;
    }

    public static List<IntPtr> Top()
    {
        var list = new List<IntPtr>();
        EnumWindows((hwnd, lparam) => { if (IsWindowVisible(hwnd)) list.Add(hwnd); return true; }, IntPtr.Zero);
        return list;
    }

    public static List<IntPtr> Children(IntPtr parent)
    {
        var list = new List<IntPtr>();
        EnumChildWindows(parent, (hwnd, lparam) => { if (IsWindowVisible(hwnd)) list.Add(hwnd); return true; }, IntPtr.Zero);
        return list;
    }
}
'@

$WM_COMMAND = 0x0111; $BM_GETCHECK = 0x00F0; $BM_SETCHECK = 0x00F1
$NEXT = 1; $BACK = 3   # номера кнопок мастера NSIS: «Далее/Установить/Готово» и «Назад»
$setup = "$product Setup"
$unsetup = "$product Uninstall"

$Shots = (New-Item -ItemType Directory -Path $Shots -Force).FullName
$shotNumber = 0

# Окна мастера и его сообщений: диалоги с заголовком мастера.
function Dialogs([string]$title) {
    # На страницах с собственным заголовком мастер дописывает к названию пробел.
    @([TgWin]::Top() | Where-Object { [TgWin]::Class($_) -eq '#32770' -and [TgWin]::Text($_).Trim() -eq $title })
}
function Controls([IntPtr]$dialog) {
    @(foreach ($hwnd in [TgWin]::Children($dialog)) {
        [pscustomobject]@{ Hwnd = $hwnd; Class = [TgWin]::Class($hwnd); Text = [TgWin]::Text($hwnd) }
    })
}
# Элемент страницы по части текста; $null, если такого нет.
function Control([IntPtr]$dialog, [string]$pattern, [string]$class = 'Button') {
    Controls $dialog | Where-Object { $_.Class -eq $class -and $_.Text -match $pattern } | Select-Object -First 1
}
# Для разбора сбоя: все диалоги на экране с их текстами.
function Describe {
    foreach ($dialog in [TgWin]::Top() | Where-Object { [TgWin]::Class($_) -eq '#32770' }) {
        Write-Host "  окно «$([TgWin]::Text($dialog))»:"
        foreach ($c in Controls $dialog) { if ($c.Text) { Write-Host "    [$($c.Class)] $($c.Text -replace '\s+', ' ')" } }
    }
}
# Дождаться страницы (или сообщения), на которой есть нужный текст; вернуть её окно.
function WaitPage([string]$title, [string]$marker, [int]$seconds = 60) {
    $deadline = (Get-Date).AddSeconds($seconds)
    while ((Get-Date) -lt $deadline) {
        foreach ($dialog in Dialogs $title) {
            if (Controls $dialog | Where-Object { $_.Text -match $marker }) { return $dialog }
        }
        Start-Sleep -Milliseconds 300
    }
    Write-Host "Не дождались текста «$marker». Что на экране:"
    Describe
    throw "Страница с текстом «$marker» не появилась за $seconds с"
}
# Папка установки, показанная на странице выбора папки.
function FolderOn([IntPtr]$dialog) {
    $edit = Control $dialog '.' 'Edit'
    if ($edit) { $edit.Text } else { '' }
}
function Checked($control) { [TgWin]::Message($control.Hwnd, $BM_GETCHECK, 0) -eq 1 }
function SetChecked($control, [bool]$on) { [void][TgWin]::Message($control.Hwnd, $BM_SETCHECK, [int]$on) }
function Press([IntPtr]$dialog, [int]$button = $NEXT) {
    [void][TgWin]::PostMessage($dialog, $WM_COMMAND, [IntPtr]$button, [TgWin]::GetDlgItem($dialog, $button))
}
function Shot([IntPtr]$dialog, [string]$name) {
    $script:shotNumber++
    $rect = New-Object 'TgWin+RECT'
    [void][TgWin]::GetWindowRect($dialog, [ref]$rect)
    $bitmap = [System.Drawing.Bitmap]::new([Math]::Max(1, $rect.Right - $rect.Left), [Math]::Max(1, $rect.Bottom - $rect.Top))
    $graphics = [System.Drawing.Graphics]::FromImage($bitmap)
    $hdc = $graphics.GetHdc()
    [void][TgWin]::PrintWindow($dialog, $hdc, 2)   # 2: вместе с содержимым, которое рисует сама система
    $graphics.ReleaseHdc($hdc)
    $graphics.Dispose()
    $file = Join-Path $Shots ('{0:d2}-{1}.png' -f $script:shotNumber, $name)
    $bitmap.Save($file, [System.Drawing.Imaging.ImageFormat]::Png)
    $bitmap.Dispose()
    if ($LogShots) {
        # Снимок в журнал задания, строками по 4000 знаков base64.
        $text = [Convert]::ToBase64String([System.IO.File]::ReadAllBytes($file))
        for ($i = 0; $i -lt $text.Length; $i += 4000) {
            Write-Host ("SHOT {0} {1}" -f (Split-Path -Leaf $file), $text.Substring($i, [Math]::Min(4000, $text.Length - $i)))
        }
    }
}
# Мастер удаления дошёл до конца: заголовок «завершено» и кнопка «Закрыть» доступна.
function WaitUninstalled {
    $dialog = WaitPage $unsetup 'Uninstallation Complete' 120
    [void](WaitUntil { [TgWin]::IsWindowEnabled([TgWin]::GetDlgItem($dialog, $NEXT)) } 30)
    $dialog
}

try {
    Stage 'мастер: первая установка'
    $wizard = Start-Process -FilePath $installer.FullName -PassThru
    $page = WaitPage $setup "Welcome to $product Setup"
    Shot $page 'welcome'
    Press $page

    $page = WaitPage $setup 'Destination Folder'
    $folder = FolderOn $page
    Check 'папка по умолчанию' ($folder -eq $installDir) $folder
    Shot $page 'folder'
    Press $page

    $page = WaitPage $setup 'Start Typoglot when I sign in to Windows' 180
    $autostartBox = Control $page 'sign in to Windows'
    $desktopBox = Control $page 'desktop shortcut'
    Check 'страница «Параметры»: обе галочки есть' ($null -ne $autostartBox -and $null -ne $desktopBox)
    Check 'автозапуск отмечен по умолчанию' (Checked $autostartBox)
    Check 'ярлык на рабочем столе по умолчанию не отмечен' (-not (Checked $desktopBox))
    Check 'кнопка «Назад» выключена' (-not [TgWin]::IsWindowEnabled([TgWin]::GetDlgItem($page, $BACK)))
    SetChecked $desktopBox $true
    Shot $page 'options'
    Press $page

    $page = WaitPage $setup "Completing $product Setup"
    $runBox = Control $page "Run $product"
    Check 'последняя страница: галочка «Запустить» отмечена' ($null -ne $runBox -and (Checked $runBox))
    Check 'последняя страница: галочки ярлыка больше нет' ($null -eq (Control $page 'desktop shortcut'))
    Shot $page 'finish'
    Press $page
    Check 'мастер закрылся' (WaitUntil { $wizard.HasExited } 30)

    Check 'программа установлена' (Test-Path -LiteralPath $exe)
    Check 'ярлык в меню «Пуск» ведёт на программу' ((Test-Path -LiteralPath $startLink) -and (LinkTarget $startLink) -eq $exe)
    Check 'ярлык на рабочем столе создан' ((Test-Path -LiteralPath $desktopLink) -and (LinkTarget $desktopLink) -eq $exe)
    Check 'автозапуск включён' ((RegValue $runKey $product) -eq (AutostartOf $exe)) (RegValue $runKey $product)
    Check 'выбор записан в настройки' ((SavedAutostart $settings) -eq $true)
    Check 'программа запущена с последней страницы' (WaitUntil { (Running $exe) -gt 0 } 20)
    Start-Sleep -Seconds 5

    Stage "мастер: обновление до $UpgradeVersion поверх работающей программы"
    $wizard = Start-Process -FilePath $upgrade.FullName -PassThru
    $page = WaitPage $setup "Welcome to $product Setup"
    Press $page
    $page = WaitPage $setup 'Uninstall before installing'
    Check 'по умолчанию выбрано «удалить перед установкой»' (Checked (Control $page 'Uninstall before installing'))
    Shot $page 'upgrade-choice'
    Press $page

    # Мастер установки прячется и показывает мастер удаления прежней версии.
    $page = WaitPage $unsetup 'Delete the application data'
    Check 'галочка «удалить данные» снята' (-not (Checked (Control $page 'Delete the application data')))
    Shot $page 'upgrade-uninstall'
    Press $page
    $prompt = WaitPage $unsetup 'is running'
    Shot $prompt 'running-prompt'
    Press $prompt
    $page = WaitUninstalled
    Check 'работавшая программа закрыта' ((Running $exe) -eq 0)
    Shot $page 'upgrade-uninstalled'
    Press $page

    $page = WaitPage $setup 'Destination Folder'
    $folder = FolderOn $page
    Check 'папка прежней установки подставлена' ($folder -eq $installDir) $folder
    Press $page
    $page = WaitPage $setup 'Start Typoglot when I sign in to Windows' 180
    $autostartBox = Control $page 'sign in to Windows'
    Check 'автозапуск отмечен: выбор пережил удаление прежней версии' (Checked $autostartBox)
    SetChecked $autostartBox $false
    Shot $page 'upgrade-options'
    Press $page
    $page = WaitPage $setup "Completing $product Setup"
    SetChecked (Control $page "Run $product") $false
    Press $page
    Check 'мастер закрылся' (WaitUntil { $wizard.HasExited } 30)

    Check 'версия обновилась' ((RegValue $uninstKey 'DisplayVersion') -eq $UpgradeVersion) (RegValue $uninstKey 'DisplayVersion')
    Check 'автозапуск выключен, как выбрано в мастере' ($null -eq (RegValue $runKey $product) -and (SavedAutostart $settings) -eq $false)
    Check 'программа не запущена: галочка «Запустить» была снята' ((Running $exe) -eq 0)
    Check 'ярлык в меню «Пуск» на месте' ((Test-Path -LiteralPath $startLink) -and (LinkTarget $startLink) -eq $exe)

    Stage 'мастер удаления: вместе с данными'
    Start-Process -FilePath (Join-Path $installDir 'uninstall.exe')
    $page = WaitPage $unsetup 'Delete the application data'
    SetChecked (Control $page 'Delete the application data') $true
    Shot $page 'uninstall'
    Press $page
    $page = WaitUninstalled
    Shot $page 'uninstalled'
    Press $page
    Check 'мастер удаления закрылся' (WaitUntil { @(Dialogs $unsetup).Count -eq 0 } 30)
    Check 'папки программы и настроек нет' (WaitUntil { -not (Test-Path -LiteralPath $installDir) } 30)
    Check 'папки данных окна настроек нет' (-not (Test-Path -LiteralPath $webviewDir))
    Check 'ярлыков нет' (-not (Test-Path -LiteralPath $startLink) -and -not (Test-Path -LiteralPath $desktopLink))
    Check 'записи в «Установленных приложениях» нет' (-not (Test-Path -LiteralPath $uninstKey))
    Check 'записи автозапуска нет' ($null -eq (RegValue $runKey $product))
    Check 'раздела издателя в реестре нет' (-not (Test-Path -LiteralPath $vendorKey))
} catch {
    Check 'мастер пройден до конца' $false "$_"
    # Не оставлять висящие окна: они держат задание CI до тайм-аута.
    Get-Process | Where-Object { $_.Name -match "^(${product}_.*-setup|uninstall|Un_.|Au_|typoglot)$" } |
        Stop-Process -Force -ErrorAction SilentlyContinue
}

Finish 'Мастер установки по страницам' 'Кнопки нажимает скрипт, язык мастера английский.'
