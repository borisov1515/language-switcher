# Порядок запуска Writer и программы, 15 декабря (сборка 14aab07), не стенд: выполняется в гостевой системе ВМ LS-Test в сессии
# пользователя. Рядом нужен Interop.UIA.dll (как для mxq.ps1). Следит за окнами процесса soffice.bin только через user32
# (EnumWindows, GetClassName, IsWindowVisible, GetForegroundWindow) и при появлении каждого нового видимого окна верхнего
# уровня LibreOffice делает ОДИН вызов, заданный -Call:
#   none     — ничего (контроль);
#   focus    — IUIAutomation::GetFocusedElement;
#   client   — AccessibleObjectFromWindow(окно, OBJID_CLIENT);
#   caret    — AccessibleObjectFromWindow(окно, OBJID_CARET);
#   findall  — ElementFromHandle(окно) и FindAll(TreeScope_Descendants, IsOffscreen=false);
#   probe    — то, что делает пробник программы (inspect.rs): GetFocusedElement, CompareElements, Value/Text, выделение,
#              IsKeyboardFocusable, IsPassword, тип элемента;
#   winevent — без обращений к окну: с начала слежения стоит перехват событий SetWinEventHook(EVENT_SYSTEM_FOREGROUND и
#              EVENT_OBJECT_FOCUS, WINEVENT_OUTOFCONTEXT), как у наблюдателя фокуса программы (watch.rs);
#   winevent-focus — перехват событий, как winevent, и на каждое событие фокуса в окне soffice.bin один GetFocusedElement
#              из отдельного потока (как программа: событие -> пробник).
# -DelayMs: вызов не сразу, а через столько мс после выхода окна вперёд (или его появления).
# Пишет в -Out только время (GetTickCount64), классы окон, коды типов UI Automation, HRESULT и числа. Текста нет.
param([string]$Call = 'none', [int]$Seconds = 30, [string]$Out = 'C:\ls\mx\w.txt', [int]$DelayMs = 0)
$ErrorActionPreference = 'Stop'
$here = Split-Path -Parent $MyInvocation.MyCommand.Path
$src = @'
using System; using System.Text; using System.Threading; using System.Collections.Generic; using System.Diagnostics; using System.Runtime.InteropServices; using UIA;
public static class W {
  public delegate bool EnumProc(IntPtr h, IntPtr l);
  public delegate void WinEventProc(IntPtr hook, uint ev, IntPtr hwnd, int obj, int child, uint thread, uint time);
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
  [StructLayout(LayoutKind.Sequential)] public struct MSG { public IntPtr h; public uint m; public IntPtr w, l; public uint t; public int x, y; }
  [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc p, IntPtr l);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] static extern IntPtr SetWinEventHook(uint a, uint b, IntPtr mod, WinEventProc p, uint pid, uint tid, uint flags);
  [DllImport("user32.dll")] static extern bool UnhookWinEvent(IntPtr h);
  [DllImport("user32.dll")] static extern bool PeekMessage(out MSG m, IntPtr h, uint a, uint b, uint rm);
  [DllImport("user32.dll")] static extern bool TranslateMessage(ref MSG m);
  [DllImport("user32.dll")] static extern IntPtr DispatchMessage(ref MSG m);
  [DllImport("kernel32.dll")] static extern ulong GetTickCount64();
  [DllImport("oleacc.dll")] static extern int AccessibleObjectFromWindow(IntPtr hwnd, uint id, ref Guid iid, [MarshalAs(UnmanagedType.Interface)] out object acc);

  static StringBuilder log = new StringBuilder();
  static void L(string s) { lock (log) log.AppendLine("t=" + GetTickCount64() + " " + s); }
  static string Cls(IntPtr h) { StringBuilder s = new StringBuilder(200); GetClassName(h, s, 200); return s.ToString(); }
  static string Rect(IntPtr h) { RECT r; GetWindowRect(h, out r); return r.L + "," + r.T + "," + r.R + "," + r.B; }
  static HashSet<uint> Pids() { HashSet<uint> s = new HashSet<uint>(); foreach (Process p in Process.GetProcessesByName("soffice.bin")) s.Add((uint)p.Id); return s; }
  static List<IntPtr> Tops(HashSet<uint> pids) {
    List<IntPtr> r = new List<IntPtr>();
    EnumWindows(delegate (IntPtr h, IntPtr l) { uint pid; GetWindowThreadProcessId(h, out pid); if (pids.Contains(pid) && IsWindowVisible(h)) r.Add(h); return true; }, IntPtr.Zero);
    return r;
  }
  static IUIAutomation uia;
  static IUIAutomation U() { if (uia == null) uia = new CUIAutomationClass(); return uia; }
  static int Type(IUIAutomationElement e) { try { return e.CurrentControlType; } catch { return 0; } }

  static string DoCall(string call, IntPtr h) {
    Stopwatch sw = Stopwatch.StartNew(); string r = "";
    try {
      switch (call) {
        case "focus": { IUIAutomationElement f = U().GetFocusedElement(); r = "GetFocusedElement type=" + (f == null ? -1 : Type(f)); break; }
        case "client": case "caret": {
          Guid iid = new Guid("618736E0-3C3D-11CF-810C-00AA00389B71"); object o;
          uint id = call == "client" ? 0xFFFFFFFC : 0xFFFFFFF8;
          int hr = AccessibleObjectFromWindow(h, id, ref iid, out o);
          Accessibility.IAccessible a = o as Accessibility.IAccessible; string role = "-"; int cc = -1;
          if (a != null) { try { role = Convert.ToString(a.get_accRole(0)); } catch { } try { cc = a.accChildCount; } catch { } }
          r = "AccessibleObjectFromWindow(" + (call == "client" ? "OBJID_CLIENT" : "OBJID_CARET") + ") hr=0x" + hr.ToString("X8") + " object=" + (a != null) + " role=" + role + " children=" + cc;
          if (o != null) Marshal.ReleaseComObject(o);
          break; }
        case "findall": {
          IUIAutomationElement e = U().ElementFromHandle(h);
          IUIAutomationCondition c = U().CreatePropertyCondition(30022, false);
          IUIAutomationElementArray all = e.FindAll(TreeScope.TreeScope_Descendants, c);
          r = "FindAll(TreeScope_Descendants, visible) count=" + (all == null ? -1 : all.Length); break; }
        case "probe": {
          IUIAutomationElement f = U().GetFocusedElement(); int ty = f == null ? -1 : Type(f);
          int same = -1; try { same = U().CompareElements(f, f); } catch { }
          bool val = false, txt = false; int sel = -1; int kf = -1, pw = -1;
          try { val = f.GetCurrentPattern(10002) != null; } catch { }
          try { IUIAutomationTextPattern tp = f.GetCurrentPattern(10014) as IUIAutomationTextPattern; txt = tp != null;
                if (tp != null) { IUIAutomationTextRangeArray ra = tp.GetSelection(); sel = 0; for (int i = 0; i < ra.Length; i++) sel += (ra.GetElement(i).GetText(256) ?? "").Length; } } catch { }
          try { kf = f.CurrentIsKeyboardFocusable; } catch { } try { pw = f.CurrentIsPassword; } catch { }
          r = "probe type=" + ty + " compare=" + same + " value=" + val + " text=" + txt + " selection_len=" + sel + " focusable=" + kf + " password=" + pw; break; }
        default: r = "no call"; break;
      }
    } catch (Exception ex) { r = call + " error " + ex.GetType().Name + " 0x" + Marshal.GetHRForException(ex).ToString("X8"); }
    return r + " ms=" + sw.ElapsedMilliseconds;
  }

  static int events = 0, sofficeFocusEvents = 0; static HashSet<uint> curPids = new HashSet<uint>(); static WinEventProc keep; static bool focusOnEvent = false;
  static AutoResetEvent focusSignal = new AutoResetEvent(false);
  static void OnEvent(IntPtr hook, uint ev, IntPtr hwnd, int obj, int child, uint thread, uint time) {
    Interlocked.Increment(ref events);
    uint pid; GetWindowThreadProcessId(hwnd, out pid);
    if (curPids.Contains(pid)) { Interlocked.Increment(ref sofficeFocusEvents); L("event " + (ev == 3 ? "FOREGROUND" : "OBJECT_FOCUS") + " soffice hwnd=" + hwnd + " class=[" + Cls(hwnd) + "] obj=" + obj + " child=" + child); if (focusOnEvent) focusSignal.Set(); }
  }

  public static string Run(string call, int seconds, int delayMs) {
    List<KeyValuePair<IntPtr, ulong>> due = new List<KeyValuePair<IntPtr, ulong>>();
    L("watch start call=" + call);
    List<IntPtr> hooks = new List<IntPtr>(); Thread worker = null; bool stop = false;
    if (call.StartsWith("winevent")) {
      keep = new WinEventProc(OnEvent);
      hooks.Add(SetWinEventHook(3, 3, IntPtr.Zero, keep, 0, 0, 0));          // EVENT_SYSTEM_FOREGROUND, WINEVENT_OUTOFCONTEXT
      hooks.Add(SetWinEventHook(0x8005, 0x8005, IntPtr.Zero, keep, 0, 0, 0)); // EVENT_OBJECT_FOCUS
      L("SetWinEventHook foreground=" + hooks[0] + " focus=" + hooks[1]);
      if (call == "winevent-focus") {
        focusOnEvent = true;
        worker = new Thread(delegate () { while (!stop) { if (focusSignal.WaitOne(200)) L("on event: " + DoCall("focus", IntPtr.Zero)); } });
        worker.SetApartmentState(ApartmentState.MTA); worker.IsBackground = true; worker.Start();
      }
    }
    HashSet<IntPtr> seen = new HashSet<IntPtr>(); IntPtr lastFg = IntPtr.Zero; Stopwatch total = Stopwatch.StartNew();
    while (total.Elapsed.TotalSeconds < seconds) {
      curPids = Pids();
      // the program reacts at the tick the window comes forward (EVENT_SYSTEM_FOREGROUND): check the foreground first
      IntPtr fg0 = GetForegroundWindow(); uint fpid; GetWindowThreadProcessId(fg0, out fpid);
      if (curPids.Contains(fpid) && !seen.Contains(fg0)) {
        seen.Add(fg0); L("new foreground window hwnd=" + fg0 + " class=[" + Cls(fg0) + "] rect=" + Rect(fg0));
        if (call != "none" && !call.StartsWith("winevent")) due.Add(new KeyValuePair<IntPtr, ulong>(fg0, GetTickCount64() + (ulong)delayMs));
      }
      if (curPids.Count > 0) {
        foreach (IntPtr h in Tops(curPids)) {
          if (seen.Contains(h)) continue; seen.Add(h);
          L("new window hwnd=" + h + " class=[" + Cls(h) + "] rect=" + Rect(h));
          if (call != "none" && !call.StartsWith("winevent")) due.Add(new KeyValuePair<IntPtr, ulong>(h, GetTickCount64() + (ulong)delayMs));
        }
      }
      for (int k = due.Count - 1; k >= 0; k--) if (GetTickCount64() >= due[k].Value) { IntPtr dh = due[k].Key; due.RemoveAt(k); L("call on hwnd=" + dh + (delayMs > 0 ? " after " + delayMs + " ms" : "") + ": " + DoCall(call, dh)); }
      IntPtr fg = GetForegroundWindow();
      if (fg != lastFg) { uint pid; GetWindowThreadProcessId(fg, out pid); L("foreground hwnd=" + fg + " class=[" + Cls(fg) + "] soffice=" + curPids.Contains(pid)); lastFg = fg; }
      MSG m; while (PeekMessage(out m, IntPtr.Zero, 0, 0, 1)) { TranslateMessage(ref m); DispatchMessage(ref m); }
      Thread.Sleep(15);
    }
    stop = true; foreach (IntPtr h in hooks) UnhookWinEvent(h);
    L("watch end; win events total=" + events + " soffice=" + sofficeFocusEvents);
    return log.ToString();
  }
}
'@
$null = [Reflection.Assembly]::LoadFrom((Join-Path $here 'Interop.UIA.dll'))
Add-Type -TypeDefinition $src -ReferencedAssemblies (Join-Path $here 'Interop.UIA.dll'), 'Accessibility'
$res = [W]::Run($Call, $Seconds, $DelayMs)
[IO.File]::WriteAllText($Out, $res, (New-Object Text.UTF8Encoding($false)))
