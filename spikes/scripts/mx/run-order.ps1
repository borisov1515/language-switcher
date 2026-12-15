# Запуск опытов mx-order.ps1 (только ВМ LS-Test): восстановить снимок m4-apps, дождаться сессии пользователя, выполнить
# опыты, весь вывод в run-<имя>.log в папке результатов. -Finish: в конце вернуть ВМ на снимок m3-pre и выключить её.
param([string]$Name = 'order', [string[]]$Modes = @('a'), [int]$Reps = 3, [string]$Interop = '', [string]$Build = '', [string]$Prefix = '', [string]$Doc = 'ru', [switch]$LangCheck, [switch]$NoRestore, [switch]$Finish)
$out = (New-Item -ItemType Directory -Force (Join-Path $PSScriptRoot '..\..\results\chat-vm\mx-writer-order')).FullName
$log = Join-Path $out "run-$Name.log"
$env:LS_VM_ROOT = 'C:\Projects\Language Switcher\vm-data'; $vmd = (Resolve-Path (Join-Path $PSScriptRoot '..\..\..\tools\vm')).Path
try {
  & {
    "run $Name, modes $($Modes -join ','), reps $Reps, started $((Get-Date).ToUniversalTime().ToString('s'))Z"
    if (-not $NoRestore) {
      & "$vmd\checkpoint.ps1" -Restore m4-apps
      . "$vmd\common.ps1"; $ready = $false; $t0 = Get-Date
      while (-not $ready -and ((Get-Date) - $t0).TotalSeconds -lt 300) {
        try { $ready = [bool](Invoke-Command -VMName $VmName -Credential (Get-GuestCredential) -ErrorAction Stop -ScriptBlock { [bool](Get-Process explorer -ErrorAction SilentlyContinue) }) } catch { $ready = $false }
        if (-not $ready) { Start-Sleep 5 }
      }
      "guest ready: $ready"; Start-Sleep 10
    }
    $a = @{ Modes = $Modes; Reps = $Reps; Out = $out }; if ($Interop) { $a.Interop = $Interop }; if ($Build) { $a.Build = $Build }; if ($Prefix) { $a.Prefix = $Prefix }; $a.Doc = $Doc; if ($LangCheck) { $a.LangCheck = $true }
    & "$PSScriptRoot\mx-order.ps1" @a *>&1
  } *>&1 | ForEach-Object { "$_" } | Out-File -Encoding utf8 $log
  "LAUNCHER: script returned $((Get-Date).ToUniversalTime().ToString('s'))Z" | Out-File -Encoding utf8 -Append $log
} catch { "LAUNCHER: script threw: $($_.Exception.Message) at $($_.InvocationInfo.ScriptLineNumber)" | Out-File -Encoding utf8 -Append $log }
if ($Finish) {
  & "$vmd\checkpoint.ps1" -Restore m3-pre *>&1 | Out-File -Encoding utf8 -Append $log
  Stop-VM -Name 'LS-Test' -TurnOff -Force -ErrorAction SilentlyContinue
  "LAUNCHER: VM restored to m3-pre and turned off; state $((Get-VM -Name 'LS-Test').State)" | Out-File -Encoding utf8 -Append $log
}
