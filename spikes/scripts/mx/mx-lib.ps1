# Разведка 13 декабря (сборка 14aab07), не стенд: написано под снимок m4-apps.
# Program-matrix reconnaissance (VM LS-Test only). Loads the helpers of the stand without running the stand:
# all functions and setup statements of chat-vm.ps1 (lines 87..1012) are taken from its syntax tree as they are.
# Usage: . "$PSScriptRoot\mx-lib.ps1"   (needs the VM running with the user session up)
$MxDir = $PSScriptRoot
$StandScripts = 'C:\Projects\Language Switcher\wt-f2\spikes\scripts'
# parameters of chat-vm.ps1 that its functions read
$Parts = @(); $Browsers = @('edge', 'chrome'); $Reps = 3; $Tag = 'mx'; $PauseMs = 400; $InfoPauses = @(); $Cycle = @('ru', 'uk', 'en')
$ColdStarts = 0; $ImmVariants = @(); $WinSet = @(); $Hotkey = 'auto'; $EditorPauseMs = 800; $LoadClicks = 0; $Seed = 1
$ExtraAgentArgs = ''; $AgentCommit = '14aab07'; $CopyAgent = ''; $Restore = $false; $Finish = $false; $Snapshot = 'm3-pre'
$CloseVscToast = $false; $VscExplorer = $false; $App = 'C:\ls\app\typoglot.exe'; $CopyApp = ''; $WordReps = 0
$gen = Join-Path $MxDir 'mx-chat-gen.ps1'
$tok = $null; $err = $null
$ast = [System.Management.Automation.Language.Parser]::ParseFile((Join-Path $StandScripts 'chat-vm.ps1'), [ref]$tok, [ref]$err)
$body = ($ast.EndBlock.Statements | Where-Object { $_.Extent.StartLineNumber -ge 87 -and $_.Extent.EndLineNumber -le 1012 } | ForEach-Object { $_.Extent.Text }) -join "`r`n"
$body = $body.Replace('$PSScriptRoot', $StandScripts)
[IO.File]::WriteAllText($gen, $body, (New-Object Text.UTF8Encoding($true)))
. $gen
$ResChat = Join-Path $MxDir 'mx-results'; New-Item -ItemType Directory -Force $ResChat | Out-Null
$script:LayoutMode = 'global'
Start-Helper

# --- own helpers
function Fg { (Ui @('fg'))[0] }
function Fg-Line($f) { "exe=$($f.exe) layout=$($f.layout) class=$($f.class) focus=$($f.focus_class)$($f.focus) title=[$($f.title)]" }
function Guest-Start([string]$exe, [string]$arguments = '') { & "$VmDir\guest-ui.ps1" -Exe $exe -Arguments $arguments }
function Cx-Line($c) { "status=$($c.status) why=$($c.why) cause=$($c.cause) src=$($c.src) lang=$($c.lang) cur=$($c.cur) outcome=$($c.outcome) letters=$($c.letters) mix=[$($c.mix -join ',')] ms=$($c.ms) screen_ms=$($c.screen_ms) nodes=$($c.nodes) kind=$($c.kind) trace=$($c.trace) err=$($c.err) late=$($c.late) wait_ms=$($c.wait_ms) app=$($c.app) ok=$($c.ok)" }
# One entry: foreign layout while focus is in Explorer, real Alt+Tab into the window, 1 s, probe key 0x1F.
function Mx-Entry([string]$win, [string]$wrongLang, [string]$label) {
  $a = Activate $win 600
  if ($a.title -notlike "*$($win.Trim('"'))*") { Write-Host "ENTRY $label`: window '$win' does not come forward (front: $(Fg-Line $a))"; return $null }
  $pre = Set-OutsideLayout $Klid[$wrongLang]; $null = Diag-Take
  Key-AltTab; Start-Sleep -Milliseconds 1000
  $f1 = Fg; Key-Probe; Start-Sleep -Milliseconds 500
  $f2 = Fg; $dg = Diag-Take
  Write-Host "ENTRY $label`: outside=$($LangOf[[string]$pre.layout]) -> after 1 s: $($LangOf[[string]$f1.layout]) ($($f1.layout)); after key: $($LangOf[[string]$f2.layout]); $(Fg-Line $f1)"
  foreach ($c in @($dg.ctx)) { Write-Host "   ctx: $(Cx-Line $c)" }
  if (@($dg.other).Count) { Write-Host "   other: $(@($dg.other) -join ' ')" }
  [pscustomobject]@{ before = $pre; after = $f1; after_key = $f2; ctx = @($dg.ctx); other = @($dg.other) }
}
