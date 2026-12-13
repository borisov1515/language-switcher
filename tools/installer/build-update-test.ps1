#!/usr/bin/env pwsh
# Сборка для проверки обновлений по воздуху (ADR-045, FR-24): готовит всё, что нужно
# test-update.ps1.
#
# Обычная сборка обновляться не умеет: в ней нет адреса и ключа. Здесь программа собирается
# ещё раз, с пробным ключом и адресом на этом же компьютере (http://127.0.0.1). Такая сборка
# годится только для проверки: её ключ создаётся здесь же и никуда не сохраняется. После
# скрипта в target\release лежит пробная программа, поэтому в CI этот шаг идёт после выгрузки
# настоящих артефактов.
#
# В папке -Out получаются:
#   Typoglot_<версия>_x64-setup.exe          «старая» версия, которую ставит проверка;
#   Typoglot_999.0.0_x64-setup.exe           «новая» версия (та же программа с другим номером);
#   sig/good.sig                             верная подпись новой версии;
#   sig/wrong-key.sig                        подпись другим ключом;
#   sig/wrong-version.sig                    верный ключ, но подписана другая версия.
#
#   pwsh tools/installer/build-update-test.ps1 -Out target/update-test
param(
    [Parameter(Mandatory)][string]$Out,
    [int]$Port = 8765,
    [string]$UpgradeVersion = '999.0.0',
    [string]$Cli = '@tauri-apps/cli@2.13.0'
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

$root = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
$app = Join-Path $root 'app'
$bundle = Join-Path $root 'target\release\bundle\nsis'
New-Item -ItemType Directory -Path $Out -Force | Out-Null
$Out = (Resolve-Path $Out).Path
$keys = Join-Path $Out 'keys'
$sig = Join-Path $Out 'sig'
foreach ($dir in $keys, $sig) {
    if (Test-Path -LiteralPath $dir) { Remove-Item -LiteralPath $dir -Recurse -Force }
    New-Item -ItemType Directory -Path $dir | Out-Null
}
# Пароль пробных ключей. Не пустой: пустой аргумент теряется по дороге через npx.cmd.
$password = 'update-test'

function Tauri([string[]]$arguments) {
    & npx --yes $Cli @arguments
    if ($LASTEXITCODE -ne 0) { throw "tauri $($arguments -join ' '): код $LASTEXITCODE" }
}
# Имя не «Cargo»: PowerShell не различает регистр, и функция вызвала бы саму себя.
function CargoRun([string[]]$arguments) {
    & cargo.exe @arguments
    if ($LASTEXITCODE -ne 0) { throw "cargo $($arguments -join ' '): код $LASTEXITCODE" }
}

Push-Location $app
try {
    Write-Host '== пробные ключи'
    Tauri @('signer', 'generate', '--ci', '-p', $password, '-w', (Join-Path $keys 'good.key'))
    Tauri @('signer', 'generate', '--ci', '-p', $password, '-w', (Join-Path $keys 'other.key'))
    $pubkey = (Get-Content -LiteralPath (Join-Path $keys 'good.key.pub') -Raw).Trim()

    # Обе версии собираются по-настоящему: у «новой» другой номер и внутри программы, иначе
    # после обновления она снова сочла бы себя старой. Добавка к настройкам сборки передаётся
    # через TAURI_CONFIG: её читает и скрипт сборки Tauri, и сама программа при компиляции.
    function Build([string]$version, [string[]]$bundleArguments) {
        $config = @{ plugins = @{ updater = @{
                    pubkey                             = $pubkey
                    endpoints                          = @("http://127.0.0.1:$Port/latest.json")
                    dangerousInsecureTransportProtocol = $true
                } } }
        if ($version) { $config.version = $version }
        $env:TAURI_CONFIG = $config | ConvertTo-Json -Depth 5 -Compress
        try {
            CargoRun @('build', '--release', '-p', 'typoglot')
        } finally {
            Remove-Item Env:TAURI_CONFIG
        }
        $built = [Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes((Join-Path $root 'target\release\typoglot.exe')))
        if (-not $built.Contains("127.0.0.1:$Port/latest.json")) {
            Write-Warning 'В собранной программе не видно адреса пробного сервера: раздел «Обновления» может не появиться.'
        }
        Tauri (@('bundle', '--bundles', 'nsis') + $bundleArguments)
    }
    if (Test-Path -LiteralPath $bundle) { Remove-Item -LiteralPath $bundle -Recurse -Force }
    Write-Host '== старая версия: с пробным ключом и адресом на этом компьютере'
    Build '' @()
    Write-Host "== новая версия $UpgradeVersion"
    Build $UpgradeVersion @('--config', '../tools/installer/upgrade-test.conf.json')
} finally {
    Pop-Location
}

Get-ChildItem -LiteralPath $Out -Filter 'Typoglot_*_x64-setup.exe' | Remove-Item -Force
$made = @(Get-ChildItem -LiteralPath $bundle -Filter 'Typoglot_*_x64-setup.exe')
if ($made.Count -ne 2) { throw "Ждали два установщика в $bundle, найдено: $($made.Count)" }
$made | Copy-Item -Destination $Out
$new = Join-Path $Out "Typoglot_${UpgradeVersion}_x64-setup.exe"
if (-not (Test-Path -LiteralPath $new)) { throw "Нет установщика новой версии: $new" }

# Подпись кладётся рядом с файлом под именем <файл>.sig: после каждой подписи переносим её.
function Sign([string]$key, [string]$version, [string]$name) {
    Push-Location $app
    try {
        Tauri @('signer', 'sign', '-f', (Join-Path $keys $key), '-p', $password, '--app-version', $version, $new)
    } finally {
        Pop-Location
    }
    Move-Item -LiteralPath "$new.sig" -Destination (Join-Path $sig $name) -Force
}
Write-Host '== подписи: верная, другим ключом, от другой версии'
Sign 'good.key' $UpgradeVersion 'good.sig'
Sign 'other.key' $UpgradeVersion 'wrong-key.sig'
Sign 'good.key' '1.0.0' 'wrong-version.sig'

Get-ChildItem -LiteralPath $Out -Recurse -File | ForEach-Object { Write-Host ("{0,10}  {1}" -f $_.Length, $_.FullName.Substring($Out.Length + 1)) }
