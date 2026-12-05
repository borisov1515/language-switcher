# Раунд 3, B3: перенос установщиков с хоста в ВМ (PowerShell Direct) и тихая установка внутри ВМ. Сеть ВМ при этом выключена.
# Переносятся только файлы с Authenticode=Valid (проверка в c-download.ps1 → c-downloads.jsonl; здесь повторяется на хосте перед переносом).
# После установки установщик удаляется из ВМ. Версии берутся из файлов установленных программ.
$env:LS_VM_ROOT = 'C:\Projects\Language Switcher\vm-data'
$ErrorActionPreference = 'Stop'
$Repo = (Resolve-Path "$PSScriptRoot\..\..").Path; $VmDir = Join-Path $Repo 'tools\vm'
. "$VmDir\common.ps1"
$Apps = 'C:\Projects\Language Switcher\vm-images\apps'
$out = Join-Path $Repo 'spikes\results\c-b3.jsonl'
function Rec($o) { ($o | ConvertTo-Json -Compress -Depth 6) | Add-Content $out -Encoding UTF8; "$($o.app): $($o.status) $($o.note)" }
$cred = Get-GuestCredential
$s = New-PSSession -VMName $VmName -Credential $cred
$free = Invoke-Command -Session $s { [math]::Round((Get-PSDrive C).Free/1GB,1) }
Rec ([ordered]@{ app='(диск ВМ)'; status='info'; note="свободно на C: $free ГБ перед установкой" })
# имя | файл | команда установки (в ВМ; {0} — путь установщика) | где искать exe для версии
$list = @(
 @{ app='Firefox';       file='Firefox-Setup-win64.exe';              cmd='"{0}" /S';                                        exe='C:\Program Files\Mozilla Firefox\firefox.exe' }
 @{ app='Notepad++';     file='npp.8.9.9.1.Installer.x64.exe';        cmd='"{0}" /S';                                        exe='C:\Program Files\Notepad++\notepad++.exe' }
 @{ app='Sublime Text';  file='sublime_text_build_4215_x64_setup.exe'; cmd='"{0}" /VERYSILENT /NORESTART /SUPPRESSMSGBOXES'; exe='C:\Program Files\Sublime Text\sublime_text.exe' }
 @{ app='KeePassXC';     file='KeePassXC-2.8.0-x64.msi';              cmd='msiexec /i "{0}" /qn /norestart';                 exe='C:\Program Files\KeePassXC\KeePassXC.exe' }
 @{ app='Kate';          file='kate-release_26.08-12840-windows-cl-msvc2022-x86_64.exe'; cmd='"{0}" /S';                       exe='C:\Program Files\Kate\bin\kate.exe' }
 @{ app='LibreOffice';   file='LibreOffice_26.8.3_Win_x86-64.msi';    cmd='msiexec /i "{0}" /qn /norestart';                 exe='C:\Program Files\LibreOffice\program\soffice.exe' }
 @{ app='Obsidian';      file='Obsidian-1.15.1.exe';                  cmd='"{0}" /S';                                        exe='C:\Users\tester\AppData\Local\Programs\Obsidian\Obsidian.exe' }
 @{ app='PyCharm 2025.3'; file='pycharm-2025.3.exe';                  cmd='"{0}" /S /D=C:\Program Files\JetBrains\PyCharm';  exe='C:\Program Files\JetBrains\PyCharm\bin\pycharm64.exe' }
)
foreach ($a in $list) {
  $src = Join-Path $Apps $a.file; $t0 = Get-Date
  $rec = [ordered]@{ app=$a.app; file=$a.file; at=$t0.ToString('s') }
  try {
    $sig = Get-AuthenticodeSignature $src
    if ($sig.Status -ne 'Valid') { $rec.status = 'пропущено'; $rec.note = "подпись не Valid: $($sig.Status)"; Rec $rec; continue }
    $rec.signature = "$($sig.Status); $($sig.SignerCertificate.Subject)"
    Invoke-Command -Session $s { New-Item -ItemType Directory -Force C:\ls\inst | Out-Null }
    Copy-Item -ToSession $s -Path $src -Destination C:\ls\inst\ -Force
    $r = Invoke-Command -Session $s -ArgumentList $a.cmd, $a.file, $a.exe -ScriptBlock {
      param($cmd, $file, $exe)
      $p = 'C:\ls\inst\' + $file; $line = $cmd -f $p
      $sw = [Diagnostics.Stopwatch]::StartNew()
      $pr = Start-Process cmd.exe -ArgumentList '/c', $line -Wait -PassThru -WindowStyle Hidden
      $sw.Stop()
      $v = if (Test-Path $exe) { (Get-Item $exe).VersionInfo } else { $null }
      Remove-Item $p -Force -EA SilentlyContinue
      @{ exit_code=$pr.ExitCode; seconds=[int]$sw.Elapsed.TotalSeconds; exe_exists=(Test-Path $exe); file_version=$v.FileVersion; product_version=$v.ProductVersion; free_gb=[math]::Round((Get-PSDrive C).Free/1GB,1) }
    }
    $rec.install = $r; $rec.exe = $a.exe
    $rec.status = if ($r.exe_exists -and ($r.exit_code -in 0,3010)) { 'установлено' } else { 'не установлено/проверить' }
  } catch { $rec.status = 'ошибка'; $rec.note = "$_" }
  Rec $rec
}
Remove-PSSession $s
