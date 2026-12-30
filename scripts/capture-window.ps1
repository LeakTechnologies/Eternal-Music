# Capture a window as a PNG, without needing it to be in front.
#
# Synthetic pointer input does not reach Eternal's client area in the lab, and a
# screenshot of "whatever is in front" spends a whole round trip to find out it
# was the wrong window. This asks the window itself to render into a bitmap, so
# the capture is of that window and not of the desktop.
#
#   scripts\capture-window.ps1                      # the only eternal-app window
#   scripts\capture-window.ps1 -Output shot.png
#   scripts\capture-window.ps1 -ProcessId 1234 -Output shot.png
#
# PrintWindow with PW_RENDERFULLCONTENT (0x2) is what makes this work for a
# window that uses a composition surface; without that flag a GPU-composited
# window yields a black rectangle.
[CmdletBinding()]
param(
    [string]$ProcessName = 'eternal-app',
    [int]$ProcessId = 0,
    # Where to write the PNG. Defaults to evidence\local-ui\<date>\capture-<time>.png.
    [string]$Output = '',
    # Print the size and position and do not write anything.
    [switch]$Inspect
)

$ErrorActionPreference = 'Stop'

Add-Type -AssemblyName System.Drawing

if (-not ('Eternal.WindowCapture' -as [type])) {
    Add-Type -ReferencedAssemblies System.Drawing -TypeDefinition @'
using System;
using System.Drawing;
using System.Drawing.Imaging;
using System.Runtime.InteropServices;

namespace Eternal {
    public static class WindowCapture {
        [StructLayout(LayoutKind.Sequential)]
        public struct RECT { public int Left, Top, Right, Bottom; }

        [DllImport("user32.dll")]
        public static extern bool PrintWindow(IntPtr hwnd, IntPtr hdc, uint flags);

        [DllImport("user32.dll")]
        public static extern bool GetWindowRect(IntPtr hwnd, out RECT rect);

        [DllImport("dwmapi.dll")]
        public static extern int DwmGetWindowAttribute(IntPtr hwnd, int attribute, out RECT value, int size);

        // The extended frame bounds are the visible rectangle. GetWindowRect
        // includes the invisible resize border on a DWM-composited window, so it
        // produces a few pixels of desktop at each edge.
        public static RECT VisibleRect(IntPtr hwnd) {
            RECT rect;
            if (DwmGetWindowAttribute(hwnd, 9 /* DWMWA_EXTENDED_FRAME_BOUNDS */, out rect, Marshal.SizeOf(typeof(RECT))) == 0)
                return rect;
            GetWindowRect(hwnd, out rect);
            return rect;
        }

        public static bool Capture(IntPtr hwnd, string path) {
            RECT rect = VisibleRect(hwnd);
            int width = rect.Right - rect.Left;
            int height = rect.Bottom - rect.Top;
            if (width <= 0 || height <= 0) return false;
            using (Bitmap bitmap = new Bitmap(width, height, PixelFormat.Format32bppArgb)) {
                using (Graphics graphics = Graphics.FromImage(bitmap)) {
                    IntPtr hdc = graphics.GetHdc();
                    bool ok;
                    try { ok = PrintWindow(hwnd, hdc, 2 /* PW_RENDERFULLCONTENT */); }
                    finally { graphics.ReleaseHdc(hdc); }
                    if (!ok) return false;
                }
                bitmap.Save(path, ImageFormat.Png);
            }
            return true;
        }
    }
}
'@
}

$process = if ($ProcessId -ne 0) {
    Get-Process -Id $ProcessId -ErrorAction Stop
} else {
    $candidates = @(Get-Process -Name $ProcessName -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowHandle -ne 0 })
    if ($candidates.Count -eq 0) { throw "No $ProcessName window is open." }
    if ($candidates.Count -gt 1) {
        $ids = ($candidates | ForEach-Object { $_.Id }) -join ', '
        throw "More than one $ProcessName window (pids $ids); pass -ProcessId."
    }
    $candidates[0]
}

$hwnd = $process.MainWindowHandle
if ($hwnd -eq 0) { throw "Process $($process.Id) has no main window." }

$rect = [Eternal.WindowCapture]::VisibleRect($hwnd)
$width = $rect.Right - $rect.Left
$height = $rect.Bottom - $rect.Top
Write-Output ("{0} (pid {1}): {2}x{3} at ({4}, {5})" -f $process.MainWindowTitle, $process.Id, $width, $height, $rect.Left, $rect.Top)
if ($Inspect) { return }

if (-not $Output) {
    $root = Split-Path -Parent $PSScriptRoot
    $day = Join-Path $root ('evidence/local-ui/' + (Get-Date -Format 'yyyy-MM-dd'))
    New-Item -ItemType Directory -Force -Path $day | Out-Null
    $Output = Join-Path $day ('capture-' + (Get-Date -Format 'HHmmss') + '.png')
}

$directory = Split-Path -Parent $Output
if ($directory -and -not (Test-Path -LiteralPath $directory)) {
    New-Item -ItemType Directory -Force -Path $directory | Out-Null
}

if (-not [Eternal.WindowCapture]::Capture($hwnd, $Output)) {
    throw 'PrintWindow refused the capture; the window may be minimised or still being created.'
}
Write-Output ("Captured {0}" -f (Resolve-Path -LiteralPath $Output).Path)
