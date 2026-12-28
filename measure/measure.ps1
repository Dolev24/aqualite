# Opens each website in the Servo test and in Aqualite, one at a time, and writes a picture and the memory use of each.
#   pwsh measure.ps1 -Servo path\aqualite-servo-test.exe -Aqualite path\Aqualite.exe -Out folder
param([string]$Servo, [string]$Aqualite, [string]$Out, [int]$Seconds = 35)
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class Win {
    [DllImport("user32.dll")] public static extern bool MoveWindow(IntPtr w, int x, int y, int cx, int cy, bool r);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr w);
    [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
}
'@
[void][Win]::SetProcessDPIAware()
New-Item -ItemType Directory -Force $Out | Out-Null
$env:AQUALITE_QUIET = '1'

$sites = [ordered]@{
    blank = 'about:blank'
    wikipedia = 'https://en.wikipedia.org/wiki/Web_browser'
    gmail = 'https://mail.google.com/'
    twitch = 'https://www.twitch.tv/'
    twitch_channel = 'https://www.twitch.tv/twitch'
    x = 'https://x.com/'
    x_profile = 'https://x.com/github'
    youtube = 'https://www.youtube.com/'
    google = 'https://www.google.com/'
    reddit = 'https://www.reddit.com/'
    github = 'https://github.com/servo/servo'
}

# The program and everything it started. The page engine of Aqualite isn't always its child, but always has its data folder.
function Family([int]$id, [string]$data) {
    $all = @(Get-CimInstance Win32_Process)
    $ids = [Collections.Generic.HashSet[int]]::new()
    [void]$ids.Add($id)
    do {
        $n = $ids.Count
        foreach ($p in $all) {
            if ($ids.Contains([int]$p.ParentProcessId) -or ($p.Name -eq 'msedgewebview2.exe' -and "$($p.CommandLine)".Contains($data))) {
                [void]$ids.Add([int]$p.ProcessId)
            }
        }
    } while ($ids.Count -gt $n)
    @($ids)
}

$rows = foreach ($name in $sites.Keys) {
    foreach ($browser in 'servo', 'aqualite') {
        $env:AQUALITE_DATA = Join-Path ([IO.Path]::GetTempPath()) "aq-data-$name-"
        $exe = if ($browser -eq 'servo') { $Servo } else { $Aqualite }
        $log = "$Out\$name-servo.log"
        $arguments = if ($browser -eq 'servo') { @('--log', $log, $sites[$name]) } else { @($sites[$name]) }
        $p = Start-Process $exe $arguments -PassThru -RedirectStandardError "$Out\$name-$browser.err"
        Start-Sleep 3
        $p.Refresh()
        if (!$p.HasExited) {
            [void][Win]::MoveWindow($p.MainWindowHandle, 0, 0, 1024, 740, $true)
            [void][Win]::SetForegroundWindow($p.MainWindowHandle)
        }
        Start-Sleep ($Seconds - 3)
        $p.Refresh()
        $alive = !$p.HasExited
        $mb = 0; $count = 0; $cpu = 0
        if ($alive) {
            $ids = Family $p.Id (Split-Path $env:AQUALITE_DATA -Leaf)
            $mb = [math]::Round((Get-CimInstance Win32_PerfFormattedData_PerfProc_Process | Where-Object { $ids -contains $_.IDProcess } |
                Measure-Object WorkingSetPrivate -Sum).Sum / 1MB)
            $count = $ids.Count
            $cpu = [math]::Round((Get-Process -Id $ids -ErrorAction SilentlyContinue | Measure-Object CPU -Sum).Sum, 1)
        }
        $s = [Windows.Forms.Screen]::PrimaryScreen.Bounds
        $picture = [Drawing.Bitmap]::new($s.Width, $s.Height)
        $g = [Drawing.Graphics]::FromImage($picture)
        $g.CopyFromScreen($s.Location, [Drawing.Point]::Empty, $s.Size)
        $picture.Save("$Out\$name-$browser.png")
        [pscustomobject]@{ site = $name; browser = $browser; open = $alive; exit = $(if (!$alive) { $p.ExitCode }); mb = $mb; processes = $count; cpu = $cpu }
        # only what was started here
        if ($alive) { $ids | ForEach-Object { Stop-Process -Id $_ -Force -ErrorAction SilentlyContinue } }
        Start-Sleep 1
    }
}
$rows | Format-Table | Out-String -Width 200 | Write-Host
$rows | Export-Csv "$Out\results.csv"
