# How much the program does while nobody touches it, with our desktop shown.
param([string]$Exe = "$PSScriptRoot\..\target\release\lucidesk.exe", [int]$Settle = 14)
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class Q {
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindow(string c, string t);
  [DllImport("user32.dll")] public static extern IntPtr SendMessage(IntPtr w, uint m, IntPtr a, IntPtr b);
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr w, uint m, IntPtr a, IntPtr b);
  [DllImport("user32.dll")] public static extern bool GetCursorPos(out long p);
}
'@
$ini = [IO.Path]::ChangeExtension((Resolve-Path $Exe), 'ini')
$kept = if (Test-Path $ini) { [IO.File]::ReadAllText($ini) } else { $null }
[IO.File]::WriteAllText($ini, "aloud=0`nsetup=1`ndesktop=1`n")
$p = Start-Process $Exe -PassThru
try {
  Start-Sleep $Settle
  $bar = [Q]::FindWindow('LucideskBar', [NullString]::Value)
  foreach ($i in 1..4) {
    $f = [int64][Q]::SendMessage($bar, 0x8004, [IntPtr]0, [IntPtr]0) -band 0xffff; $at = 0L; [void][Q]::GetCursorPos([ref]$at)
    $p.Refresh(); $cpu = $p.TotalProcessorTime.TotalMilliseconds; Start-Sleep 4; $p.Refresh(); $to = 0L; [void][Q]::GetCursorPos([ref]$to)
    $f2 = [int64][Q]::SendMessage($bar, 0x8004, [IntPtr]0, [IntPtr]0) -band 0xffff
    'frames {0} -> {1}, {2:N0} ms in 4 s, {3:N1} MB, pointer moved: {4}' -f $f, $f2, ($p.TotalProcessorTime.TotalMilliseconds - $cpu), ($p.PrivateMemorySize64/1MB), ($at -ne $to)
  }
  $p.Threads | Sort-Object { -$_.TotalProcessorTime.TotalMilliseconds } | Select-Object -First 4 | ForEach-Object { 'thread {0}: {1:N0} ms' -f $_.Id, $_.TotalProcessorTime.TotalMilliseconds }
} finally {
  [void][Q]::PostMessage($bar, 0x10, [IntPtr]0, [IntPtr]0); if (-not $p.WaitForExit(5000)) { $p.Kill() }
  if ($null -ne $kept) { [IO.File]::WriteAllText($ini, $kept) } else { Remove-Item $ini, ([IO.Path]::ChangeExtension($ini, 'places')) -ErrorAction SilentlyContinue }
}
