# Tries the menu outside Moon Explorer (crates/rf-win/src/outside_menu.rs) on a real Windows desktop: starts a build as a portable copy with the
# menu on, right-clicks a file in File Explorer, its empty area, and the desktop, and looks whether a window of ours opened there. Pictures and
# the program's log go to -Out. Moves the mouse: for the CI's runner, not for a PC in use.
param([Parameter(Mandatory)][string]$Build, [string]$Out = "outside-menu")
$ErrorActionPreference = "Stop"
New-Item -ItemType Directory -Force $Out | Out-Null
$Out = (Resolve-Path $Out).Path
Add-Type -AssemblyName System.Drawing, System.Windows.Forms, UIAutomationClient, UIAutomationTypes, WindowsBase
Add-Type @"
using System; using System.Text; using System.Collections.Generic; using System.Runtime.InteropServices;
public static class W {
  [StructLayout(LayoutKind.Sequential)] public struct P { public int X, Y; }
  [StructLayout(LayoutKind.Sequential)] public struct R { public int L, T, Ri, B; }
  delegate bool E(IntPtr h, IntPtr l);
  [DllImport("user32")] static extern bool EnumWindows(E e, IntPtr l);
  [DllImport("user32")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint p);
  [DllImport("user32")] public static extern bool GetWindowRect(IntPtr h, out R r);
  [DllImport("user32", CharSet = CharSet.Unicode)] static extern int GetClassNameW(IntPtr h, StringBuilder s, int n);
  [DllImport("user32")] static extern IntPtr WindowFromPoint(P p);
  [DllImport("user32")] static extern IntPtr GetAncestor(IntPtr h, uint f);
  [DllImport("user32")] public static extern bool PostMessageW(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32")] public static extern bool SetWindowPos(IntPtr h, IntPtr a, int x, int y, int w, int t, uint f);
  [DllImport("user32")] public static extern bool ShowWindow(IntPtr h, int n);
  [DllImport("user32")] static extern bool SetCursorPos(int x, int y);
  [DllImport("user32")] static extern void mouse_event(uint f, uint x, uint y, uint d, UIntPtr e);
  [DllImport("user32")] public static extern bool SetProcessDPIAware();
  static string C(IntPtr h) { var s = new StringBuilder(256); GetClassNameW(h, s, 256); return s.ToString(); }
  public static string Chain(int x, int y) { var h = WindowFromPoint(new P { X = x, Y = y }); var root = GetAncestor(h, 2); var o = new List<string>();
    while (h != IntPtr.Zero && o.Count < 16) { o.Add(C(h)); if (h == root) break; h = GetAncestor(h, 1); } return string.Join(" < ", o); }
  public static List<string> All(string cls, uint pid) { var o = new List<string>();
    EnumWindows((h, l) => { uint p; GetWindowThreadProcessId(h, out p); R r; GetWindowRect(h, out r);
      if (IsWindowVisible(h) && (string.IsNullOrEmpty(cls) || C(h) == cls) && (pid == 0 || p == pid) && r.Ri - r.L > 8) o.Add(h.ToInt64() + "|" + C(h) + "|" + r.L + "," + r.T + "," + r.Ri + "," + r.B); return true; }, IntPtr.Zero); return o; }
  [DllImport("user32", CharSet = CharSet.Unicode)] static extern IntPtr FindWindowExW(IntPtr p, IntPtr a, string c, string t);
  public static IntPtr DesktopList() { IntPtr v = IntPtr.Zero;
    EnumWindows((h, l) => { var c = C(h); if (c != "Progman" && c != "WorkerW") return true; var d = FindWindowExW(h, IntPtr.Zero, "SHELLDLL_DefView", null);
      if (d == IntPtr.Zero) return true; v = FindWindowExW(d, IntPtr.Zero, "SysListView32", null); return false; }, IntPtr.Zero); return v; }
  public static void RightClick(int x, int y) { SetCursorPos(x, y); System.Threading.Thread.Sleep(300); mouse_event(8, 0, 0, 0, UIntPtr.Zero); System.Threading.Thread.Sleep(60); mouse_event(16, 0, 0, 0, UIntPtr.Zero); }
}
"@
[void][W]::SetProcessDPIAware()
function Shot($name) {
    $b = [System.Windows.Forms.SystemInformation]::VirtualScreen
    $bmp = New-Object System.Drawing.Bitmap $b.Width, $b.Height
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    try { $g.CopyFromScreen($b.Location, [System.Drawing.Point]::Empty, $b.Size); $bmp.Save("$Out\$name.png") } finally { $g.Dispose(); $bmp.Dispose() }
}
function Element($root, $name) {
    $c = New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::NameProperty, $name)
    $root.FindFirst([System.Windows.Automation.TreeScope]::Descendants, $c)
}

# the build as a portable copy of its own
$root = Join-Path $env:TEMP "moon-outside"
Remove-Item -Recurse -Force $root -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force "$root\current", "$root\data" | Out-Null
Copy-Item -Recurse "$Build\*" "$root\current"
Set-Content "$root\.portable" ""
Set-Content "$root\data\log-filter.txt" "info"
Set-Content "$root\data\settings.toml" "auto_update = false`nrun_in_background = true`nbackground_offered = true`ndirectlook_enabled = false`nsearch_index = false`nname_index = false`nstar_asked = true`ntips_off = true`n[menu]`noutside = true"

$demo = "C:\moon-demo"
New-Item -ItemType Directory -Force "$demo\Folder" | Out-Null
Set-Content "$demo\Notes.txt" "hello"
Set-Content ([Environment]::GetFolderPath("Desktop") + "\Desk.txt") "hello"
if (-not (Get-Process explorer -ErrorAction SilentlyContinue)) { Start-Process explorer.exe; Start-Sleep 8 }
"Windows $([Environment]::OSVersion.Version), screen $([System.Windows.Forms.SystemInformation]::VirtualScreen)"

$app = Start-Process "$root\current\moon-explorer.exe" -PassThru
Start-Sleep 12
Shot "0-started"
"ours after the start:"; [W]::All("", $app.Id)
# away with its window: the menu has to work from the background
foreach ($w in [W]::All("", $app.Id)) { [void][W]::PostMessageW([IntPtr][long]$w.Split("|")[0], 0x10, [IntPtr]::Zero, [IntPtr]::Zero) }
Start-Sleep 3
"still running: $(-not $app.HasExited)"

$failed = @()
function Try-Click($name, $x, $y) {
    "--- $name at $x,$y : $([W]::Chain($x, $y))"
    $before = [W]::All("", $app.Id)
    [W]::RightClick($x, $y)
    Start-Sleep 3
    Shot $name
    $new = @([W]::All("", $app.Id) | Where-Object { $_ -notin $before })
    "ours: $($new -join ' ; ')"
    "Windows' menus: $([W]::All('#32768', 0) -join ' ; ') $([W]::All('Microsoft.UI.Content.PopupWindowSiteBridge', 0) -join ' ; ')"
    if (-not $new) { $script:failed += $name }
    [System.Windows.Forms.SendKeys]::SendWait("{ESC}"); Start-Sleep 1
    $left = @([W]::All("", $app.Id) | Where-Object { $_ -notin $before })
    if ($left) { "still open after Esc: $($left -join ' ; ')"; $script:failed += "$name (Esc)" }
}

Start-Process explorer.exe $demo
Start-Sleep 6
$ex = [W]::All("CabinetWClass", 0) | Select-Object -First 1
"explorer: $ex"
if ($ex) {
    $h = [IntPtr][long]$ex.Split("|")[0]
    [void][W]::SetWindowPos($h, [IntPtr]::Zero, 20, 20, 900, 600, 0x40)
    Start-Sleep 2
    $win = [System.Windows.Automation.AutomationElement]::FromHandle($h)
    $e = Element $win "Notes.txt"
    if (-not $e) { $e = Element $win "Notes" }
    if ($e) { $r = $e.Current.BoundingRectangle; "item: $($e.Current.ControlType.ProgrammaticName) $r"; Try-Click "1-file" ([int]($r.X + 40)) ([int]($r.Y + $r.Height / 2)) } else { "Notes.txt not found"; $failed += "1-file (not found)" }
    Try-Click "2-empty" 700 480
    [void][W]::ShowWindow($h, 6)
    Start-Sleep 2
} else { $failed += "no Explorer window" }
$list = [W]::DesktopList()
"desktop list: $list"
$e = $null
if ($list -ne [IntPtr]::Zero) {
    $d = [System.Windows.Automation.AutomationElement]::FromHandle($list)
    $all = $d.FindAll("Children", [System.Windows.Automation.Condition]::TrueCondition)
    "desktop items: $(@($all | ForEach-Object { $_.Current.Name }) -join ' ; ')"
    $e = @($all | Where-Object { $_.Current.Name -in "Desk.txt", "Desk" })[0]
}
if ($e) { $r = $e.Current.BoundingRectangle; "desktop item: $r"; Try-Click "3-desktop-file" ([int]($r.X + $r.Width / 2)) ([int]($r.Y + 20)) } else { "Desk.txt not found"; $failed += "3-desktop-file (not found)" }
Try-Click "4-desktop-empty" 600 420
Copy-Item "$root\data\moon-explorer.log" $Out -ErrorAction SilentlyContinue
"---- log"; Get-Content "$root\data\moon-explorer.log" -ErrorAction SilentlyContinue | Select-Object -Last 80
Stop-Process -Id $app.Id -Force -ErrorAction SilentlyContinue
if ($failed) { Write-Host "no menu of ours: $($failed -join ', ')"; exit 1 }
"the menu opened every time"
