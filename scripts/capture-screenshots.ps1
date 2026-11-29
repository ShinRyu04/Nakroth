param(
    [string]$OutDir = "d:\Nakroth\App\docs\screenshots",
    [string]$ExePath = "d:\Nakroth\App\target\release\nakroth.exe",
    [string]$ProjectDir = "d:\Nakroth\App"
)

$ErrorActionPreference = "Stop"
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null

Add-Type -AssemblyName System.Drawing
Add-Type @"
using System;
using System.Text;
using System.Runtime.InteropServices;

public static class NakrothGuiCap {
    [StructLayout(LayoutKind.Sequential)]
    public struct RECT { public int Left, Top, Right, Bottom; }

    public delegate bool EnumWindowsProc(IntPtr hWnd, IntPtr lParam);

    [DllImport("user32.dll")] public static extern bool SetProcessDpiAwarenessContext(IntPtr value);
    [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr hwnd);
    [DllImport("user32.dll")] public static extern bool EnumWindows(EnumWindowsProc lpEnumFunc, IntPtr lParam);
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr hWnd, out uint lpdwProcessId);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr hWnd);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetClassName(IntPtr hWnd, StringBuilder lpClassName, int nMaxCount);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetWindowText(IntPtr hWnd, StringBuilder lpString, int nMaxCount);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr hWnd, int nCmdShow);
    [DllImport("user32.dll")] public static extern bool MoveWindow(IntPtr hWnd, int X, int Y, int nWidth, int nHeight, bool bRepaint);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hWnd, out RECT lpRect);
    [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr hWnd, IntPtr hdcBlt, uint nFlags);
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr hWnd, uint Msg, IntPtr wParam, IntPtr lParam);

    public const uint WM_MOUSEMOVE   = 0x0200;
    public const uint WM_LBUTTONDOWN = 0x0201;
    public const uint WM_LBUTTONUP   = 0x0202;

    public static void EnablePerMonitorDpiV2() {
        try { SetProcessDpiAwarenessContext(new IntPtr(-4)); } catch {}
    }

    public static IntPtr FindGuiWindowForPid(uint targetPid) {
        IntPtr found = IntPtr.Zero;
        EnumWindows((hWnd, lParam) => {
            if (!IsWindowVisible(hWnd)) return true;
            uint pid;
            GetWindowThreadProcessId(hWnd, out pid);
            if (pid != targetPid) return true;
            var cls = new StringBuilder(256);
            GetClassName(hWnd, cls, cls.Capacity);
            string className = cls.ToString();
            if (className == "ConsoleWindowClass" || className == "PseudoConsoleWindow") return true;
            RECT r;
            if (!GetWindowRect(hWnd, out r)) return true;
            if ((r.Right - r.Left) < 300 || (r.Bottom - r.Top) < 200) return true;
            found = hWnd;
            return false;
        }, IntPtr.Zero);
        return found;
    }

    public static string DescribeWindow(IntPtr hWnd) {
        var cls = new StringBuilder(256);
        var title = new StringBuilder(256);
        GetClassName(hWnd, cls, cls.Capacity);
        GetWindowText(hWnd, title, title.Capacity);
        return cls.ToString() + " | " + title.ToString();
    }

    public static void PostClick(IntPtr hWnd, int clientX, int clientY) {
        IntPtr lp = new IntPtr(((clientY & 0xFFFF) << 16) | (clientX & 0xFFFF));
        PostMessage(hWnd, WM_MOUSEMOVE, IntPtr.Zero, lp);
        System.Threading.Thread.Sleep(50);
        PostMessage(hWnd, WM_LBUTTONDOWN, new IntPtr(1), lp);
        System.Threading.Thread.Sleep(60);
        PostMessage(hWnd, WM_LBUTTONUP, IntPtr.Zero, lp);
    }
}
"@

# Critical: Per-Monitor DPI-Aware V2 so PrintWindow captures the full unclipped physical D3D11 frame
[NakrothGuiCap]::EnablePerMonitorDpiV2()

function Capture-FullWindowPng([IntPtr]$hwnd, [string]$destPath) {
    $rect = New-Object NakrothGuiCap+RECT
    [void][NakrothGuiCap]::GetWindowRect($hwnd, [ref]$rect)
    $w = [Math]::Max(320, $rect.Right - $rect.Left)
    $h = [Math]::Max(240, $rect.Bottom - $rect.Top)

    $bmp = New-Object System.Drawing.Bitmap($w, $h, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    try {
        $hdc = $g.GetHdc()
        [void][NakrothGuiCap]::PrintWindow($hwnd, $hdc, 2) # PW_RENDERFULLCONTENT
        $g.ReleaseHdc($hdc)
        $bmp.Save($destPath, [System.Drawing.Imaging.ImageFormat]::Png)
    } finally {
        $g.Dispose()
        $bmp.Dispose()
    }
    return "${w}x${h}"
}

Write-Host "[Nakroth] Launching release GUI: $ExePath"
$psi = New-Object System.Diagnostics.ProcessStartInfo
$psi.FileName = $ExePath
$psi.Arguments = "`"$ProjectDir`""
$psi.UseShellExecute = $false
$psi.CreateNoWindow = $true
$proc = [System.Diagnostics.Process]::Start($psi)

try {
    $hwnd = [IntPtr]::Zero
    for ($i = 0; $i -lt 80; $i++) {
        Start-Sleep -Milliseconds 250
        $hwnd = [NakrothGuiCap]::FindGuiWindowForPid([uint32]$proc.Id)
        if ($hwnd -ne [IntPtr]::Zero) { break }
    }
    if ($hwnd -eq [IntPtr]::Zero) {
        throw "Nakroth GPUI window did not appear within 20 seconds"
    }

    $dpi = [NakrothGuiCap]::GetDpiForWindow($hwnd)
    if ($dpi -eq 0) { $dpi = 96 }
    Write-Host "[Nakroth] Found GUI HWND: $([NakrothGuiCap]::DescribeWindow($hwnd)) (DPI=$dpi)"

    [void][NakrothGuiCap]::ShowWindow($hwnd, 9) # SW_RESTORE
    # Size window cleanly in physical pixels (1600x960 for crisp 16:10 showcase)
    [void][NakrothGuiCap]::MoveWindow($hwnd, 40, 20, 1600, 960, $true)
    [void][NakrothGuiCap]::SetForegroundWindow($hwnd)
    Start-Sleep -Milliseconds 2500

    # 1. Editor mode — click Cargo.toml in Explorer so real syntax-highlighted code is open!
    [NakrothGuiCap]::PostClick($hwnd, 145, 667)
    Start-Sleep -Milliseconds 900
    $dim1 = Capture-FullWindowPng $hwnd (Join-Path $OutDir "editor.png")
    Write-Host "[Nakroth] Captured editor.png ($dim1, $([math]::Round((Get-Item (Join-Path $OutDir 'editor.png')).Length/1KB,1)) KB)"

    # 2. Fleet mode — click topbar Fleet tab
    [NakrothGuiCap]::PostClick($hwnd, 238, 25)
    Start-Sleep -Milliseconds 1000
    $dim2 = Capture-FullWindowPng $hwnd (Join-Path $OutDir "fleet.png")
    Write-Host "[Nakroth] Captured fleet.png ($dim2, $([math]::Round((Get-Item (Join-Path $OutDir 'fleet.png')).Length/1KB,1)) KB)"

    # 3. Chat mode — click topbar Chat tab
    [NakrothGuiCap]::PostClick($hwnd, 303, 25)
    Start-Sleep -Milliseconds 1000
    $dim3 = Capture-FullWindowPng $hwnd (Join-Path $OutDir "chat.png")
    Write-Host "[Nakroth] Captured chat.png ($dim3, $([math]::Round((Get-Item (Join-Path $OutDir 'chat.png')).Length/1KB,1)) KB)"

    # 4. Studio mode — click topbar Studio tab
    [NakrothGuiCap]::PostClick($hwnd, 374, 25)
    Start-Sleep -Milliseconds 1000
    $dim4 = Capture-FullWindowPng $hwnd (Join-Path $OutDir "studio.png")
    Write-Host "[Nakroth] Captured studio.png ($dim4, $([math]::Round((Get-Item (Join-Path $OutDir 'studio.png')).Length/1KB,1)) KB)"
} finally {
    if ($proc -and -not $proc.HasExited) {
        $proc.CloseMainWindow() | Out-Null
        Start-Sleep -Milliseconds 700
        if (-not $proc.HasExited) {
            Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue
        }
    }
}
