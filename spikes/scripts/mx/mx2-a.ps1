# Замеры в LibreOffice Writer 13 декабря (сборка 14aab07), не стенд: написано под снимок m4-apps; запускать из этой папки (нужен mx-lib.ps1).
# Writer, 13 December, measurements a), b), d), e) on checkpoint m4-apps (VM only). Program is not running here.
param([string]$Win = 'g-doc-ru.odt', [switch]$SkipFocusTries)
. "$PSScriptRoot\mx-lib.ps1"
function MQ([string]$a) { & "$VmDir\guest-ui.ps1" -Exe 'powershell.exe' -Arguments "-NoProfile -ExecutionPolicy Bypass -File C:\ls\mx\q\mxq.ps1 $a" -Wait -TimeoutSec 120 }
function FocT { $o = & "$VmDir\guest-ui.ps1" -Exe 'C:\ls\ls-spike.exe' -Arguments 'read' -Wait; $j = try { "$o" | ConvertFrom-Json } catch { $null }; "type=$($j.control_type) class=[$($j.class)] name_len=$("$($j.name)".Length) text_len=$("$($j.text)".Length)" }
# the program's rule for a focused element of unknown kind (nearby::screen_shot, branch "blind")
function Shot-Rect([int[]]$inp, [int[]]$win, [int]$scale = 100) {
  $ih = $inp[3] - $inp[1]; $iw = $inp[2] - $inp[0]; $wh = $win[3] - $win[1]; $ww = $win[2] - $win[0]
  $tall = ($ih * 100 -ge $wh * 40)
  if (-not $tall) {
    $l = $inp[0]; $r = $inp[2]; if ($iw -lt 240 * $scale / 100) { $cx = [int](($inp[0] + $inp[2]) / 2); $l = $cx - 320 * $scale / 100; $r = $cx + 320 * $scale / 100 }
    $t = $inp[1] - 400 * $scale / 100
    $rc = @([Math]::Max($l, $win[0]), [Math]::Max($t, $win[1]), [Math]::Min($r, $win[2]), [Math]::Min($inp[1], $win[3]))
    return [pscustomobject]@{ branch = 'above the element (element is not tall: height below 40 % of the window)'; rect = $rc }
  }
  if (($iw * $ih) * 10 -lt ($ww * $wh) * 9) { return [pscustomobject]@{ branch = 'the element itself (tall, under 90 % of the window area)'; rect = $inp } }
  [pscustomobject]@{ branch = 'window without left 30 %, top 12 %, bottom 10 %'; rect = @(($win[0] + [int]($ww * 30 / 100)), ($win[1] + [int]($wh * 12 / 100)), $win[2], ($win[1] + [int]($wh * 90 / 100))) }
}
function Rect-Of([string]$text, [string]$prefix) { $m = [regex]::Match($text, [regex]::Escape($prefix) + '.*?rect=(-?\d+),(-?\d+),(-?\d+),(-?\d+)'); if ($m.Success) { @([int]$m.Groups[1].Value, [int]$m.Groups[2].Value, [int]$m.Groups[3].Value, [int]$m.Groups[4].Value) } }
function Focus-Para { $null = Activate 'pages' 500; Key-AltTab; Start-Sleep -Milliseconds 1200 }

$f = Activate $Win 800; "window: $(Fg-Line $f)"
if (-not $SkipFocusTries) {
  "=== d) focused element after Alt+Tab into Writer, no key (read by ls-spike about 1 s after the switch)"
  foreach ($i in 1..3) { $null = Activate 'pages' 500; Key-AltTab; Start-Sleep -Milliseconds 700; "try $i`: $(FocT)" }
  Mouse-Click 520 420; Start-Sleep -Milliseconds 800; "after a mouse click below the text (520,420), no key: $(FocT)"
  Mouse-Click 400 345; Start-Sleep -Milliseconds 800; "after a mouse click on the text (400,345), no key: $(FocT)"
  Mouse-Click 520 420; Start-Sleep -Milliseconds 800; "after a mouse click below the text again: $(FocT)"
  Key-CtrlEnd; Start-Sleep -Milliseconds 500; "after Ctrl+End: $(FocT)"
}
"=== a) geometry"
Focus-Para; $geo = (MQ 'geo') -join "`n"; $geo
if ($geo -notmatch 'uia focus: type=50025') { "focus is not on the document element; one more Alt+Tab round"; Focus-Para; $geo = (MQ 'geo') -join "`n"; $geo }
$inp = Rect-Of $geo 'uia focus:'; $cl = [regex]::Match($geo, 'client_rect=(-?\d+),(-?\d+),(-?\d+),(-?\d+)'); $winr = @(1..4 | % { [int]$cl.Groups[$_].Value })
$shot = Shot-Rect $inp $winr 100
"program rectangle: branch = $($shot.branch); rect = $($shot.rect -join ',') size=$($shot.rect[2] - $shot.rect[0])x$($shot.rect[3] - $shot.rect[1])"
"--- tree"; $tree = (MQ 'tree -Depth 4') -join "`n"; $tree
$doc = Rect-Of $tree 'type=50030'
"=== e) MSAA"; MQ 'msaa'
"=== b) recogniser over the program's rectangle"; MQ "ocr -L $($shot.rect[0]) -T $($shot.rect[1]) -R $($shot.rect[2]) -B $($shot.rect[3])"
"=== b) recogniser over the document element alone ($($doc -join ','))"; MQ "ocr -L $($doc[0]) -T $($doc[1]) -R $($doc[2]) -B $($doc[3])"
"=== font and zoom (from the saved file)"
$null = Activate $Win 500; Key-Ctrl 's'; Start-Sleep 3; "front after Ctrl+S: $((Fg).title)"
G { param($p) Add-Type -AssemblyName System.IO.Compression, System.IO.Compression.FileSystem
    $fs = [IO.File]::Open($p, 'Open', 'Read', 'ReadWrite'); $z = New-Object IO.Compression.ZipArchive($fs, [IO.Compression.ZipArchiveMode]::Read)
    try { $x = @{}; foreach ($n in 'settings.xml', 'styles.xml', 'content.xml') { $r = New-Object IO.StreamReader($z.GetEntry($n).Open(), [Text.Encoding]::UTF8); $x[$n] = $r.ReadToEnd(); $r.Close() } } finally { $z.Dispose(); $fs.Dispose() }
    $zf = [regex]::Match($x['settings.xml'], 'config:name="ZoomFactor"[^>]*>(\d+)<').Groups[1].Value; $zt = [regex]::Match($x['settings.xml'], 'config:name="ZoomType"[^>]*>(\d+)<').Groups[1].Value
    $ps = [regex]::Match($x['content.xml'], '<text:p text:style-name="([^"]+)"').Groups[1].Value
    $sizes = ([regex]::Matches($x['styles.xml'] + $x['content.xml'], 'style:name="([^"]+)"[^>]*>(?:(?!</style:style>).)*?fo:font-size="([^"]+)"') | % { $_.Groups[1].Value + '=' + $_.Groups[2].Value } | Select-Object -Unique) -join '; '
    $fonts = ([regex]::Matches($x['styles.xml'] + $x['content.xml'], 'style:name="([^"]+)"[^>]*>(?:(?!</style:style>).)*?style:font-name="([^"]+)"') | % { $_.Groups[1].Value + '=' + $_.Groups[2].Value } | Select-Object -Unique) -join '; '
    "ZoomFactor=$zf ZoomType=$zt; paragraph style of the text: $ps; font sizes by style: $sizes; fonts by style: $fonts; paragraphs: $(([regex]::Matches($x['content.xml'], '<text:p[ >]')).Count)" } @("C:\ls\mx\$Win")
