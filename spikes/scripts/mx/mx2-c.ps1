# Замеры в LibreOffice Writer 13 декабря (сборка 14aab07), не стенд: написано под снимок m4-apps; запускать из этой папки (нужен mx-lib.ps1).
# Writer, 13 December, measurement c): long documents, entries with the program running (VM only, checkpoint m4-apps).
# -Phase c1: window and sidebar as they are; c2: window maximised, sidebar closed; -Kind mono (text import, Liberation Mono 10 pt)
# or serif (flat ODT with the default paragraph style).
param([string]$Phase = 'c1', [string]$Kind = 'mono', [int]$DocRepeat = 6, [string[]]$Order = @('ru', 'en'), [switch]$AgentPerCase)
. "$PSScriptRoot\mx-lib.ps1"
function MQ([string]$a) { & "$VmDir\guest-ui.ps1" -Exe 'powershell.exe' -Arguments "-NoProfile -ExecutionPolicy Bypass -File C:\ls\mx\q\mxq.ps1 $a" -Wait -TimeoutSec 120 }
function FocT { $o = & "$VmDir\guest-ui.ps1" -Exe 'C:\ls\ls-spike.exe' -Arguments 'read' -Wait; $j = try { "$o" | ConvertFrom-Json } catch { $null }; "type=$($j.control_type) class=[$($j.class)] name_len=$("$($j.name)".Length) text_len=$("$($j.text)".Length)" }
function Shot-Rect([int[]]$inp, [int[]]$win, [int]$scale = 100) {
  $ih = $inp[3] - $inp[1]; $iw = $inp[2] - $inp[0]; $wh = $win[3] - $win[1]; $ww = $win[2] - $win[0]
  if (-not ($ih * 100 -ge $wh * 40)) {
    $l = $inp[0]; $r = $inp[2]; if ($iw -lt 240 * $scale / 100) { $cx = [int](($inp[0] + $inp[2]) / 2); $l = $cx - 320 * $scale / 100; $r = $cx + 320 * $scale / 100 }
    return [pscustomobject]@{ branch = 'above the element'; rect = @([Math]::Max($l, $win[0]), [Math]::Max($inp[1] - 400 * $scale / 100, $win[1]), [Math]::Min($r, $win[2]), [Math]::Min($inp[1], $win[3])) }
  }
  if (($iw * $ih) * 10 -lt ($ww * $wh) * 9) { return [pscustomobject]@{ branch = 'the element itself'; rect = $inp } }
  [pscustomobject]@{ branch = 'window part'; rect = @(($win[0] + [int]($ww * 30 / 100)), ($win[1] + [int]($wh * 12 / 100)), $win[2], ($win[1] + [int]($wh * 90 / 100))) }
}
function Rect-Of([string]$text, [string]$prefix) { $m = [regex]::Match($text, [regex]::Escape($prefix) + '.*?rect=(-?\d+),(-?\d+),(-?\d+),(-?\d+)'); if ($m.Success) { @([int]$m.Groups[1].Value, [int]$m.Groups[2].Value, [int]$m.Groups[3].Value, [int]$m.Groups[4].Value) } }
function Odt-Tail([string]$path) {
  G { param($p) Add-Type -AssemblyName System.IO.Compression, System.IO.Compression.FileSystem
      $fs = [IO.File]::Open($p, 'Open', 'Read', 'ReadWrite'); $z = New-Object IO.Compression.ZipArchive($fs, [IO.Compression.ZipArchiveMode]::Read)
      try { $x = @{}; foreach ($n in 'content.xml', 'settings.xml') { $r = New-Object IO.StreamReader($z.GetEntry($n).Open(), [Text.Encoding]::UTF8); $x[$n] = $r.ReadToEnd(); $r.Close() } } finally { $z.Dispose(); $fs.Dispose() }
      $ps = @([regex]::Matches($x['content.xml'], '<text:p[^>]*>(.*?)</text:p>') | % { $_.Groups[1].Value -replace '<[^>]+>', '' }); $all = $ps -join ''
      "paragraphs $($ps.Count), characters $($all.Length), last 4 characters [" + $all.Substring([Math]::Max(0, $all.Length - 4)) + "], zoom " + [regex]::Match($x['settings.xml'], 'config:name="ZoomFactor"[^>]*>(\d+)<').Groups[1].Value } @($path)
}
Stop-LsAgent; Stop-Procs @('firefox', 'thunderbird', 'soffice.bin', 'soffice', 'QOwnNotes', 'msedge', 'chrome', 'KeePassXC'); Ensure-Other
# documents: the stand's phrases repeated
foreach ($l in 'ru', 'en') {
  $lines = @(); foreach ($i in 1..$DocRepeat) { $lines += ($DocText[$l] -split "`n") }
  if ($Kind -eq 'mono') {
    G { param($l, $lines) [IO.File]::WriteAllText("C:\ls\mx\long-$l.txt", ($lines -join "`r`n") + "`r`n", (New-Object Text.UTF8Encoding($true))) } @($l, $lines)
  } else {
    $esc = $lines | % { '<text:p>' + [Security.SecurityElement]::Escape($_) + '</text:p>' }
    $fodt = '<?xml version="1.0" encoding="UTF-8"?><office:document xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" office:version="1.3" office:mimetype="application/vnd.oasis.opendocument.text"><office:body><office:text>' + ($esc -join '') + '</office:text></office:body></office:document>'
    G { param($l, $x) [IO.File]::WriteAllText("C:\ls\mx\serif-$l.fodt", $x, (New-Object Text.UTF8Encoding($false))) } @($l, $fodt)
  }
}
if ($Kind -eq 'mono') { G { $p = Start-Process 'C:\Program Files\LibreOffice\program\soffice.exe' -ArgumentList '--headless', '--norestore', '--infilter="Text (encoded):UTF8,CRLF,,,"', '--convert-to', 'odt', '--outdir', 'C:\ls\mx', 'C:\ls\mx\long-ru.txt', 'C:\ls\mx\long-en.txt' -Wait -PassThru; "convert exit $($p.ExitCode)" } }
else { G { $p = Start-Process 'C:\Program Files\LibreOffice\program\soffice.exe' -ArgumentList '--headless', '--norestore', '--convert-to', 'odt', '--outdir', 'C:\ls\mx', 'C:\ls\mx\serif-ru.fodt', 'C:\ls\mx\serif-en.fodt' -Wait -PassThru; "convert exit $($p.ExitCode)" } }
$base = if ($Kind -eq 'mono') { 'long' } else { 'serif' }
$first = $true
foreach ($case in @($Order | % { @{ lang = $_; wrong = $(if ($_ -eq 'ru') { 'en' } else { 'ru' }) } })) {
  $name = "$Phase-$base-$($case.lang).odt"
  "=== $Phase, $Kind, text $($case.lang) ($($DocRepeat * 4) lines), entered with $($case.wrong): $name"
  G { param($s, $d) Copy-Item "C:\ls\mx\$s" "C:\ls\mx\$d" -Force } @("$base-$($case.lang).odt", $name)
  Guest-Start 'C:\Program Files\LibreOffice\program\swriter.exe' "--norestore --nologo C:\ls\mx\$name"; Start-Sleep 12
  $f = Activate $name 800; "window: $(Fg-Line $f)"
  if ($Phase -eq 'c2' -and $first) {
    $g0 = (MQ 'geo') -join "`n"; $null = Activate $name 500
    if ($g0 -match 'zoomed=False') { Send-Scan ([byte[]](0xE0,0x5B,0xE0,0x48,0xE0,0xC8,0xE0,0xDB)); Start-Sleep -Milliseconds 900; "sent Win+Up to maximise" }
    $t0 = (MQ 'tree -Depth 2') -join "`n"; $null = Activate $name 500
    $side0 = @([regex]::Matches($t0, '(?m)^    d2 type=50025 .*?rect=(\d+),(\d+),(\d+),(\d+) size=(\d+)x(\d+) children=1') | % { $_.Groups[5].Value }) -join ','
    "second-level panes with one child before Ctrl+F5 (width): $side0"
    Send-Scan ([byte[]](0x1D,0x3F,0xBF,0x9D)); Start-Sleep -Milliseconds 1200; "sent Ctrl+F5 (View > Sidebar)"
    $t1 = ((MQ 'tree -Depth 3') -join "`n"); $null = Activate $name 500
    ($t1 -split "`n" | ? { $_ -match '^\s*d[0-3] ' } | % { ($_ -replace ' fw=\S* ', ' ' -replace ' hwnd=\d+ hasfocus=\d', '').TrimEnd() })
  }
  Key-CtrlEnd; Start-Sleep -Milliseconds 500
  if ($AgentPerCase) { if ($script:DiagName) { Stop-LsAgent; Save-Diag }; "start (program started after this Writer window): $(Start-ChatAgent "writer-$Phase-$base-$($case.lang)")"; "alive: $(Assert-ChatAlive $name)"; $first = $false }
  elseif ($first) { "start: $(Start-ChatAgent "writer-$Phase-$base")"; "alive: $(Assert-ChatAlive $name)"; $first = $false }
  # geometry and the recogniser over the program's rectangle, focus brought to the paragraph by an Alt+Tab round
  $null = Activate 'pages' 500; Key-AltTab; Start-Sleep -Milliseconds 1500
  $geo = (MQ 'geo') -join "`n"; ($geo -split "`n" | ? { $_ -match '^(screen|foreground|uia focus:|up )' } | % { ($_ -replace ' fw=\S* ', ' ' -replace ' hwnd=\d+ hasfocus=\d', '').TrimEnd() })
  if ($geo -match 'uia focus: type=50025') {
    $inp = Rect-Of $geo 'uia focus:'; $cl = [regex]::Match($geo, 'client_rect=(-?\d+),(-?\d+),(-?\d+),(-?\d+)'); $winr = @(1..4 | % { [int]$cl.Groups[$_].Value }); $shot = Shot-Rect $inp $winr 100
    "program rectangle: $($shot.branch): $($shot.rect -join ',') size=$($shot.rect[2] - $shot.rect[0])x$($shot.rect[3] - $shot.rect[1])"
    $doc = Rect-Of $geo 'up 1: type=50030'
    $o = (MQ "ocr -L $($shot.rect[0]) -T $($shot.rect[1]) -R $($shot.rect[2]) -B $($shot.rect[3])") -join "`n"
    $ls = @([regex]::Matches($o, 'line top=(\d+) left=(\d+) height=(\d+) width=(\d+) words=(\d+) latin=(\d+) cyrillic=(\d+)') | % { [pscustomobject]@{ top = [int]$_.Groups[1].Value; h = [int]$_.Groups[3].Value; lat = [int]$_.Groups[6].Value; cyr = [int]$_.Groups[7].Value } })
    $in = @($ls | ? { $doc -and $_.top -ge $doc[1] }); $out = @($ls | ? { -not $doc -or $_.top -lt $doc[1] })
    "recogniser over that rectangle: lines $($ls.Count); above the document element (panels): lines $($out.Count), latin $(($out | Measure-Object lat -Sum).Sum), cyrillic $(($out | Measure-Object cyr -Sum).Sum); inside the document element: lines $($in.Count), latin $(($in | Measure-Object lat -Sum).Sum), cyrillic $(($in | Measure-Object cyr -Sum).Sum), line heights $((($in | % h | Sort-Object -Unique) -join ','))"
    "   tops of panel lines: $((($out | % { "$($_.top):$($_.lat)/$($_.cyr)" }) -join ' '))"
  } else { "focus is not on a paragraph (see the line above); rectangle not computed" }
  foreach ($i in 1..3) { $null = Mx-Entry $name $case.wrong "writer-$Phase-$base-$($case.lang)-$i"; Start-Sleep 1 }
  $null = Activate $name 600; Key-Ctrl 's'; Start-Sleep 3; $f = Fg; if ($f.title -notlike "*$name*") { "a dialog after Ctrl+S: $(Fg-Line $f); pressing Enter"; Key-Enter; Start-Sleep 2 }
  "file after save: $(Odt-Tail "C:\ls\mx\$name")"
  $null = Activate $name 600; Key-AltF4; Start-Sleep 4; "after close: front $((Fg).exe); soffice alive: $([bool](G { [bool](Get-Process soffice.bin -EA SilentlyContinue) }))"
}
"=== end"; End-Part @('soffice.bin', 'soffice')
$j = Get-ChildItem $ResChat -Filter "diag-mx-writer-$Phase-$base*.jsonl" | % FullName; $t = @(Get-Content $j); "journal: $($t.Count) lines, non-ASCII $(@($t | ? { $_ -match '[^\x00-\x7F]' }).Count), context $(@($t | ? { $_ -match '""ev"":""context' }).Count), late/not_switched/stall $(@($t | ? { $_ -match '""why"":""(late|not_switched)""|""ev"":""stall' }).Count)"
