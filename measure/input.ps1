# Types, copies, clicks and scrolls in a page of our own, and reads from the log what the page noticed.
param([string]$Servo, [string]$Out)
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class Mouse {
    [DllImport("user32.dll")] public static extern bool MoveWindow(IntPtr w, int x, int y, int cx, int cy, bool r);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr w);
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern void mouse_event(uint f, uint x, uint y, int d, UIntPtr e);
    public static void Click(int x, int y) { SetCursorPos(x, y); System.Threading.Thread.Sleep(300); mouse_event(2, 0, 0, 0, UIntPtr.Zero); mouse_event(4, 0, 0, 0, UIntPtr.Zero); System.Threading.Thread.Sleep(700); }
    public static void Wheel(int d) { mouse_event(0x800, 0, 0, d, UIntPtr.Zero); System.Threading.Thread.Sleep(1000); }
}
'@
New-Item -ItemType Directory -Force $Out | Out-Null
$page = Join-Path ([IO.Path]::GetTempPath()) 'input.html'
Set-Content $page @'
<!doctype html><meta charset=utf-8><title>start</title><style>body{margin:0;height:5000px}*{font-size:20px}input,button{position:absolute;left:0;width:600px;height:100px}button{top:200px}</style>
<input id=i oninput="document.title='typed '+this.value"><button onclick="document.title='clicked'">Button</button>
<script>addEventListener('scroll',()=>document.title='scrolled '+(scrollY>0))</script>
'@
$log = "$Out\input-servo.log"
$p = Start-Process $Servo @('--log', $log, ([Uri]$page).AbsoluteUri) -PassThru
Start-Sleep 6
$p.Refresh()
[void][Mouse]::MoveWindow($p.MainWindowHandle, 0, 0, 1000, 700, $true)
[void][Mouse]::SetForegroundWindow($p.MainWindowHandle)
Start-Sleep 1
function Keys($k) { [Windows.Forms.SendKeys]::SendWait($k); Start-Sleep 1 }
[Mouse]::Click(300, 180)
Keys 'Hello 1'
Keys '^a'
Keys '^c'
Keys '{END}'
Keys '^v'
Keys '{BACKSPACE}'
Keys ([string][char]0x05E9)
$s = [Windows.Forms.Screen]::PrimaryScreen.Bounds
$picture = [Drawing.Bitmap]::new($s.Width, $s.Height)
[Drawing.Graphics]::FromImage($picture).CopyFromScreen($s.Location, [Drawing.Point]::Empty, $s.Size)
$picture.Save("$Out\input-servo.png")
[Mouse]::Click(300, 380)
[Mouse]::Wheel(-360)
Keys '^t'
Keys 'about:blank{ENTER}'
Keys '^w'
$p.Refresh()
$alive = !$p.HasExited
[void]$p.CloseMainWindow()
$closed = $p.WaitForExit(10000)
$seen = Get-Content $log -Raw -Encoding utf8
$bad = 0
$report = @(foreach ($want in 'typed Hello 1', 'typed Hello 1Hello 1', "typed Hello 1Hello $([char]0x05E9)", 'clicked', 'scrolled true') {
    $ok = $seen -match "title $([regex]::Escape($want))\r?\n"
    "$(if ($ok) { 'ok ' } else { $bad++; 'BAD' }) $want"
})
$report += "$(if ($alive) { 'ok ' } else { 'BAD' }) still open after closing a tab"
$report += "$(if ($closed) { 'ok ' } else { 'BAD' }) closes by itself (code $($p.ExitCode))"
if (!$closed) { Stop-Process -Id $p.Id -Force }
$report | Tee-Object "$Out\input.txt"
$seen
exit 0
