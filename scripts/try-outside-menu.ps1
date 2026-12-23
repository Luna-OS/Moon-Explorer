# Tries the menu outside Moon Explorer (crates/rf-win/src/outside_menu.rs) on a real Windows desktop: starts a build as a portable copy with the
# menu on, right-clicks a file in File Explorer, its empty area, and the desktop, and looks whether a window of ours opened there: once as it
# is, once under an unseen window over the whole screen, as graphics drivers and chats lay one. Pictures and the program's log go to -Out. Moves the mouse: for the CI's runner, not for a PC in use.
param([Parameter(Mandatory)][string]$Build, [string]$Out = "outside-menu")
$ErrorActionPreference = "Stop"
New-Item -ItemType Directory -Force $Out | Out-Null
$Out = (Resolve-Path $Out).Path
Add-Type -AssemblyName System.Drawing, System.Windows.Forms, UIAutomationClient, UIAutomationTypes, WindowsBase
Add-Type -ReferencedAssemblies System.Windows.Forms, System.Drawing @"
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
  class Overlay : System.Windows.Forms.Form {
    protected override bool ShowWithoutActivation { get { return true; } }
    protected override System.Windows.Forms.CreateParams CreateParams { get { var c = base.CreateParams; c.ExStyle |= 0x80000 | 0x20 | 0x80 | 0x8000000 | 8; return c; } } }
  // an unseen window over the whole screen that lets the mouse through (layered, transparent, topmost, never active)
  public static void Cover() { var t = new System.Threading.Thread(() => { var f = new Overlay { FormBorderStyle = System.Windows.Forms.FormBorderStyle.None, ShowInTaskbar = false, Opacity = 0.01,
      StartPosition = System.Windows.Forms.FormStartPosition.Manual, Bounds = System.Windows.Forms.SystemInformation.VirtualScreen, Text = "overlay" };
    System.Windows.Forms.Application.Run(f); }); t.SetApartmentState(System.Threading.ApartmentState.STA); t.IsBackground = true; t.Start(); }
  public static void LeftClick(int x, int y) { SetCursorPos(x, y); System.Threading.Thread.Sleep(200); mouse_event(2, 0, 0, 0, UIntPtr.Zero); System.Threading.Thread.Sleep(60); mouse_event(4, 0, 0, 0, UIntPtr.Zero); }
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
& "$PSScriptRoot\test-copy.ps1" -Build $Build -Dest $root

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
# (the runner's Windows complains about its paging file on some starts, in a window in the middle of the desktop, where the clicks go)
Get-Process SystemPropertiesPerformance -ErrorAction SilentlyContinue | ForEach-Object { "put away: $($_.ProcessName)"; Stop-Process -Id $_.Id -Force }

$failed = @()
# a dialog on the screen that nobody asked for: whose it is and what it says
function Dialogs {
    foreach ($d in [W]::All("#32770", 0)) {
        $e = [System.Windows.Automation.AutomationElement]::FromHandle([IntPtr][long]$d.Split("|")[0])
        $texts = $e.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition) | ForEach-Object { $_.Current.Name } | Where-Object { $_ }
        "dialog $d of $((Get-Process -Id $e.Current.ProcessId).ProcessName), '$($e.Current.Name)': $($texts -join ' / ')"
    }
}
function Try-Click($name, $x, $y) {
    "--- $name at $x,$y : $([W]::Chain($x, $y))"
    Dialogs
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
if (-not $ex) { throw "no Explorer window" }
$h = [IntPtr][long]$ex.Split("|")[0]
foreach ($round in "plain", "covered") {
    if ($round -eq "covered") { [W]::Cover(); Start-Sleep 2 }
    [void][W]::ShowWindow($h, 9)
    [void][W]::SetWindowPos($h, [IntPtr]::Zero, 20, 20, 900, 600, 0x40)
    Start-Sleep 2
    $e = Element ([System.Windows.Automation.AutomationElement]::FromHandle($h)) "Notes.txt"
    if (-not $e) { $e = Element ([System.Windows.Automation.AutomationElement]::FromHandle($h)) "Notes" }
    if ($e) { $r = $e.Current.BoundingRectangle; Try-Click "$round-1-file" ([int]($r.X + 40)) ([int]($r.Y + $r.Height / 2)) } else { $failed += "$round-1-file (not found)" }
    Try-Click "$round-2-empty" 700 480
    (New-Object -ComObject Shell.Application).MinimizeAll()
    Start-Sleep 3
    # (the runner's icons stand in the first column: the Recycle Bin, then shortcuts)
    Try-Click "$round-3-desktop-shortcut" 38 130
    Try-Click "$round-4-desktop-empty" 600 420
}
# the commands, by their access keys, in Explorer and on the desktop (its last icon of the first column is Desk.txt)
[void][W]::ShowWindow($h, 9)
Start-Sleep 2
$desk = [Environment]::GetFolderPath("Desktop")
$e = Element ([System.Windows.Automation.AutomationElement]::FromHandle($h)) "Notes.txt"
if (-not $e) { $e = Element ([System.Windows.Automation.AutomationElement]::FromHandle($h)) "Notes" }
$r = $e.Current.BoundingRectangle
foreach ($t in @(@("explorer", ([int]($r.X + 40)), ([int]($r.Y + $r.Height / 2)), "$demo\Notes.txt"), @("desktop", 38, 522, "$desk\Desk.txt"))) {
    $name, $x, $y, $file = $t
    if ($name -eq "desktop") { (New-Object -ComObject Shell.Application).MinimizeAll(); Start-Sleep 3 }
    [System.Windows.Forms.Clipboard]::Clear()
    [W]::RightClick($x, $y); Start-Sleep 2; [System.Windows.Forms.SendKeys]::SendWait("c"); Start-Sleep 2
    $got = @([System.Windows.Forms.Clipboard]::GetFileDropList())
    "$name, copy: $($got -join ' ; ')"
    "  formats: $(@([System.Windows.Forms.Clipboard]::GetDataObject().GetFormats()) -join ', ')"
    if ($got -notcontains $file) { $failed += "$name copy" }
    [W]::RightClick($x, $y); Start-Sleep 2; [System.Windows.Forms.SendKeys]::SendWait("m"); Start-Sleep 2
    Shot "$name-rename"
    [System.Windows.Forms.SendKeys]::SendWait("Renamed{ENTER}"); Start-Sleep 2
    $now = @(Get-ChildItem (Split-Path $file) | ForEach-Object Name)
    "$name, rename: $($now -join ' ; ')"
    if (-not ($now -like "Renamed*")) { $failed += "$name rename" }
    $file = Join-Path (Split-Path $file) "Renamed.txt"
    [System.Windows.Forms.Clipboard]::Clear()
    [W]::RightClick($x, $y); Start-Sleep 2; [System.Windows.Forms.SendKeys]::SendWait("t"); Start-Sleep 2
    $got = @([System.Windows.Forms.Clipboard]::GetFileDropList())
    $effect = [System.Windows.Forms.Clipboard]::GetDataObject().GetData("Preferred DropEffect")
    $effect = if ($effect) { $effect.ReadByte() } else { 0 }
    "$name, cut: $($got -join ' ; ') (effect $effect)"
    if ($got -notcontains $file -or -not ($effect -band 2)) { $failed += "$name cut" }
    [System.Windows.Forms.Clipboard]::Clear()
    $before = [W]::All("#32770", 0)
    [W]::RightClick($x, $y); Start-Sleep 2; [System.Windows.Forms.SendKeys]::SendWait("r"); Start-Sleep 3
    Shot "$name-properties"
    $sheet = @([W]::All("#32770", 0) | Where-Object { $_ -notin $before })
    "$name, properties: $($sheet -join ' ; ')"
    if (-not $sheet) { $failed += "$name properties" }
    foreach ($w in $sheet) { [void][W]::PostMessageW([IntPtr][long]$w.Split("|")[0], 0x10, [IntPtr]::Zero, [IntPtr]::Zero) }
    Start-Sleep 1
    [W]::RightClick($x, $y); Start-Sleep 2; [System.Windows.Forms.SendKeys]::SendWait("d"); Start-Sleep 3
    Shot "$name-delete"
    $bin = @((New-Object -ComObject Shell.Application).Namespace(10).Items() | ForEach-Object { $_.ExtendedProperty("System.Recycle.DeletedFrom") })
    "$name, delete: there still $(Test-Path $file), the Recycle Bin has from: $($bin -join ' ; ')"
    if ((Test-Path $file) -or $bin -notcontains (Split-Path $file)) { $failed += "$name delete" }
    # New > Folder, whose name is then open for editing
    [W]::RightClick(600, 420); Start-Sleep 3; [System.Windows.Forms.SendKeys]::SendWait("w"); Start-Sleep 2
    Shot "$name-new"
    [System.Windows.Forms.SendKeys]::SendWait("f"); Start-Sleep 3
    [System.Windows.Forms.SendKeys]::SendWait("Made here{ENTER}"); Start-Sleep 2
    Shot "$name-new-made"
    $now = @(Get-ChildItem (Split-Path $file) | ForEach-Object Name)
    "$name, new folder: $($now -join ' ; ')"
    if ($now -notcontains "Made here") { $failed += "$name new folder" }
    $before = [W]::All("", $app.Id)
    [W]::RightClick(600, 420); Start-Sleep 2
    $open = @([W]::All("", $app.Id) | Where-Object { $_ -notin $before })
    [W]::LeftClick(560, 300); Start-Sleep 2
    $left = @([W]::All("", $app.Id) | Where-Object { $_ -notin $before })
    "$name, click elsewhere: open $($open.Count), left $($left.Count)"
    if (-not $open -or $left) { $failed += "$name click elsewhere" }
}
Copy-Item "$root\data\moon-explorer.log" $Out -ErrorAction SilentlyContinue
"---- log"; Get-Content "$root\data\moon-explorer.log" -ErrorAction SilentlyContinue | Select-Object -Last 80
Stop-Process -Id $app.Id -Force -ErrorAction SilentlyContinue
if ($failed) { Write-Host "failed: $($failed -join ', ')"; exit 1 }
"the menu opened every time, and its commands worked"
