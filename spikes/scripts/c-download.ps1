# Раунд 3, B1: загрузка установщиков НА ХОСТ (только с официальных сайтов производителей / их выпусков на GitHub), проверка подписи Authenticode.
# Файлы в репозиторий не попадают (vm-images\apps\). Ничего на хосте не запускается. В запросах нет имени и почты владельца.
param([string]$Dest = 'C:\Projects\Language Switcher\vm-images\apps', [string]$Out = 'C:\Projects\Language Switcher\repo\spikes\results\c-downloads.jsonl')
$ErrorActionPreference = 'Continue'; $ProgressPreference = 'SilentlyContinue'
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
New-Item -ItemType Directory -Force $Dest | Out-Null
$items = @(
  @{ app='Firefox';        file='Firefox-Setup-win64.exe';              url='https://download.mozilla.org/?product=firefox-latest&os=win64&lang=en-US'; site='mozilla.org (download.mozilla.org)'; pub='Mozilla' }
  @{ app='Notepad++';      file='npp.8.9.9.1.Installer.x64.exe';        url='https://github.com/notepad-plus-plus/notepad-plus-plus/releases/download/v8.9.9.1/npp.8.9.9.1.Installer.x64.exe'; site='GitHub, notepad-plus-plus/notepad-plus-plus, выпуск v8.9.9.1'; pub='Notepad++' }
  @{ app='Obsidian';       file='Obsidian-1.15.1.exe';                  url='https://github.com/obsidianmd/obsidian-releases/releases/download/v1.15.1/Obsidian-1.15.1.exe'; site='GitHub, obsidianmd/obsidian-releases, выпуск v1.15.1'; pub='Dynalist' }
  @{ app='Sublime Text';   file='sublime_text_build_4215_x64_setup.exe'; url='https://download.sublimetext.com/sublime_text_build_4215_x64_setup.exe'; site='sublimetext.com (download.sublimetext.com), build 4215 из stable_update_check'; pub='Sublime HQ' }
  @{ app='KeePassXC';      file='KeePassXC-2.8.0-x64.msi';              url='https://github.com/keepassxreboot/keepassxc/releases/download/2.8.0/KeePassXC-2.8.0-x64.msi'; site='GitHub, keepassxreboot/keepassxc, выпуск 2.8.0'; pub='KeePassXC' }
  @{ app='Kate';           file='kate-release_26.08-12840-windows-cl-msvc2022-x86_64.exe'; url='https://cdn.kde.org/ci-builds/utilities/kate/release-26.08/windows/kate-release_26.08-12840-windows-cl-msvc2022-x86_64.exe'; site='kate-editor.org → cdn.kde.org (сборка release-26.08; в Microsoft Store не заходим — нужна учётная запись)'; pub='KDE' }
  @{ app='PyCharm Community 2025.3'; file='pycharm-2025.3.exe';          url='https://download.jetbrains.com/python/pycharm-2025.3.exe'; site='jetbrains.com (download.jetbrains.com, данные data.services.jetbrains.com, код PCC)'; pub='JetBrains'; sha256url='https://download.jetbrains.com/python/pycharm-2025.3.exe.sha256' }
  @{ app='LibreOffice';    file='LibreOffice_26.8.3_Win_x86-64.msi';    url='https://download.documentfoundation.org/libreoffice/stable/26.8.3/win/x86_64/LibreOffice_26.8.3_Win_x86-64.msi'; site='libreoffice.org → download.documentfoundation.org (stable/26.8.3)'; pub='Document Foundation'; sha256url='https://download.documentfoundation.org/libreoffice/stable/26.8.3/win/x86_64/LibreOffice_26.8.3_Win_x86-64.msi.sha256' }
)
foreach ($it in $items) {
  $path = Join-Path $Dest $it.file
  $rec = [ordered]@{ app=$it.app; file=$it.file; url=$it.url; site=$it.site; started=(Get-Date).ToString('s') }
  try {
    if (-not (Test-Path $path)) { Invoke-WebRequest -Uri $it.url -OutFile $path -UseBasicParsing -MaximumRedirection 8 -TimeoutSec 3000 }
    $fi = Get-Item $path; $rec.size_bytes = $fi.Length; $rec.sha256 = (Get-FileHash $path -Algorithm SHA256).Hash
    if ($it.sha256url) { try { $pub = (Invoke-WebRequest -Uri $it.sha256url -UseBasicParsing -TimeoutSec 120).Content; if ($pub -is [byte[]]) { $pub = [Text.Encoding]::ASCII.GetString($pub) }; $rec.publisher_sha256_file = ($pub -split '\s+')[0].ToUpper(); $rec.sha256_matches_publisher = ($rec.publisher_sha256_file -eq $rec.sha256) } catch { $rec.publisher_sha256_file = "ошибка: $_" } }
    $sig = Get-AuthenticodeSignature $path
    $rec.signature_status = "$($sig.Status)"; $rec.signature_message = $sig.StatusMessage
    $rec.signer = if ($sig.SignerCertificate) { $sig.SignerCertificate.Subject } else { $null }
    $rec.signer_issuer = if ($sig.SignerCertificate) { $sig.SignerCertificate.Issuer } else { $null }
    $rec.file_version = $fi.VersionInfo.FileVersion; $rec.product_version = $fi.VersionInfo.ProductVersion
    $rec.allowed_to_vm = ($sig.Status -eq 'Valid')
  } catch { $rec.error = "$_"; $rec.allowed_to_vm = $false }
  $rec.finished = (Get-Date).ToString('s')
  ($rec | ConvertTo-Json -Compress -Depth 4) | Add-Content $Out -Encoding UTF8
  "{0}: {1} size={2} sig={3} signer={4}" -f $it.app, $(if ($rec.error) { "ОШИБКА $($rec.error)" } else { 'ok' }), $rec.size_bytes, $rec.signature_status, $rec.signer
}
'DONE'
