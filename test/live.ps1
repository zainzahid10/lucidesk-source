# Runs the real program on this desktop, uses it, and checks that it leaves nothing behind.
# Only posts messages to its own windows: the mouse and keyboard stay yours, unless -Mouse
# lends the pointer for three seconds (with -Desk: shows the desktop for a second). It never switches a radio. The volume moves by a few
# percent and back. The Hub shows your own windows, so look before you share its pictures.
param([string]$Out = "$PSScriptRoot\..\target\shots", [string]$Exe = "$PSScriptRoot\..\target\release\lucidesk.exe", [string]$Find = 'character map', [string]$Process = 'charmap', [switch]$Bottom, [switch]$Slow, [switch]$Mouse, [switch]$Desk)
$env:LUCIDESK_KEEP_LOCK = 1
$ErrorActionPreference = 'Stop'
Add-Type -ReferencedAssemblies System.Drawing @'
using System; using System.Drawing; using System.Drawing.Imaging; using System.Runtime.InteropServices;
public static class W {
  [StructLayout(LayoutKind.Sequential)] public struct R { public int L, T, Rt, B; }
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindow(string c, string t);
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr w, uint m, IntPtr a, IntPtr b);
  [DllImport("user32.dll")] public static extern IntPtr SendMessage(IntPtr w, uint m, IntPtr a, IntPtr b);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern bool GetCursorPos(out R p);
  [DllImport("user32.dll")] public static extern bool IsZoomed(IntPtr w);
  [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr w, IntPtr dc, uint f);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr w, out R r);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr w);
  [StructLayout(LayoutKind.Sequential)] struct I { public uint S, T; }
  [DllImport("user32.dll")] static extern bool GetLastInputInfo(ref I i);
  public static int Untouched() { I i; i.S = 8; i.T = 0; GetLastInputInfo(ref i); return Environment.TickCount - (int)i.T; }
  [DllImport("user32.dll")] public static extern IntPtr GetWindow(IntPtr w, uint how);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr w);
  public static bool Above(IntPtr a, IntPtr b) { for (var w = a; w != IntPtr.Zero; w = GetWindow(w, 2)) if (w == b) return true; return false; }
  [DllImport("user32.dll")] static extern IntPtr WindowFromPoint(long p);
  [DllImport("user32.dll")] static extern IntPtr GetAncestor(IntPtr w, uint how);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetClassName(IntPtr w, System.Text.StringBuilder s, int n);
  public static IntPtr At(int x, int y) { return GetAncestor(WindowFromPoint(((long)y << 32) | (uint)x), 2); }
  public static string Order() { var s = ""; int n = 0; for (var w = GetWindow(FindWindow("LucideskBar", null), 0); w != IntPtr.Zero && n < 14; w = GetWindow(w, 2)) if (IsWindowVisible(w)) { R r = Rect(w); if (r.Rt - r.L > 300 && r.B - r.T > 200) { s += Class(w) + (IsIconic(w) ? "(min) " : " "); n++; } } return s; }
  public static string Class(IntPtr w) { var s = new System.Text.StringBuilder(80); GetClassName(w, s, 80); return s.ToString(); }
  [DllImport("user32.dll")] public static extern bool IsWindow(IntPtr w);
  [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr w);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] static extern bool SystemParametersInfo(uint a, uint b, out R r, uint c);
  [DllImport("user32.dll")] public static extern IntPtr SetThreadDpiAwarenessContext(IntPtr c);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetWindowText(IntPtr w, System.Text.StringBuilder s, int n);
  public static string Title(IntPtr w) { var s = new System.Text.StringBuilder(200); GetWindowText(w, s, 200); return s.ToString(); }
  public static string Area() { R r; SystemParametersInfo(0x30, 0, out r, 0); return r.L+","+r.T+","+r.Rt+","+r.B; }
  public static R Rect(IntPtr w) { R r; GetWindowRect(w, out r); return r; }
  public static void Shot(IntPtr w, string f) { R r = Rect(w); using (var b = new Bitmap(r.Rt-r.L, r.B-r.T)) { using (var g = Graphics.FromImage(b)) { var dc = g.GetHdc(); PrintWindow(w, dc, 2); g.ReleaseHdc(dc); } b.Save(f, ImageFormat.Png); } }
}
'@
Add-Type @'
using System; using System.Runtime.InteropServices;
[ComImport, Guid("5CDF2C82-841E-4546-9722-0CF74078229A"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)] interface IVol { int a(); int b(); int c(); int d(); int Set(float v, IntPtr g); int e(); int Get(out float v); }
[ComImport, Guid("D666063F-1587-4E43-81F1-B948E807363F"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)] interface IDev { int Activate(ref Guid id, int ctx, IntPtr p, [MarshalAs(UnmanagedType.IUnknown)] out object o); }
[ComImport, Guid("A95664D2-9614-4F35-A746-DE8DB63617E6"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)] interface IEnum { int a(); int Default(int flow, int role, out IDev d); }
[ComImport, Guid("BCDE0395-E52F-467C-8E3D-C4579291692E")] class Enumerator { }
public static class Vol {
  static IVol V() { IDev d; Marshal.ThrowExceptionForHR(((IEnum)new Enumerator()).Default(0, 1, out d)); var id = typeof(IVol).GUID; object o; Marshal.ThrowExceptionForHR(d.Activate(ref id, 23, IntPtr.Zero, out o)); return (IVol)o; }
  public static float Get() { float v; V().Get(out v); return v; }
  public static void Set(float v) { V().Set(v, IntPtr.Zero); }
}
'@
[void][W]::SetThreadDpiAwarenessContext([IntPtr]-4)
$loud = try { [Vol]::Get() } catch { $null }
function Test-That($what, $ok) { if (-not $ok) { throw "FAILED: $what (mouse or key last used $([W]::Untouched()) ms ago)" }; "ok   $what" }
function Wait-For($what, [scriptblock]$check) { foreach ($i in 1..60) { if (& $check) { return "ok   $what" }; Start-Sleep -Milliseconds 100 }; throw "TIMED OUT: $what (mouse or key last used $([W]::Untouched()) ms ago)" }
function Send-Text($w, $text) { foreach ($c in $text.ToCharArray()) { [void][W]::PostMessage($w, 0x102, [IntPtr][int]$c, [IntPtr]0) } }
function Send-Click($w, $x, $y) { [void][W]::PostMessage($w, 0x202, [IntPtr]0, [IntPtr](($y -shl 16) -bor $x)) }

function Get-Spot($w, $i) { $v = [int64][W]::SendMessage($w, 0x8003, [IntPtr]$i, [IntPtr]0); @(($v -band 0xffff), ($v -shr 16)) }
function Send-Spot($i) { $at = Get-Spot $bar $i; Send-Click $bar $at[0] $at[1] }
function Get-Frames($what) {
  $v = [int64][W]::SendMessage($bar, 0x8004, [IntPtr]0, [IntPtr]0)
  '     {0}: {1} frames, {2:N1} ms of work each, longest wait {3:N0} ms' -f $what, ($v -band 0xffff), ((($v -shr 16) -band 0xffffff)/1000), ((($v -shr 40) -band 0xffffff)/1000)
}
function Find-Files { $script:files = [W]::FindWindow('LucideskFiles', [NullString]::Value); $files -ne 0 -and [W]::IsWindowVisible($files) }

if ([W]::FindWindow('LucideskBar', [NullString]::Value) -ne 0) { throw 'Lucidesk is already running' }
$mine = -not (Get-Process $Process -ErrorAction SilentlyContinue)
$before = [W]::Area()
# A folder of its own, so no picture shows anything of yours.
$demo = Join-Path (Resolve-Path "$PSScriptRoot\..\target") 'Demo'
Remove-Item $demo -Recurse -Force -ErrorAction SilentlyContinue
foreach ($d in 'Holiday photos', 'Invoices', 'Music sketches', 'Recipes', 'Travel plans') { [void](New-Item -ItemType Directory "$demo\$d") }
foreach ($n in 1..40) { Set-Content "$demo\Recipes\Recipe $n.txt" 'x' }
Add-Type -AssemblyName System.Drawing
$i = 0
foreach ($c in 'SteelBlue', 'SandyBrown', 'SeaGreen', 'Orchid') {
  $i++; $b = New-Object Drawing.Bitmap 640, 420; $g = [Drawing.Graphics]::FromImage($b); $g.Clear([Drawing.Color]::$c)
  $g.FillEllipse([Drawing.Brushes]::White, 60 * $i, 60, 150, 150); $g.Dispose(); $b.Save("$demo\Picture $i.png"); $b.Dispose()
}
Set-Content "$demo\Notes.txt" 'hello'; Set-Content "$demo\Budget.csv" 'a,b'; Set-Content "$demo\Page.html" '<p>hello'
$options = @(); if ($Bottom) { $options += '--bottom' }; if ($Slow) { $options += '--slow' }; $options += '--open'; $options += "`"$demo`""
$ini = [IO.Path]::ChangeExtension((Resolve-Path $Exe), 'ini')
$kept = if (Test-Path $ini) { [IO.File]::ReadAllText($ini) } else { $null }
[void](New-Item -ItemType Directory -Force $Out)
# Quiet, and with the setup only when it is what we look at. Everything is put back at the end.
[IO.File]::WriteAllText($ini, "aloud=0`nsetup=$(if ($Desk) { 0 } else { 1 })`n")
function Get-Window($class) { [W]::FindWindow($class, [NullString]::Value) }
function Get-Count { $n = 0; while (([W]::SendMessage($bar, 0x8003, [IntPtr]$n, [IntPtr]0)) -ne [IntPtr]0) { $n++ }; $n }
function Get-Volume { [int64][W]::SendMessage($bar, 0x8003, [IntPtr]1000, [IntPtr]0) }
function Send-Key($w, $key) { [void][W]::PostMessage($w, 0x100, [IntPtr]$key, [IntPtr]0) }
function Send-Touch($i) { $at = Get-Spot $panel $i; if (-not $at[0]) { throw "FAILED: touch $i is not there (panel open: $([W]::IsWindowVisible($panel)), mouse or keyboard last used $([W]::Untouched()) ms ago)" }; Send-Click $panel $at[0] $at[1] }
$esc = [string][char]27
# A click of yours elsewhere folds the panel, so open it again when it is gone.
function Send-Said($text) {
  foreach ($try in 1..3) {
    if (-not [W]::IsWindowVisible($panel)) { [void][W]::PostMessage($bar, 0x312, [IntPtr]2, [IntPtr]0); Start-Sleep -Milliseconds 700 }
    if ([W]::IsWindowVisible($panel)) { return Send-Text $panel "$text`r" }
  }
}
$p = Start-Process $Exe $options -PassThru
$wait = if ($Slow) { 5200 } else { 800 }
try {
  Wait-For 'the bar appears' { $script:bar = Get-Window 'LucideskBar'; $bar -ne 0 -and [W]::IsWindowVisible($bar) }
  $fx = Get-Window 'LucideskFx'; $hub = Get-Window 'LucideskHub'; $panel = Get-Window 'LucideskPanel'
  if ($Slow) {
    Wait-For 'the effect shows' { [W]::IsWindowVisible($fx) }
    foreach ($n in 1..4) { Start-Sleep -Milliseconds 700; [W]::Shot($fx, "$Out\assemble-$n.png") }
  }
  Wait-For 'Files opens' { Find-Files }
  Start-Sleep -Milliseconds ($wait + 1200)
  if ($Desk) {
    $desktop = Get-Window 'LucideskDesktop'; $explorer = Get-Window 'Progman'; $taskbar = Get-Window 'Shell_TrayWnd'
    Wait-For 'the setup greets a new user' { [W]::IsWindowVisible($panel) }
    Start-Sleep -Milliseconds 700; [W]::Shot($panel, "$Out\setup-1.png")
    Send-Touch 8; Start-Sleep -Milliseconds 300; Send-Touch 9; Start-Sleep -Milliseconds 300
    Send-Touch 6; Start-Sleep -Milliseconds 300
    Send-Touch 13; Send-Touch 14; Start-Sleep -Milliseconds 300; [W]::Shot($panel, "$Out\setup-2.png")
    Test-That 'our desktop waits for a yes' (-not [W]::IsWindowVisible($desktop))
    Send-Touch 15
    Wait-For 'the desktop changes' { [W]::IsWindowVisible($desktop) }
    Start-Sleep -Milliseconds 2600; Get-Frames 'the new desktop'
    [W]::Shot($panel, "$Out\setup-3.png"); [W]::Shot($desktop, "$Out\desktop.png")
    $dressed = [IO.File]::ReadAllText($ini)
    Test-That 'the Windows taskbar is gone' (-not [W]::IsWindowVisible($taskbar))
    Test-That 'it lies above the desktop of Windows' ([W]::Above($desktop, $explorer))
    $r = [W]::Rect($bar); Test-That 'the bar is at the lower edge' ($r.T -gt 300)
    Test-That 'and below every window' ([W]::Above($files, $desktop) -and [W]::Above($bar, $desktop))
    Send-Touch 12; Wait-For 'the setup closes' { -not [W]::IsWindowVisible($panel) }
    # Called by its name: it drops in from above, and neither a panel nor the keyboard moves.
    $orb = Get-Window 'LucideskOrb'
    [void][W]::PostMessage($bar, 0x8003, [IntPtr]1001, [IntPtr]0)
    Wait-For 'the assistant drops in' { [W]::IsWindowVisible($orb) -and [W]::Rect($orb).T -eq 0 }
    Test-That 'and takes nothing away' (-not [W]::IsWindowVisible($panel) -and [W]::Class([W]::GetForegroundWindow()) -notin 'LucideskOrb', 'LucideskPanel')
    $p.Refresh(); $busy = $p.TotalProcessorTime.TotalMilliseconds; Start-Sleep -Milliseconds 2000; $p.Refresh()
    '     the assistant on the screen: {0:N0} % of one core' -f (($p.TotalProcessorTime.TotalMilliseconds - $busy) / 20)
    Send-Click $orb 400 100
    Wait-For 'a press sends it away' { -not [W]::IsWindowVisible($orb) }
    [void][W]::PostMessage($files, 0x10, [IntPtr]0, [IntPtr]0); Wait-For 'Files closes' { -not (Find-Files) }
    $at = Get-Spot $desktop 0; $there = [IntPtr](($at[1] -shl 16) -bor $at[0])
    [void][W]::PostMessage($desktop, 0x200, [IntPtr]0, $there); Start-Sleep -Milliseconds 500; [W]::Shot($desktop, "$Out\desktop-hover.png")
    [void][W]::PostMessage($desktop, 0x203, [IntPtr]0, $there); Wait-For 'a double click on This PC opens Files' { Find-Files }
    Start-Sleep -Milliseconds 900
    Test-That "it is our This PC (title $([W]::Title($files)))" ([W]::Title($files) -eq 'This PC')
    [W]::Shot($files, "$Out\this-pc.png")
    # The first drive is chosen with an arrow and opened, and Backspace comes back.
    Send-Key $files 0x27; Start-Sleep -Milliseconds 200; Send-Text $files "`r"
    Wait-For 'a drive opens' { [W]::Title($files) -match '^[A-Z]:' }
    Start-Sleep -Milliseconds 700; Send-Text $files ([string][char]8); Wait-For 'and Backspace leads back to This PC' { [W]::Title($files) -eq 'This PC' }
    Start-Sleep -Milliseconds 600
    # The assistant, by typing
    [void][W]::PostMessage($bar, 0x312, [IntPtr]2, [IntPtr]0); Wait-For 'the assistant comes' { [W]::IsWindowVisible($panel) }
    Start-Sleep -Milliseconds 600; Send-Said "what time is it"
    Send-Said "timer 10 minutes"; Send-Said "stop the timer"; Send-Said "why is the sky blue"
    Start-Sleep -Milliseconds 1200; [W]::Shot($panel, "$Out\talk.png")
    if (Get-ChildItem "$(Split-Path $Exe)\ai\*.gguf" -ErrorAction SilentlyContinue) {
      # The real model answers: wait until its helper has worked and is quiet again.
      Wait-For 'the model starts' { Get-Process llama-server -ErrorAction SilentlyContinue }
      $t = [Diagnostics.Stopwatch]::StartNew(); $last = -1; $calm = 0
      while ($t.Elapsed.TotalSeconds -lt 70 -and $calm -lt 5) {
        Start-Sleep -Seconds 1; $h = Get-Process llama-server -ErrorAction SilentlyContinue; $now = $h.CPU
        if ($h.WorkingSet64 -gt 500MB -and $now - $last -lt 0.05) { $calm++ } else { $calm = 0 }; $last = $now
      }
      "     the model: calm after {0:0} s, {1:N1} GB working set, {2:N1} GB private" -f $t.Elapsed.TotalSeconds, ($h.WorkingSet64 / 1GB), ($h.PrivateMemorySize64 / 1GB)
      [W]::Shot($panel, "$Out\talk-model.png")
    }
    $mine = -not (Get-Process $Process -ErrorAction SilentlyContinue)
    Send-Said "$Find kholo"; Wait-For "it opens $Process" { Get-Process $Process -ErrorAction SilentlyContinue }
    Start-Sleep -Milliseconds 1200
    if ($mine) {
      Send-Said "close $Find"; Wait-For 'and closes it' { -not (Get-Process $Process -ErrorAction SilentlyContinue) }
    }
    Start-Sleep -Milliseconds 900
    if (-not [W]::IsWindow($files)) { throw 'FAILED: the Files window is gone' }
    # Win+D brings the desktop of Windows forward: ours must come along, and go back again.
    if ($Mouse) {
      $shell = New-Object -ComObject Shell.Application; $shell.ToggleDesktop(); Start-Sleep -Milliseconds 1300
      $seen = [W]::At(960, 900); "     in front: $([W]::Class([W]::GetForegroundWindow())), order: $([W]::Order())"; $shell.ToggleDesktop(); Start-Sleep -Milliseconds 1000
      Test-That "Win+D shows our desktop (saw $([W]::Class($seen)))" ($seen -eq $desktop)
      Test-That 'and it goes back below the windows' ([W]::Above($files, $desktop))
    }
    [void][W]::PostMessage($files, 0x10, [IntPtr]0, [IntPtr]0)
    Start-Sleep 14
    $n1 = [int64][W]::SendMessage($bar, 0x8004, [IntPtr]0, [IntPtr]0) -band 0xffff; $c1 = New-Object W+R; [void][W]::GetCursorPos([ref]$c1); [W]::Shot($panel, "$Out\panel-rest.png")
    $p.Refresh(); $cpu = $p.TotalProcessorTime.TotalMilliseconds; Start-Sleep 8; $p.Refresh()
    'with the new desktop, at rest: {0:N1} MB private, {1:N1} MB working set, {2:N0} ms of processor time in 8 s' -f ($p.PrivateMemorySize64/1MB), ($p.WorkingSet64/1MB), ($p.TotalProcessorTime.TotalMilliseconds - $cpu)
    $n2 = [int64][W]::SendMessage($bar, 0x8004, [IntPtr]0, [IntPtr]0) -band 0xffff; $c2 = New-Object W+R; [void][W]::GetCursorPos([ref]$c2)
    "     frames $n1 -> $n2, panel open: $([W]::IsWindowVisible($panel)), pointer moved: $($c1.L -ne $c2.L -or $c1.T -ne $c2.T)"
    Send-Said "open setup"; Start-Sleep -Milliseconds 1500; [W]::Shot($panel, "$Out\setup-again.png"); Send-Touch 6; Start-Sleep -Milliseconds 200; Send-Touch 16
    Wait-For 'one press gives Windows back' { -not [W]::IsWindowVisible($desktop) }
    Wait-For 'with its taskbar' { [W]::IsWindowVisible($taskbar) }
    # Even when the program is killed, the taskbar must come back.
    [void][W]::PostMessage($bar, 0x10, [IntPtr]0, [IntPtr]0); [void]$p.WaitForExit(5000)
    [IO.File]::WriteAllText($ini, $dressed); $p = Start-Process $Exe -PassThru
    Wait-For 'the next start wears the same clothes' { -not [W]::IsWindowVisible($taskbar) }
    Start-Sleep -Milliseconds 800; $p.Kill()
    Wait-For 'the taskbar comes back after a crash' { [W]::IsWindowVisible($taskbar) }
  } else {
  Test-That "the bar has its own strip ($before -> $([W]::Area()))" ([W]::Area() -ne $before)
  if (-not $Slow) { Get-Frames 'opening Files' }
  [W]::Shot($files, "$Out\files.png"); [W]::Shot($bar, "$Out\bar.png")

  # ---- folders
  $at = Get-Spot $files 3
  [void][W]::PostMessage($files, 0x203, [IntPtr]0, [IntPtr](($at[1] -shl 16) -bor $at[0]))
  if ($Slow) { Start-Sleep -Milliseconds 1900; [W]::Shot($files, "$Out\lens.png") }
  Start-Sleep -Milliseconds $wait
  if (-not $Slow) { Get-Frames 'entering a folder' }
  Test-That "a double click enters the folder ($([W]::Title($files)))" ([W]::Title($files) -eq 'Recipes')
  Send-Text $files 'recipe 3'; Start-Sleep -Milliseconds 600; [W]::Shot($files, "$Out\filter.png")
  Send-Text $files $esc; Send-Text $files ([string][char]8); Start-Sleep -Milliseconds $wait
  Test-That 'Backspace goes back up' ([W]::Title($files) -eq 'Demo')
  if (-not $Slow) {
    Send-Text $files ([string][char]14)   # Ctrl+N
    Wait-For 'a new folder is made' { Test-Path "$demo\New folder" }
    Start-Sleep -Milliseconds 700
    Send-Key $files 0x71; Start-Sleep -Milliseconds 200; Send-Text $files (([string][char]8) * 10 + 'Ideas'); Start-Sleep -Milliseconds 300
    [W]::Shot($files, "$Out\rename.png"); Send-Text $files "`r"
    Wait-For 'and renamed' { (Test-Path "$demo\Ideas") -and -not (Test-Path "$demo\New folder") }
    # Copy and paste, only when the clipboard holds nothing but text that can be put back.
    Add-Type -AssemblyName System.Windows.Forms
    $clip = [Windows.Forms.Clipboard]::GetDataObject(); $formats = @(if ($clip) { $clip.GetFormats($false) })
    if (-not ($formats | Where-Object { $_ -notmatch 'Text|String|Locale|CanInclude|CanUpload|Clipboard' })) {
      $text = [Windows.Forms.Clipboard]::GetText()
      Start-Sleep -Milliseconds 600
      Send-Text $files 'budget'; Start-Sleep -Milliseconds 300; Send-Text $files ([string][char]3); Start-Sleep -Milliseconds 300
      Test-That 'Explorer would see the copied file' ([Windows.Forms.Clipboard]::GetFileDropList()[0] -like '*Budget.csv')
      Send-Text $files $esc; Send-Text $files ([string][char]22)
      Wait-For 'paste makes a copy beside it' { @(Get-ChildItem $demo -Filter 'Budget*').Count -eq 2 }
      if ($text) { [Windows.Forms.Clipboard]::SetText($text) } else { [Windows.Forms.Clipboard]::Clear() }
    } else { 'skip copy and paste: the clipboard holds something of yours' }
    foreach ($k in 1..4) {
      $at = Get-Spot $files $k; [void][W]::PostMessage($files, 0x203, [IntPtr]0, [IntPtr](($at[1] -shl 16) -bor $at[0])); Start-Sleep -Milliseconds 700
      if ([W]::Title($files) -eq 'Demo') { throw "FAILED: visit $k stayed in Demo" }
      Send-Text $files ([string][char]8); Start-Sleep -Milliseconds 650
      if ([W]::Title($files) -ne 'Demo') { throw "FAILED: visit $k came back to $([W]::Title($files)) (mouse or key last used $([W]::Untouched()) ms ago)" }
    }
    'ok   4 folders entered and left'
    [void][W]::PostMessage($files, 0x112, [IntPtr]0xF030, [IntPtr]0); Wait-For 'Files fills the screen' { [W]::IsZoomed($files) }
    Start-Sleep -Milliseconds 400
    [void][W]::PostMessage($files, 0x112, [IntPtr]0xF120, [IntPtr]0); Wait-For 'and comes back' { -not [W]::IsZoomed($files) }
  }
  [void][W]::PostMessage($files, 0x112, [IntPtr]0xF020, [IntPtr]0); Wait-For 'Files goes into the bar' { [W]::IsIconic($files) }
  if ($Slow) { Start-Sleep -Milliseconds 1300; [W]::Shot($fx, "$Out\collapse.png") }
  Start-Sleep -Milliseconds $wait
  if (-not $Slow) { Get-Frames 'putting Files away' }

  # ---- the panels
  Send-Spot ((Get-Count) - 1); Wait-For 'the Control panel opens' { [W]::IsWindowVisible($panel) }
  Start-Sleep -Milliseconds ($wait + 1500)
  if (-not $Slow) { Get-Frames 'opening the panel' }
  [W]::Shot($panel, "$Out\control.png")
  if (-not $Slow) {
    foreach ($k in 1..4) { Send-Touch 0; Start-Sleep -Milliseconds 350; if ($k -lt 4) { [W]::Shot($bar, "$Out\aura-$k.png") } }
    'ok   four auras and back to the first'
    $v = Get-Volume
    if ($v -ge 0 -and $v -lt 900) {
      [void][W]::PostMessage($bar, 0x20A, [IntPtr](120 -shl 16), [IntPtr]0); Start-Sleep -Milliseconds 900
      Test-That "the wheel turns the volume ($v -> $(Get-Volume))" ([Math]::Abs((Get-Volume) - $v - 40) -le 6)
      [W]::Shot($bar, "$Out\bar-volume.png")
      $at = Get-Spot $panel 1; $wide = 286 * 1.5
      $x = [int]($at[0] + ($v / 1000 - 0.5) * $wide); $point = [IntPtr](($at[1] -shl 16) -bor $x)
      [void][W]::PostMessage($panel, 0x201, [IntPtr]1, $point); [void][W]::PostMessage($panel, 0x202, [IntPtr]0, $point); Start-Sleep -Milliseconds 900
      Test-That "the slider brings it back ($(Get-Volume))" ([Math]::Abs((Get-Volume) - $v) -le 6)
    }
    Send-Touch 5; Start-Sleep -Milliseconds 900; [W]::Shot($panel, "$Out\networks.png")
  }
  Send-Text $panel $esc; Wait-For 'Escape closes it' { -not [W]::IsWindowVisible($panel) }
  Start-Sleep -Milliseconds $wait
  if (-not $Slow) {
    Send-Spot ((Get-Count) - 2); Wait-For 'the Time panel opens' { [W]::IsWindowVisible($panel) }
    Start-Sleep -Milliseconds 1100; [W]::Shot($panel, "$Out\time.png")
    Send-Touch 2; Start-Sleep -Milliseconds 1300; [W]::Shot($panel, "$Out\timer.png"); [W]::Shot($bar, "$Out\bar-timer.png")
    Send-Touch 3; Start-Sleep -Milliseconds 300; Send-Touch 4; 'ok   a timer started and stopped'
    Send-Spot ((Get-Count) - 2); Wait-For 'a second click closes it' { -not [W]::IsWindowVisible($panel) }
    Start-Sleep -Milliseconds $wait
  }

  # ---- the hub
  Send-Spot 0; Wait-For 'the Hub opens' { [W]::IsWindowVisible($hub) }
  if ($Slow) { foreach ($n in 1..3) { Start-Sleep -Milliseconds 1100; [W]::Shot($hub, "$Out\hub-opening-$n.png") } }
  Start-Sleep -Milliseconds ($wait + 1500)
  if (-not $Slow) { Get-Frames 'opening the Hub' }
  [W]::Shot($hub, "$Out\hub.png")
  $p.Refresh(); $open = $p.PrivateMemorySize64
  Send-Text $hub $Find; Start-Sleep -Milliseconds 1300; [W]::Shot($hub, "$Out\hub-search.png")
  if ($mine -and -not $Slow) {
    Send-Text $hub "`r"
    Wait-For "$Process starts" { (Get-Process $Process -ErrorAction SilentlyContinue).MainWindowHandle -as [int64] }
    Wait-For 'the Hub closes' { -not [W]::IsWindowVisible($hub) }
    Start-Sleep -Milliseconds 1500; [W]::Shot($bar, "$Out\bar-with-app.png")
    $w = (Get-Process $Process).MainWindowHandle; $spot = (Get-Count) - 4
    if ([W]::GetForegroundWindow() -ne $w) { Send-Spot $spot; Start-Sleep -Milliseconds 900 }
    Send-Spot $spot; Wait-For 'a click puts the window away' { [W]::IsIconic($w) }
    Start-Sleep -Milliseconds 900
    Send-Spot $spot; Wait-For 'another click brings it back' { -not [W]::IsIconic($w) }
    if ($Mouse) {
      $old = New-Object W+R; [void][W]::GetCursorPos([ref]$old); $at = Get-Spot $bar $spot
      [void][W]::SetCursorPos($at[0], $at[1]); Start-Sleep -Milliseconds 300; [void][W]::SetCursorPos($at[0] + 2, $at[1]); Start-Sleep -Milliseconds 1100
      $peek = Get-Window 'LucideskPeek'; $seen = [W]::IsWindowVisible($peek); $r = [W]::Rect($peek)
      $b = New-Object Drawing.Bitmap ($r.Rt - $r.L), ($r.B - $r.T); $g = [Drawing.Graphics]::FromImage($b); $g.CopyFromScreen($r.L, $r.T, 0, 0, $b.Size); $b.Save("$Out\peek.png"); $g.Dispose(); $b.Dispose()
      [void][W]::SetCursorPos($old.L, $old.T); Test-That 'a live look at the window' $seen
      Wait-For 'and it goes away' { -not [W]::IsWindowVisible($peek) }
    }
    # The middle button closes a window: it turns to dust.
    $at = Get-Spot $bar $spot; [void][W]::PostMessage($bar, 0x208, [IntPtr]0, [IntPtr](($at[1] -shl 16) -bor $at[0]))
    Wait-For "$Process closes" { -not (Get-Process $Process -ErrorAction SilentlyContinue) }
    Wait-For 'and turns to dust' { [W]::IsWindowVisible($fx) }
    Start-Sleep -Milliseconds 350; [W]::Shot($fx, "$Out\dust.png"); Start-Sleep -Milliseconds 900
    Get-Frames 'dust'
    Send-Spot 0; Wait-For 'the Hub opens again' { [W]::IsWindowVisible($hub) }; Start-Sleep -Milliseconds 900
    foreach ($k in 1..12) { Send-Key $hub 0x27; Start-Sleep -Milliseconds 40 }; Start-Sleep -Milliseconds 700; [W]::Shot($hub, "$Out\hub-turned.png")
    Send-Text $hub 'timer 90s'; Start-Sleep -Milliseconds 300; [W]::Shot($hub, "$Out\hub-timer.png"); Send-Text $hub "`r"
    Wait-For 'a typed timer closes the Hub' { -not [W]::IsWindowVisible($hub) }
  } else { Send-Text $hub $esc; Wait-For 'Escape closes the Hub' { -not [W]::IsWindowVisible($hub) } }
  Start-Sleep -Milliseconds $wait

  if (-not $Slow) {
    Send-Spot ((Get-Count) - 2); Start-Sleep -Milliseconds 1200; Send-Touch 3; Start-Sleep -Milliseconds 200; Send-Text $panel $esc; Start-Sleep -Milliseconds 700
    # Many windows opened and closed again must not leave memory behind.
    [void][W]::PostMessage($files, 0x10, [IntPtr]0, [IntPtr]0); Wait-For 'Files closes' { -not (Find-Files) }
    $use = {
      Send-Spot 1; [void](Wait-For 'open' { Find-Files }); Start-Sleep -Milliseconds 250
      [void][W]::PostMessage($files, 0x10, [IntPtr]0, [IntPtr]0); [void](Wait-For 'close' { -not (Find-Files) }); Start-Sleep -Milliseconds 500
      Send-Spot 0; [void](Wait-For 'hub' { [W]::IsWindowVisible($hub) }); Start-Sleep -Milliseconds 900; Send-Text $hub $esc; [void](Wait-For 'hub gone' { -not [W]::IsWindowVisible($hub) }); Start-Sleep -Milliseconds 300
    }
    & $use; Start-Sleep 1; $p.Refresh(); $m1 = $p.PrivateMemorySize64; $h1 = $p.HandleCount
    foreach ($k in 1..5) { & $use }
    Start-Sleep 1; $p.Refresh(); 'five more windows and hubs: {0:N1} -> {1:N1} MB, handles {2} -> {3}' -f ($m1/1MB), ($p.PrivateMemorySize64/1MB), $h1, $p.HandleCount
    $second = Start-Process $Exe -PassThru
    Wait-For 'a second copy steps aside' { $second.HasExited }
    Start-Sleep 9
    $p.Refresh(); $cpu = $p.TotalProcessorTime.TotalMilliseconds; Start-Sleep 10; $p.Refresh()
    "     at rest: hub {0}, panel {1}, last mouse or key {2:N0} s ago" -f [W]::IsWindowVisible($hub), [W]::IsWindowVisible($panel), [W]::Untouched()
    'memory (private): {0:N1} MB with the Hub open, {1:N1} MB at rest; working set {2:N1} MB' -f ($open/1MB), ($p.PrivateMemorySize64/1MB), ($p.WorkingSet64/1MB)
    'processor time in 10 s: {0:N0} ms' -f ($p.TotalProcessorTime.TotalMilliseconds - $cpu)
  }
  }
} finally {
  if ($null -ne $loud) { [Vol]::Set($loud) }
  if ($mine) { Get-Process $Process -ErrorAction SilentlyContinue | ForEach-Object { [void]$_.CloseMainWindow() } }
  if (-not $p.HasExited) { [void][W]::PostMessage($bar, 0x10, [IntPtr]0, [IntPtr]0); if (-not $p.WaitForExit(5000)) { $p.Kill(); 'had to stop it by force' } }
  Remove-Item $demo -Recurse -Force -ErrorAction SilentlyContinue
  if ($Desk -and $null -eq $kept) { Remove-Item ([IO.Path]::ChangeExtension($ini, "places")) -ErrorAction SilentlyContinue }
  if ($null -ne $kept) { [IO.File]::WriteAllText($ini, $kept) } else { Remove-Item $ini -ErrorAction SilentlyContinue }
}
Start-Sleep -Milliseconds 700
Test-That "the screen is as before ($([W]::Area()))" ([W]::Area() -eq $before)
'PASS, {0:N0} KB program' -f ((Get-Item $Exe).Length/1KB)
