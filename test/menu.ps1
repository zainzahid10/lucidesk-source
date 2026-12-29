# Shows the right-click menu for a file, a folder and the free room in one, checks that it is on the screen, and puts it away.
param([string]$Exe = "$PSScriptRoot\..\target\release\lucidesk.exe")
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class M {
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern IntPtr FindWindowEx(IntPtr p, IntPtr a, string c, string t);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr w, out uint p);
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr w, uint m, IntPtr a, IntPtr b);
  public static IntPtr Of(uint process, string c) { var w = IntPtr.Zero; while ((w = FindWindowEx(IntPtr.Zero, w, c, null)) != IntPtr.Zero) { uint p; GetWindowThreadProcessId(w, out p); if (p == process) return w; } return IntPtr.Zero; }
}
'@
$bad = 0
$root = (Resolve-Path "$PSScriptRoot\..").Path
foreach ($what in @($root, 'of'), @("$root\Cargo.toml", 'of'), @($root, 'in')) {
  $path, $place = $what
  $t = [Diagnostics.Stopwatch]::StartNew()
  $p = Start-Process $Exe -ArgumentList '--menu', "`"$path`"", 500, 300, '"5=Open|~|10=Rename"', $place, 1 -PassThru
  $null = $p.Handle
  while ($t.ElapsedMilliseconds -lt 8000 -and [M]::Of($p.Id, 'LucideskPopup') -eq [IntPtr]::Zero) { Start-Sleep -Milliseconds 20 }
  $up = [M]::Of($p.Id, 'LucideskPopup') -ne [IntPtr]::Zero; $ms = $t.ElapsedMilliseconds
  [void][M]::PostMessage([M]::Of($p.Id, 'LucideskPopup'), 0x10, [IntPtr]0, [IntPtr]0)
  $gone = $p.WaitForExit(4000); if (-not $gone) { $p.Kill() }
  "$(if ($up -and $gone -and $p.ExitCode -eq 0) { 'ok  ' } else { 'FAIL'; $bad = 1 }) menu $place $(Split-Path $path -Leaf): shown after $ms ms, put away: $gone"
}
exit $bad
