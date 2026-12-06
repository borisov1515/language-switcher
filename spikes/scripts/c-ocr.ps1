# Раунд 3, B6 / С7: распознавание текста с экрана через WinRT Windows.Media.Ocr, БЕЗ нового кода на Rust. Запускается ВНУТРИ ВМ в интерактивной сессии
# (guest-ui.ps1 -Exe powershell.exe): снимок окна переднего плана делается в памяти (System.Drawing), на диск не сохраняется.
# Параметры: -Name метка; -Crop 'x,y,w,h' (пиксели от левого верхнего угла окна) или -CropFrac 'x,y,w,h' (доли размера окна, 0..1); пусто — всё окно; -Expected путь к UTF-8 файлу с известным текстом (для доли верных слов);
#            -Langs список языков распознавателя ('ru,en,uk,profile'); -Reps повторов распознавания; -ListOnly — только языки.
# Результат — JSON в C:\ls\ocr-last.json (UTF-8): список AvailableRecognizerLanguages, по каждому языку: создаётся ли распознаватель, время, текст, доля верных слов, признаки языка.
param([string]$Name = 'x', [string]$Crop = '', [string]$CropFrac = '', [string]$Expected = '', [string]$Langs = 'ru,en,uk,profile', [int]$Reps = 3, [switch]$ListOnly, [string]$Out = 'C:\ls\ocr-last.json')
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Runtime.WindowsRuntime
Add-Type -AssemblyName System.Drawing
$null = [Windows.Media.Ocr.OcrEngine, Windows.Foundation, ContentType=WindowsRuntime]
$null = [Windows.Media.Ocr.OcrResult, Windows.Foundation, ContentType=WindowsRuntime]
$null = [Windows.Graphics.Imaging.BitmapDecoder, Windows.Foundation, ContentType=WindowsRuntime]
$null = [Windows.Graphics.Imaging.SoftwareBitmap, Windows.Foundation, ContentType=WindowsRuntime]
$null = [Windows.Storage.Streams.InMemoryRandomAccessStream, Windows.Storage.Streams, ContentType=WindowsRuntime]
$null = [Windows.Storage.Streams.DataWriter, Windows.Storage.Streams, ContentType=WindowsRuntime]
$null = [Windows.Globalization.Language, Windows.Globalization, ContentType=WindowsRuntime]
Add-Type -TypeDefinition @'
using System; using System.Runtime.InteropServices;
public static class W32 {
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern int GetWindowText(IntPtr h, System.Text.StringBuilder s, int n);
}
'@
$null = [W32]::SetProcessDPIAware()
$asTask = ([System.WindowsRuntimeSystemExtensions].GetMethods() | ? { $_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1' })[0]
function Await($op, [Type]$t) { $task = $asTask.MakeGenericMethod($t).Invoke($null, @($op)); $null = $task.Wait(-1); $task.Result }

$langsAvail = @([Windows.Media.Ocr.OcrEngine]::AvailableRecognizerLanguages | % { $_.LanguageTag })
$res = [ordered]@{ name=$Name; at=(Get-Date).ToString('s'); available_recognizer_languages=$langsAvail }
if ($ListOnly) { [IO.File]::WriteAllText($Out, ($res | ConvertTo-Json -Depth 6), (New-Object Text.UTF8Encoding($false))); return }

# --- снимок окна переднего плана в памяти
$sw = [Diagnostics.Stopwatch]::StartNew()
$h = [W32]::GetForegroundWindow(); $rc = New-Object W32+RECT; $null = [W32]::GetWindowRect($h, [ref]$rc)
$sb = New-Object Text.StringBuilder 512; $null = [W32]::GetWindowText($h, $sb, 512)
$ww = $rc.R - $rc.L; $wh = $rc.B - $rc.T
$bmp = New-Object Drawing.Bitmap $ww, $wh
$g = [Drawing.Graphics]::FromImage($bmp); $g.CopyFromScreen($rc.L, $rc.T, 0, 0, (New-Object Drawing.Size $ww, $wh)); $g.Dispose()
if ($CropFrac) { $f = $CropFrac -split ',' | % { [double]::Parse($_, [Globalization.CultureInfo]::InvariantCulture) }; $Crop = ('{0},{1},{2},{3}' -f [int]([Math]::Round($f[0]*$ww)), [int]([Math]::Round($f[1]*$wh)), [int]([Math]::Round($f[2]*$ww)), [int]([Math]::Round($f[3]*$wh))) }
if ($Crop) { $c = $Crop -split ',' | % { [int]$_ }; $r = New-Object Drawing.Rectangle $c[0], $c[1], ([Math]::Min($c[2], $ww - $c[0])), ([Math]::Min($c[3], $wh - $c[1])); $b2 = $bmp.Clone($r, $bmp.PixelFormat); $bmp.Dispose(); $bmp = $b2 }
$ms = New-Object IO.MemoryStream; $bmp.Save($ms, [Drawing.Imaging.ImageFormat]::Png); $bytes = $ms.ToArray()
$res.window_title = $sb.ToString(); $res.window_rect = "$($rc.L),$($rc.T),$ww,$wh"; $res.image_size = "$($bmp.Width)x$($bmp.Height)"
$ras = New-Object Windows.Storage.Streams.InMemoryRandomAccessStream
$dw = New-Object Windows.Storage.Streams.DataWriter $ras; $dw.WriteBytes($bytes); $null = Await ($dw.StoreAsync()) ([uint32]); $ras.Seek(0)
$dec = Await ([Windows.Graphics.Imaging.BitmapDecoder]::CreateAsync($ras)) ([Windows.Graphics.Imaging.BitmapDecoder])
$sbmp = Await ($dec.GetSoftwareBitmapAsync()) ([Windows.Graphics.Imaging.SoftwareBitmap])
$res.capture_and_convert_ms = [int]$sw.ElapsedMilliseconds
$res.pixel_nonblack = $false; for ($x = 0; $x -lt $bmp.Width; $x += 17) { for ($y = 0; $y -lt $bmp.Height; $y += 17) { if (($bmp.GetPixel($x, $y).ToArgb() -band 0xFFFFFF) -ne 0) { $res.pixel_nonblack = $true; break } }; if ($res.pixel_nonblack) { break } }

# --- известный текст и признаки языка
function Norm([string]$s) { ($s.ToLower() -replace '[^\p{L}\p{N}\s]', ' ') -split '\s+' | ? { $_ } }
$expWords = if ($Expected -and (Test-Path $Expected)) { @(Norm ([IO.File]::ReadAllText($Expected, [Text.Encoding]::UTF8))) } else { @() }
$stopRu = 'и','в','не','на','я','что','это','как','да','мы','вы','он','она','они','по','с','к','у','о','же','бы','все','всё','так','тогда','можно','если','для','из','от','но','а','то'
$stopUk = 'і','й','в','не','на','я','що','це','як','так','ми','ви','він','вона','вони','по','з','до','у','о','же','би','все','тоді','можна','якщо','та','чи','але','дуже','для','від','то','а'
$stopEn = 'the','and','of','to','in','is','are','we','i','you','it','that','will','with','at','for','on','me','my','see','then','yes','still'
function Features([string]$text) {
  $w = @(Norm $text); $lat = ([regex]::Matches($text, '[A-Za-z]')).Count; $cyr = ([regex]::Matches($text, '[\u0400-\u04FF]')).Count
  $ruOnly = ([regex]::Matches($text.ToLower(), '[ыэъё]')).Count; $ukOnly = ([regex]::Matches($text.ToLower(), '[іїєґ]')).Count
  $sr = ($w | ? { $stopRu -contains $_ }).Count; $su = ($w | ? { $stopUk -contains $_ }).Count; $se = ($w | ? { $stopEn -contains $_ }).Count
  $guess = 'неопределённо'
  if (($lat + $cyr) -lt 10) { $guess = 'мало букв' }
  elseif ($lat -gt $cyr) { $guess = 'en' }
  elseif ($ukOnly -gt $ruOnly) { $guess = 'uk' }
  elseif ($ruOnly -gt $ukOnly) { $guess = 'ru' }
  elseif ($su -gt $sr) { $guess = 'uk' } elseif ($sr -gt $su) { $guess = 'ru' }
  [ordered]@{ words=$w.Count; latin_letters=$lat; cyrillic_letters=$cyr; ru_only_letters=$ruOnly; uk_only_letters=$ukOnly; stop_ru=$sr; stop_uk=$su; stop_en=$se; language_guess=$guess }
}
function Recall([string]$text) {
  if (-not $expWords.Count) { return $null }
  $pool = @{}; foreach ($w in (Norm $text)) { $pool[$w] = 1 + [int]$pool[$w] }
  $ok = 0; foreach ($w in $expWords) { if ($pool[$w] -gt 0) { $ok++; $pool[$w]-- } }
  [ordered]@{ expected_words=$expWords.Count; matched=$ok; recall=[math]::Round($ok / $expWords.Count, 3) }
}

$engines = @()
foreach ($l in ($Langs -split ',')) {
  $eng = $null; $err = $null
  try { $eng = if ($l -eq 'profile') { [Windows.Media.Ocr.OcrEngine]::TryCreateFromUserProfileLanguages() } else { [Windows.Media.Ocr.OcrEngine]::TryCreateFromLanguage((New-Object Windows.Globalization.Language $l)) } } catch { $err = "$_" }
  $o = [ordered]@{ lang=$l; created=($null -ne $eng); error=$err }
  if ($eng) {
    $o.recognizer_language = $eng.RecognizerLanguage.LanguageTag
    $times = @(); $text = ''; $lines = @()
    foreach ($i in 1..$Reps) { $t = [Diagnostics.Stopwatch]::StartNew(); $r = Await ($eng.RecognizeAsync($sbmp)) ([Windows.Media.Ocr.OcrResult]); $times += [int]$t.ElapsedMilliseconds; if ($i -eq 1) { $text = $r.Text; $lines = @($r.Lines | % { $_.Text }) } }
    $o.ms_first = $times[0]; $o.ms_all = $times; $o.ms_median = ($times | sort)[[int]($times.Count / 2)]
    $o.text = $text; $o.lines = $lines; $o.features = Features $text; $o.word_recall = Recall $text
  }
  $engines += $o
}
$res.engines = $engines
[IO.File]::WriteAllText($Out, ($res | ConvertTo-Json -Depth 8), (New-Object Text.UTF8Encoding($false)))
