# Opens the menu of the free desktop of the running program, looks into "New", sorts nothing
# and presses Refresh. Takes a few seconds; pictures go to target\shots.
param([string]$Out = "$PSScriptRoot\..\target\shots")
Add-Type -AssemblyName System.Drawing
Add-Type @'
using System; using System.Collections.Generic; using System.Runtime.InteropServices;
public static class D {
  [StructLayout(LayoutKind.Sequential)] public struct R { public int L, T, X, B; }
  [StructLayout(LayoutKind.Sequential)] public struct P { public int X, Y; }
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern IntPtr FindWindowEx(IntPtr p, IntPtr a, string c, string t);
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr w, uint m, IntPtr a, IntPtr b);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr w, out R r);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern bool GetCursorPos(out P p);
  [DllImport("user32.dll")] public static extern bool SetProcessDpiAwarenessContext(IntPtr c);
  public static List<IntPtr> All(string c) { var l = new List<IntPtr>(); var w = IntPtr.Zero; while ((w = FindWindowEx(IntPtr.Zero, w, c, null)) != IntPtr.Zero) l.Add(w); return l; }
}
'@
[void][D]::SetProcessDpiAwarenessContext([IntPtr]-4)
New-Item -ItemType Directory -Force $Out | Out-Null
function At($x, $y) { [IntPtr](($y -shl 16) -bor ($x -band 0xffff)) }
function Shot($name) {
  $b = $null; foreach ($w in [D]::All('LucideskPopup')) { $r = New-Object D+R; [void][D]::GetWindowRect($w, [ref]$r); if (-not $b) { $b = $r } else { $b.L = [Math]::Min($b.L, $r.L); $b.T = [Math]::Min($b.T, $r.T); $b.X = [Math]::Max($b.X, $r.X); $b.B = [Math]::Max($b.B, $r.B) } }
  $i = New-Object Drawing.Bitmap ($b.X - $b.L), ($b.B - $b.T); $g = [Drawing.Graphics]::FromImage($i); $g.CopyFromScreen($b.L, $b.T, 0, 0, $i.Size); $i.Save("$Out\$name.png"); $g.Dispose(); $i.Dispose()
}
function Open() {
  $script:t = [Diagnostics.Stopwatch]::StartNew()
  [void][D]::PostMessage($desk, 0x204, [IntPtr]2, (At ($mx - $dr.L) ($my - $dr.T))); [void][D]::PostMessage($desk, 0x205, [IntPtr]0, (At ($mx - $dr.L) ($my - $dr.T)))
  while ($t.ElapsedMilliseconds -lt 8000 -and [D]::All('LucideskPopup').Count -eq 0) { Start-Sleep -Milliseconds 10 }
  $ms = $t.ElapsedMilliseconds; Start-Sleep -Milliseconds 450; $ms
}
$bad = 0; $was = New-Object D+P; [void][D]::GetCursorPos([ref]$was)
$desk = [D]::All('LucideskDesktop')[0]; $dr = New-Object D+R; [void][D]::GetWindowRect($desk, [ref]$dr)
$mx, $my = 900, 120
[void][D]::SetCursorPos($mx, $my)
"menu of the desktop after $(Open) ms"
Shot 'desk-menu'
$m = [D]::All('LucideskPopup')[0]; $r = New-Object D+R; [void][D]::GetWindowRect($m, [ref]$r)
# From the keyboard: "New" is found by its letter, the arrow opens it.
$front = $m
[void][D]::PostMessage($front, 0x100, [IntPtr]0x4E, [IntPtr]0); [void][D]::PostMessage($front, 0x100, [IntPtr]0x4E, [IntPtr]0); [void][D]::PostMessage($front, 0x100, [IntPtr]0x27, [IntPtr]0)
Start-Sleep -Milliseconds 900
$n = [D]::All('LucideskPopup').Count; "menus open after New: $n"; if ($n -ne 2) { $bad = 1 }
Shot 'desk-menu-new'
foreach ($k in 1..2) { $a = [D]::All('LucideskPopup'); if ($a.Count) { [void][D]::PostMessage($a[0], 0x100, [IntPtr]0x1B, [IntPtr]0) }; Start-Sleep -Milliseconds 200 }
$n = [D]::All('LucideskPopup').Count; "menus open after Escape twice: $n"; if ($n) { $bad = 1 }
"again after $(Open) ms"
$m = [D]::All('LucideskPopup')[0]
foreach ($k in 0x52, 0x0D) { [void][D]::PostMessage($m, 0x100, [IntPtr]$k, [IntPtr]0) } # R, Enter
Start-Sleep -Milliseconds 700
$n = [D]::All('LucideskPopup').Count; "menus open after Refresh: $n"; if ($n) { $bad = 1 }
[void][D]::SetCursorPos($was.X, $was.Y)
"$(if ($bad) { 'FAIL' } else { 'PASS' })"; exit $bad
