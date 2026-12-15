# Разведка 13 декабря (сборка 14aab07), не стенд: написано под снимок m4-apps.
# Program matrix, step B2: LibreOffice Writer (VM only). Documents: C:\ls\mx\doc-ru.odt, doc-en.odt (stand phrases).
. "$PSScriptRoot\mx-lib.ps1"
function Odt-Head([string]$path) {
  G { param($p) Add-Type -AssemblyName System.IO.Compression, System.IO.Compression.FileSystem
      $fs = [IO.File]::Open($p, 'Open', 'Read', 'ReadWrite'); $z = New-Object IO.Compression.ZipArchive($fs, [IO.Compression.ZipArchiveMode]::Read); try { $e = $z.GetEntry('content.xml'); $r = New-Object IO.StreamReader($e.Open(), [Text.Encoding]::UTF8); $x = $r.ReadToEnd(); $r.Close() } finally { $z.Dispose(); $fs.Dispose() }
      $all = (([regex]::Matches($x, '<text:p[^>]*>(.*?)</text:p>') | % { $_.Groups[1].Value -replace '<[^>]+>', '' }) -join '|'); "head [" + $all.Substring(0, [Math]::Min(8, $all.Length)) + "] tail [" + $all.Substring([Math]::Max(0, $all.Length - 12)) + "] length " + $all.Length } @($path)
}
Stop-LsAgent; Stop-Procs @('firefox', 'thunderbird', 'soffice.bin', 'soffice', 'QOwnNotes', 'msedge', 'chrome', 'KeePassXC'); Ensure-Other
$first = $true
foreach ($case in @(@{ doc = 'doc-ru'; lang = 'ru'; wrong = 'en' }, @{ doc = 'doc-en'; lang = 'en'; wrong = 'ru' })) {
  "=== Writer $($case.doc).odt: text $($case.lang), entered with $($case.wrong)"
  G { param($d) Copy-Item "C:\ls\mx\$d.odt" "C:\ls\mx\w-$d.odt" -Force } @($case.doc)
  Guest-Start 'C:\Program Files\LibreOffice\program\swriter.exe' "--norestore --nologo C:\ls\mx\w-$($case.doc).odt"; Start-Sleep 12
  $win = "w-$($case.doc).odt"; $f = Activate $win 800; "window: $(Fg-Line $f)"
  Mouse-Click 520 420; Start-Sleep -Milliseconds 600      # cursor into the document body
  Key-CtrlEnd; Start-Sleep -Milliseconds 300   # cursor to the end of the text, as the stand does in Notepad
  if ($first) { "start: $(Start-ChatAgent 'writer')"; "alive: $(Assert-ChatAlive $win)"; $first = $false }
  foreach ($i in 1..3) { $null = Mx-Entry $win $case.wrong "writer-$($case.lang)-$i"; Start-Sleep 1 }
  $null = Activate $win 600; Key-Ctrl 's'; Start-Sleep 3; $f = Fg; "after Ctrl+S front: $(Fg-Line $f)"
  if ($f.title -like '*Keep*' -or $f.title -notlike "*$win*") { Key-Enter; Start-Sleep 2; "pressed Enter on a dialog; front: $(Fg-Line (Fg))" }
  "file head after save: [$(Odt-Head "C:\ls\mx\w-$($case.doc).odt")]"
  $null = Activate $win 600; Key-AltF4; Start-Sleep 4; $f = Fg; "after close front: $(Fg-Line $f); soffice alive: $([bool](G { [bool](Get-Process soffice.bin -EA SilentlyContinue) }))"
}
"=== end"; End-Part @('soffice.bin', 'soffice')
$j = Join-Path $ResChat 'diag-mx-writer.jsonl'; $t = @(Get-Content $j); "journal: $($t.Count) lines, non-ASCII $(@($t | ? { $_ -match '[^\x00-\x7F]' }).Count), context $(@($t | ? { $_ -match '""ev"":""context' }).Count), late/not_switched/stall $(@($t | ? { $_ -match '""why"":""(late|not_switched)""|""ev"":""stall' }).Count)"
