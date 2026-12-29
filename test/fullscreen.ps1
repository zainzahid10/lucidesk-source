# A window in front goes full screen and back, the way a film in a browser does. The bar of
# the running program has to leave and to return.
Add-Type -AssemblyName System.Windows.Forms
Add-Type 'using System;using System.Runtime.InteropServices;public class F{[DllImport("user32.dll",CharSet=CharSet.Unicode)]public static extern IntPtr FindWindow(string c,string n);[DllImport("user32.dll")]public static extern bool IsWindowVisible(IntPtr w);[DllImport("user32.dll")]public static extern bool SetForegroundWindow(IntPtr w);[DllImport("user32.dll")]public static extern IntPtr GetForegroundWindow();[DllImport("user32.dll")]public static extern bool SetProcessDpiAwarenessContext(IntPtr c);[DllImport("user32.dll")]public static extern void keybd_event(byte k,byte s,uint f,IntPtr e);}'
[void][F]::SetProcessDpiAwarenessContext([IntPtr]-4)
$bar = [F]::FindWindow('LucideskBar', [NullString]::Value); $bad = 0
function Look($what, $want) { $t = [Diagnostics.Stopwatch]::StartNew(); while ($t.ElapsedMilliseconds -lt 1500 -and [F]::IsWindowVisible($bar) -ne $want) { [System.Windows.Forms.Application]::DoEvents(); Start-Sleep -Milliseconds 10 }
  $ok = [F]::IsWindowVisible($bar) -eq $want; if (-not $ok) { $script:bad = 1 }; "$(if ($ok) { 'ok  ' } else { 'FAIL' }) $what (after $($t.ElapsedMilliseconds) ms)"; 1..30 | % { [System.Windows.Forms.Application]::DoEvents(); Start-Sleep -Milliseconds 10 } }
$f = New-Object System.Windows.Forms.Form; $f.Text = 'A film'; $f.BackColor = 'Black'; $f.Width = 700; $f.Height = 500; $f.Show()
[F]::keybd_event(0x87, 0, 0, [IntPtr]0); [F]::keybd_event(0x87, 0, 2, [IntPtr]0) # F24, so that Windows lets it come to the front
[void][F]::SetForegroundWindow($f.Handle); Look 'the bar is there beside a normal window' $true
if ([F]::GetForegroundWindow() -ne $f.Handle) { 'note: the window did not come to the front' }
$f.FormBorderStyle = 'None'; $f.Bounds = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds; Look 'it leaves for a full screen' $false
$f.FormBorderStyle = 'Sizable'; $f.SetBounds(200, 200, 700, 500); Look 'it is back afterwards' $true
$f.WindowState = 'Maximized'; Look 'a maximized window keeps it' $true
$f.WindowState = 'Normal'; $f.FormBorderStyle = 'None'; $f.Bounds = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds; Look 'away again' $false
$f.Close(); Look 'and back when the film is closed' $true
exit $bad
