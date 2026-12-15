# Замеры в LibreOffice Writer 13 декабря, не стенд: выполняется в гостевой системе. Рядом нужен Interop.UIA.dll — сборка взаимодействия для
# UIAutomationCore.dll (делается на месте через TypeLibConverter, в репозиторий не положена).
# Measurements inside the guest (interactive session): geometry, UI Automation, MSAA, Windows recogniser.
# Prints numbers, coordinates, types and class names only. No recognised or document text is printed or saved.
param([string]$Mode = 'geo', [int]$L = 0, [int]$T = 0, [int]$R = 0, [int]$B = 0, [int]$Depth = 3)
$ErrorActionPreference = 'Stop'
$here = Split-Path -Parent $MyInvocation.MyCommand.Path
$src = @'
using System; using System.Text; using System.Collections.Generic; using System.Runtime.InteropServices; using UIA; using IAccessible = Accessibility.IAccessible;
[ComImport, Guid("6d5140c1-7436-11ce-8034-00aa006009fa"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
public interface IOleServiceProvider { [PreserveSig] int QueryService(ref Guid sid, ref Guid riid, out IntPtr ppv); }
public static class Q {
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
  [StructLayout(LayoutKind.Sequential)] public struct POINT { public int X, Y; }
  [StructLayout(LayoutKind.Sequential)] public struct GUITHREADINFO { public int cbSize; public int flags; public IntPtr hwndActive, hwndFocus, hwndCapture, hwndMenuOwner, hwndMoveSize, hwndCaret; public RECT rcCaret; }
  [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] static extern bool GetClientRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] static extern bool ClientToScreen(IntPtr h, ref POINT p);
  [DllImport("user32.dll")] static extern uint GetDpiForWindow(IntPtr h);
  [DllImport("user32.dll")] static extern int GetSystemMetrics(int i);
  [DllImport("user32.dll")] static extern bool IsZoomed(IntPtr h);
  [DllImport("user32.dll")] public static extern IntPtr SetThreadDpiAwarenessContext(IntPtr c);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] static extern bool GetGUIThreadInfo(uint tid, ref GUITHREADINFO g);
  [DllImport("oleacc.dll")] static extern int AccessibleObjectFromWindow(IntPtr hwnd, uint id, ref Guid iid, [MarshalAs(UnmanagedType.Interface)] out object acc);
  [DllImport("oleacc.dll")] static extern int AccessibleChildren(IAccessible c, int start, int count, [Out] object[] kids, out int got);
  [UnmanagedFunctionPointer(CallingConvention.StdCall)] delegate int GetLong(IntPtr self, out int v);

  static string Cls(IntPtr h) { StringBuilder s = new StringBuilder(200); GetClassName(h, s, 200); return s.ToString(); }
  static string Rs(int l, int t, int r, int b) { return l + "," + t + "," + r + "," + b + " size=" + (r - l) + "x" + (b - t); }
  static string El(IUIAutomationElement e) {
    int type = 0; string cls = ""; string name = ""; string fw = ""; tagRECT r = new tagRECT(); IntPtr h = IntPtr.Zero; int foc = -1; int off = -1;
    try { type = e.CurrentControlType; } catch { }
    try { cls = e.CurrentClassName ?? ""; } catch { }
    try { name = e.CurrentName ?? ""; } catch { }
    try { fw = e.CurrentFrameworkId ?? ""; } catch { }
    try { r = e.CurrentBoundingRectangle; } catch { }
    try { h = e.CurrentNativeWindowHandle; } catch { }
    try { foc = e.CurrentHasKeyboardFocus; } catch { }
    try { off = e.CurrentIsOffscreen; } catch { }
    return "type=" + type + " class=[" + cls + "] fw=" + fw + " name_len=" + name.Length + " hwnd=" + h + " hasfocus=" + foc + " offscreen=" + off + " rect=" + Rs(r.left, r.top, r.right, r.bottom);
  }
  static string Pat(IUIAutomationElement e) {
    StringBuilder sb = new StringBuilder();
    int[] ids = new int[] { 10002, 10014, 10024, 10018 }; string[] nm = new string[] { "Value", "Text", "Text2", "LegacyIAccessible" };
    for (int i = 0; i < ids.Length; i++) { object p = null; try { p = e.GetCurrentPattern(ids[i]); } catch { } sb.Append(nm[i] + "=" + (p != null ? "yes" : "no") + " "); }
    try { IUIAutomationLegacyIAccessiblePattern lp = e.GetCurrentPattern(10018) as IUIAutomationLegacyIAccessiblePattern;
      if (lp != null) { string n = "", v = ""; try { n = lp.CurrentName ?? ""; } catch { } try { v = lp.CurrentValue ?? ""; } catch { }
        sb.Append("legacy: role=" + lp.CurrentRole + " state=" + lp.CurrentState + " name_len=" + n.Length + " value_len=" + v.Length + " child_id=" + lp.CurrentChildId); } } catch (Exception ex) { sb.Append("legacy error " + ex.GetType().Name); }
    try { IUIAutomationValuePattern vp = e.GetCurrentPattern(10002) as IUIAutomationValuePattern; if (vp != null) { string v = vp.CurrentValue ?? ""; sb.Append(" value_pattern_len=" + v.Length); } } catch { }
    try { IUIAutomationTextPattern tp = e.GetCurrentPattern(10014) as IUIAutomationTextPattern; if (tp != null) { string v = tp.DocumentRange.GetText(4000) ?? ""; sb.Append(" text_pattern_len=" + v.Length); } } catch { }
    return sb.ToString();
  }
  public static string Geo() {
    StringBuilder sb = new StringBuilder();
    IntPtr fg = GetForegroundWindow(); RECT wr, cr; GetWindowRect(fg, out wr); GetClientRect(fg, out cr);
    POINT a = new POINT(); a.X = cr.L; a.Y = cr.T; POINT b = new POINT(); b.X = cr.R; b.Y = cr.B; ClientToScreen(fg, ref a); ClientToScreen(fg, ref b);
    sb.AppendLine("screen=" + GetSystemMetrics(0) + "x" + GetSystemMetrics(1) + " window_dpi=" + GetDpiForWindow(fg) + " scale_pct=" + (GetDpiForWindow(fg) * 100 / 96));
    sb.AppendLine("foreground hwnd=" + fg + " class=[" + Cls(fg) + "] zoomed=" + IsZoomed(fg) + " window_rect=" + Rs(wr.L, wr.T, wr.R, wr.B) + " client_rect=" + Rs(a.X, a.Y, b.X, b.Y));
    uint pid; uint tid = GetWindowThreadProcessId(fg, out pid); GUITHREADINFO g = new GUITHREADINFO(); g.cbSize = Marshal.SizeOf(typeof(GUITHREADINFO));
    if (GetGUIThreadInfo(tid, ref g)) { RECT fr = new RECT(); if (g.hwndFocus != IntPtr.Zero) GetWindowRect(g.hwndFocus, out fr);
      sb.AppendLine("win32 focus hwnd=" + g.hwndFocus + " class=[" + (g.hwndFocus != IntPtr.Zero ? Cls(g.hwndFocus) : "") + "] rect=" + Rs(fr.L, fr.T, fr.R, fr.B) + " caret_hwnd=" + g.hwndCaret); }
    IUIAutomation u = new CUIAutomationClass(); IUIAutomationElement f = null;
    try { f = u.GetFocusedElement(); } catch (Exception ex) { sb.AppendLine("GetFocusedElement error " + ex.GetType().Name); }
    if (f == null) return sb.ToString();
    sb.AppendLine("uia focus: " + El(f)); sb.AppendLine("uia focus patterns: " + Pat(f));
    IUIAutomationTreeWalker w = u.RawViewWalker; IUIAutomationElement root = u.GetRootElement(); IUIAutomationElement cur = f;
    for (int i = 1; i <= 25; i++) { IUIAutomationElement p = null; try { p = w.GetParentElement(cur); } catch { }
      if (p == null) break; int same = 0; try { same = u.CompareElements(p, root); } catch { } if (same != 0) { sb.AppendLine("up " + i + ": desktop root"); break; }
      sb.AppendLine("up " + i + ": " + El(p)); cur = p; }
    return sb.ToString();
  }
  public static string Tree(int depth) {
    StringBuilder sb = new StringBuilder(); IUIAutomation u = new CUIAutomationClass(); IntPtr fg = GetForegroundWindow();
    IUIAutomationElement top = u.ElementFromHandle(fg); IUIAutomationTreeWalker w = u.RawViewWalker; int[] count = new int[] { 0 };
    Walk(u, w, top, 0, depth, sb, count); sb.AppendLine("elements printed=" + count[0]); return sb.ToString();
  }
  static void Walk(IUIAutomation u, IUIAutomationTreeWalker w, IUIAutomationElement e, int d, int depth, StringBuilder sb, int[] count) {
    if (count[0] >= 400) return; count[0]++;
    int type = 0; try { type = e.CurrentControlType; } catch { }
    int kids = 0; IUIAutomationElement c = null; try { c = w.GetFirstChildElement(e); } catch { }
    List<IUIAutomationElement> list = new List<IUIAutomationElement>();
    while (c != null && kids < 500) { list.Add(c); kids++; IUIAutomationElement n = null; try { n = w.GetNextSiblingElement(c); } catch { } c = n; }
    sb.AppendLine(new string(' ', d * 2) + "d" + d + " " + El(e) + " children=" + kids);
    // tool bars, menu bars, status bars and scroll bars are named by type; their buttons are not listed
    if (d >= depth || type == 50021 || type == 50010 || type == 50017 || type == 50014) return;
    foreach (IUIAutomationElement k in list) Walk(u, w, k, d + 1, depth, sb, count);
  }
  static string Acc(IAccessible a) {
    string role = "?"; int nl = -1, vl = -1, cc = -1; string loc = "none"; string st = "?";
    try { role = Convert.ToString(a.get_accRole(0)); } catch { }
    try { string n = a.get_accName(0); nl = n == null ? 0 : n.Length; } catch { }
    try { string v = a.get_accValue(0); vl = v == null ? 0 : v.Length; } catch { }
    try { cc = a.accChildCount; } catch { }
    try { st = Convert.ToString(a.get_accState(0)); } catch { }
    try { int l, t, wd, h; a.accLocation(out l, out t, out wd, out h, 0); loc = Rs(l, t, l + wd, t + h); } catch { }
    return "role=" + role + " state=" + st + " name_len=" + nl + " value_len=" + vl + " children=" + cc + " rect=" + loc;
  }
  static string Ia2(IAccessible a) {
    StringBuilder sb = new StringBuilder();
    IOleServiceProvider sp = a as IOleServiceProvider; if (sp == null) return "IServiceProvider=no";
    Guid sid = new Guid("618736E0-3C3D-11CF-810C-00AA00389B71"); Guid ia2 = new Guid("E89F726E-C4F4-4c19-BB19-B647D7FA8478"); IntPtr p = IntPtr.Zero; int hr = -1;
    try { hr = sp.QueryService(ref sid, ref ia2, out p); } catch (Exception ex) { return "QueryService error " + ex.GetType().Name; }
    sb.Append("IServiceProvider=yes QueryService(IAccessible2) hr=0x" + hr.ToString("X8") + " ptr=" + (p != IntPtr.Zero ? "yes" : "no"));
    if (hr != 0 || p == IntPtr.Zero) { Guid sid2 = ia2; try { hr = sp.QueryService(ref sid2, ref ia2, out p); } catch { } sb.Append("; with service id IAccessible2 hr=0x" + hr.ToString("X8") + " ptr=" + (p != IntPtr.Zero ? "yes" : "no")); }
    if (hr != 0 || p == IntPtr.Zero) return sb.ToString();
    Guid itext = new Guid("24FD2FFB-3AAD-4A08-8335-A3AD89C0FB4B"); IntPtr pt = IntPtr.Zero; int hr2 = Marshal.QueryInterface(p, ref itext, out pt);
    sb.Append("; IAccessibleText hr=0x" + hr2.ToString("X8"));
    if (hr2 == 0 && pt != IntPtr.Zero) { IntPtr vt = Marshal.ReadIntPtr(pt);
      try { GetLong nch = (GetLong)Marshal.GetDelegateForFunctionPointer(Marshal.ReadIntPtr(vt, 17 * IntPtr.Size), typeof(GetLong)); int n; int h3 = nch(pt, out n); sb.Append(" nCharacters hr=0x" + h3.ToString("X8") + " value=" + n); } catch (Exception ex) { sb.Append(" nCharacters error " + ex.GetType().Name); }
      try { GetLong car = (GetLong)Marshal.GetDelegateForFunctionPointer(Marshal.ReadIntPtr(vt, 5 * IntPtr.Size), typeof(GetLong)); int n; int h3 = car(pt, out n); sb.Append(" caretOffset hr=0x" + h3.ToString("X8") + " value=" + n); } catch (Exception ex) { sb.Append(" caretOffset error " + ex.GetType().Name); }
      Marshal.Release(pt); }
    Marshal.Release(p); return sb.ToString();
  }
  public static string Msaa() {
    StringBuilder sb = new StringBuilder(); IntPtr fg = GetForegroundWindow(); uint pid; uint tid = GetWindowThreadProcessId(fg, out pid);
    GUITHREADINFO g = new GUITHREADINFO(); g.cbSize = Marshal.SizeOf(typeof(GUITHREADINFO)); GetGUIThreadInfo(tid, ref g);
    IntPtr fh = g.hwndFocus != IntPtr.Zero ? g.hwndFocus : fg; sb.AppendLine("focus hwnd class=[" + Cls(fh) + "]");
    Guid iid = new Guid("618736E0-3C3D-11CF-810C-00AA00389B71"); object o; int hr = AccessibleObjectFromWindow(fh, 0xFFFFFFFC, ref iid, out o);
    IAccessible a = o as IAccessible; if (a == null) { sb.AppendLine("AccessibleObjectFromWindow hr=0x" + hr.ToString("X8") + ", no object"); return sb.ToString(); }
    string prev = "";
    for (int i = 0; i < 30; i++) { string s = Acc(a); sb.AppendLine("focus chain " + i + ": " + s); if (s == prev) break; prev = s;
      object f = null; try { f = a.accFocus; } catch (Exception ex) { sb.AppendLine("accFocus error " + ex.GetType().Name); break; }
      IAccessible fa = f as IAccessible; if (fa == null) { sb.AppendLine("accFocus -> " + (f == null ? "nothing" : "child id " + f)); break; } a = fa; }
    sb.AppendLine("focused object IA2: " + Ia2(a));
    IAccessible doc = null; IAccessible cur = a;
    for (int i = 0; i < 12 && cur != null; i++) { string role = ""; try { role = Convert.ToString(cur.get_accRole(0)); } catch { }
      if (i > 0) sb.AppendLine("parent " + i + ": " + Acc(cur)); if (role == "15") { doc = cur; break; }
      IAccessible p = null; try { p = cur.accParent as IAccessible; } catch { } cur = p; }
    if (doc == null) { sb.AppendLine("no document (role 15) among the focused object and its parents"); return sb.ToString(); }
    sb.AppendLine("document IA2: " + Ia2(doc));
    int n = 0; try { n = doc.accChildCount; } catch { } object[] kids = new object[Math.Max(n, 1)]; int got = 0; int hrc = n > 0 ? AccessibleChildren(doc, 0, n, kids, out got) : 0;
    int withName = 0, withValue = 0, nameChars = 0, valueChars = 0, ia2ok = 0, ia2chars = 0; Dictionary<string, int> roles = new Dictionary<string, int>();
    for (int i = 0; i < got; i++) { IAccessible k = kids[i] as IAccessible; string role = "simple"; int nl = 0, vl = 0;
      if (k != null) { try { role = Convert.ToString(k.get_accRole(0)); } catch { } try { string s = k.get_accName(0); nl = s == null ? 0 : s.Length; } catch { } try { string s = k.get_accValue(0); vl = s == null ? 0 : s.Length; } catch { }
        string t = Ia2(k); int at = t.IndexOf("nCharacters hr=0x00000000 value="); if (at >= 0) { ia2ok++; int v; string rest = t.Substring(at + 32); int sp2 = rest.IndexOf(' '); if (sp2 > 0) rest = rest.Substring(0, sp2); if (int.TryParse(rest, out v)) ia2chars += v; }
        if (i < 3) sb.AppendLine("child " + i + ": " + Acc(k) + " | " + t); }
      else { try { string s = doc.get_accName(kids[i]); nl = s == null ? 0 : s.Length; } catch { } try { string s = doc.get_accValue(kids[i]); vl = s == null ? 0 : s.Length; } catch { } }
      if (nl > 0) { withName++; nameChars += nl; } if (vl > 0) { withValue++; valueChars += vl; }
      int c0; roles.TryGetValue(role, out c0); roles[role] = c0 + 1; }
    StringBuilder rs = new StringBuilder(); foreach (KeyValuePair<string, int> kv in roles) rs.Append(kv.Key + "x" + kv.Value + " ");
    sb.AppendLine("document children: accChildCount=" + n + " obtained=" + got + " hr=0x" + hrc.ToString("X8") + " roles: " + rs + "| with name " + withName + " (chars " + nameChars + "), with value " + withValue + " (chars " + valueChars + "), IAccessibleText readable " + ia2ok + " (characters " + ia2chars + ")");
    return sb.ToString();
  }
  // 15 December: rectangle of the foreground window through user32 only (no UI Automation, no MSAA)
  public static string FgRect() { IntPtr fg = GetForegroundWindow(); RECT wr; GetWindowRect(fg, out wr); return "foreground class=[" + Cls(fg) + "] window_rect=" + Rs(wr.L, wr.T, wr.R, wr.B); }
  // 15 December: how many elements the foreground window gives to UI Automation (raw view, whole depth, up to 3000),
  // how many of them are documents (50030) and paragraphs (50025), and the type of the focused element
  public static string Count() {
    StringBuilder sb = new StringBuilder(); IUIAutomation u = new CUIAutomationClass(); IntPtr fg = GetForegroundWindow();
    int ft = -1; IntPtr fh = IntPtr.Zero; try { IUIAutomationElement f = u.GetFocusedElement(); ft = f.CurrentControlType; fh = f.CurrentNativeWindowHandle; } catch { }
    IUIAutomationElement top = u.ElementFromHandle(fg); IUIAutomationTreeWalker w = u.RawViewWalker;
    int n = 0, docs = 0, paras = 0; Stack<IUIAutomationElement> st = new Stack<IUIAutomationElement>(); st.Push(top);
    while (st.Count > 0 && n < 3000) { IUIAutomationElement e = st.Pop(); n++; int ty = 0; try { ty = e.CurrentControlType; } catch { }
      if (ty == 50030) docs++; if (ty == 50025) paras++;
      IUIAutomationElement c = null; try { c = w.GetFirstChildElement(e); } catch { }
      while (c != null) { st.Push(c); IUIAutomationElement nx = null; try { nx = w.GetNextSiblingElement(c); } catch { } c = nx; } }
    StringBuilder t4 = new StringBuilder(); int[] cnt = new int[] { 0 }; Walk(u, w, top, 0, 4, t4, cnt);
    sb.Append("count class=[" + Cls(fg) + "] all=" + n + " depth4_printed=" + cnt[0] + " documents_50030=" + docs + " paragraphs_50025=" + paras + " focus_type=" + ft + " focus_is_window=" + (fh == fg));
    return sb.ToString();
  }
  public static void Opaque(byte[] px) { for (int i = 3; i < px.Length; i += 4) px[i] = 255; }
}
'@
$null = [Reflection.Assembly]::LoadFrom((Join-Path $here 'Interop.UIA.dll'))
Add-Type -TypeDefinition $src -ReferencedAssemblies (Join-Path $here 'Interop.UIA.dll'), 'Accessibility'
[void][Q]::SetThreadDpiAwarenessContext([IntPtr](-4))
switch ($Mode) {
  'geo'  { [Q]::Geo() }
  'tree' { [Q]::Tree($Depth) }
  'msaa' { [Q]::Msaa() }
  'rect' { [Q]::FgRect() }
  'count' { [Q]::Count() }
  'ocr'  {
    Add-Type -AssemblyName System.Runtime.WindowsRuntime, System.Drawing
    $null = [Windows.Media.Ocr.OcrEngine, Windows.Foundation, ContentType = WindowsRuntime]
    $null = [Windows.Graphics.Imaging.SoftwareBitmap, Windows.Foundation, ContentType = WindowsRuntime]
    $null = [Windows.Globalization.Language, Windows.Foundation, ContentType = WindowsRuntime]
    $asTask = ([System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object { $_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1' })[0]
    $avail = @([Windows.Media.Ocr.OcrEngine]::AvailableRecognizerLanguages | ForEach-Object { $_.LanguageTag })
    $user = @(Get-WinUserLanguageList | ForEach-Object { $_.LanguageTag })
    # the program's rule (nearby::pick_recognizer): a Cyrillic language among the user's languages -> the Russian recogniser
    $tag = @($avail | Where-Object { ($_ -split '[-_]')[0].ToLower() -eq 'ru' -and $_.ToLower() -notlike '*-latn*' })[0]
    "recognisers installed: $($avail -join ' '); user languages: $($user -join ' '); used: $tag; MaxImageDimension=$([Windows.Media.Ocr.OcrEngine]::MaxImageDimension)"
    if (-not $tag) { 'no Russian recogniser'; break }
    $engine = [Windows.Media.Ocr.OcrEngine]::TryCreateFromLanguage((New-Object Windows.Globalization.Language($tag)))
    $w = $R - $L; $h = $B - $T
    $bmp = New-Object Drawing.Bitmap($w, $h, [Drawing.Imaging.PixelFormat]::Format32bppArgb); $g = [Drawing.Graphics]::FromImage($bmp)
    $g.CopyFromScreen($L, $T, 0, 0, (New-Object Drawing.Size($w, $h))); $g.Dispose()
    $d = $bmp.LockBits((New-Object Drawing.Rectangle(0, 0, $w, $h)), 'ReadOnly', 'Format32bppArgb'); $bytes = New-Object byte[] ($w * $h * 4)
    [Runtime.InteropServices.Marshal]::Copy($d.Scan0, $bytes, 0, $bytes.Length); $bmp.UnlockBits($d); $bmp.Dispose(); [Q]::Opaque($bytes)
    $buf = [System.Runtime.InteropServices.WindowsRuntime.WindowsRuntimeBufferExtensions]::AsBuffer($bytes)
    $sb = [Windows.Graphics.Imaging.SoftwareBitmap]::CreateCopyFromBuffer($buf, [Windows.Graphics.Imaging.BitmapPixelFormat]::Bgra8, $w, $h, [Windows.Graphics.Imaging.BitmapAlphaMode]::Premultiplied)
    $sw = [Diagnostics.Stopwatch]::StartNew()
    $task = $asTask.MakeGenericMethod([Windows.Media.Ocr.OcrResult]).Invoke($null, @($engine.RecognizeAsync($sb))); $null = $task.Wait(-1); $res = $task.Result
    "region=$L,$T,$R,$B size=${w}x$h lines=$(@($res.Lines).Count) recognise_ms=$($sw.ElapsedMilliseconds)"
    $tl = 0; $tc = 0; $latRe = '[A-Za-z' + [char]0xC0 + '-' + [char]0x24F + ']'; $cyrRe = '[' + [char]0x400 + '-' + [char]0x4FF + ']'
    foreach ($line in $res.Lines) {
      $x0 = 1e9; $y0 = 1e9; $x1 = 0; $y1 = 0
      foreach ($wd in $line.Words) { $br = $wd.BoundingRect; $x0 = [Math]::Min($x0, $br.X); $y0 = [Math]::Min($y0, $br.Y); $x1 = [Math]::Max($x1, $br.X + $br.Width); $y1 = [Math]::Max($y1, $br.Y + $br.Height) }
      $lat = ([regex]::Matches($line.Text, $latRe)).Count; $cyr = ([regex]::Matches($line.Text, $cyrRe)).Count; $tl += $lat; $tc += $cyrr
      "line top=$([int]($T + $y0)) left=$([int]($L + $x0)) height=$([int]($y1 - $y0)) width=$([int]($x1 - $x0)) words=$(@($line.Words).Count) latin=$lat cyrillic=$cyr"
    }
    "total latin=$tl cyrillic=$tc"
    $sb.Dispose()
  }
}
