# Read-only: what Windows itself reports about the processes running from a Conan install,
# through paths independent of mosaic-conan (WMI for processes, the NetTCPIP cmdlets for
# ports, a separate EnumWindows). Used to check `mosaic-conan status` (build plan 1.3).
# Starts, stops and changes nothing.
param([Parameter(Mandatory = $true)][string]$Install)

$ErrorActionPreference = 'Stop'
$root = (Resolve-Path -LiteralPath $Install).ProviderPath.TrimEnd('\') + '\'

Add-Type -Namespace MosaicEvidence -Name Windows -MemberDefinition @'
public delegate bool EnumProc(System.IntPtr hwnd, System.IntPtr lparam);
[System.Runtime.InteropServices.DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc callback, System.IntPtr lparam);
[System.Runtime.InteropServices.DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(System.IntPtr hwnd, out uint pid);
[System.Runtime.InteropServices.DllImport("user32.dll", CharSet = System.Runtime.InteropServices.CharSet.Unicode)] public static extern int GetClassName(System.IntPtr hwnd, System.Text.StringBuilder name, int max);
[System.Runtime.InteropServices.DllImport("user32.dll", CharSet = System.Runtime.InteropServices.CharSet.Unicode)] public static extern int GetWindowText(System.IntPtr hwnd, System.Text.StringBuilder text, int max);
[System.Runtime.InteropServices.DllImport("user32.dll")] public static extern bool IsWindowVisible(System.IntPtr hwnd);
'@

$windows = New-Object System.Collections.Generic.List[object]
$callback = [MosaicEvidence.Windows+EnumProc] {
    param($hwnd, $lparam)
    $owner = [uint32]0
    [void][MosaicEvidence.Windows]::GetWindowThreadProcessId($hwnd, [ref]$owner)
    $class = New-Object System.Text.StringBuilder 257
    $title = New-Object System.Text.StringBuilder 512
    [void][MosaicEvidence.Windows]::GetClassName($hwnd, $class, 257)
    [void][MosaicEvidence.Windows]::GetWindowText($hwnd, $title, 512)
    $windows.Add([pscustomobject]@{ Pid = $owner; Class = $class.ToString(); Title = $title.ToString(); Visible = [MosaicEvidence.Windows]::IsWindowVisible($hwnd) })
    $true
}
[void][MosaicEvidence.Windows]::EnumWindows($callback, [IntPtr]::Zero)

$residents = Get-CimInstance Win32_Process | Where-Object { $_.ExecutablePath -and $_.ExecutablePath.StartsWith($root, [StringComparison]::OrdinalIgnoreCase) }
"Install  $root"
"Taken    $([DateTime]::UtcNow.ToString('o'))"
if (-not $residents) { "No process is running from this install (per WMI)."; return }
foreach ($p in $residents) {
    $started = (Get-Process -Id $p.ProcessId -ErrorAction SilentlyContinue).StartTime
    ""
    "PID      $($p.ProcessId)   parent $($p.ParentProcessId)"
    "Path     $($p.ExecutablePath)"
    "Created  WMI $($p.CreationDate.ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ss.ffffffZ'))   .NET $(if ($started) { $started.ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ss.fffffffZ') } else { 'n/a' })"
    "CPU      user $($p.UserModeTime / 1e7) s, kernel $($p.KernelModeTime / 1e7) s"
    "I/O      read $($p.ReadTransferCount) B, written $($p.WriteTransferCount) B, other $($p.OtherTransferCount) B"
    foreach ($w in $windows | Where-Object Pid -eq $p.ProcessId) {
        "Window   class '$($w.Class)' title '$($w.Title)' visible $($w.Visible)"
    }
    foreach ($u in Get-NetUDPEndpoint -OwningProcess $p.ProcessId -ErrorAction SilentlyContinue | Sort-Object LocalPort) {
        "Port     UDP $($u.LocalAddress):$($u.LocalPort)"
    }
    foreach ($t in Get-NetTCPConnection -State Listen -OwningProcess $p.ProcessId -ErrorAction SilentlyContinue | Sort-Object LocalPort) {
        "Port     TCP listening $($t.LocalAddress):$($t.LocalPort)"
    }
}
