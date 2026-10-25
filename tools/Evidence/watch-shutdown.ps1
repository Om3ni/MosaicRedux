# Read-only process sampler: records CPU time, I/O counters and window presence for
# the official launcher's Conan server until it exits. Opens processes with
# PROCESS_QUERY_LIMITED_INFORMATION only - it cannot signal, suspend or kill anything.
param([string]$Root = 'C:\Users\micha\Downloads\DedicatedServerLauncher\', [string]$Out)

Add-Type @'
using System; using System.Runtime.InteropServices;
public static class P {
  [StructLayout(LayoutKind.Sequential)] public struct IO { public ulong RO, WO, OO, RB, WB, OB; }
  [DllImport("kernel32.dll")] public static extern IntPtr OpenProcess(uint a, bool i, uint pid);
  [DllImport("kernel32.dll")] public static extern bool GetProcessIoCounters(IntPtr h, out IO io);
  [DllImport("kernel32.dll")] public static extern bool GetProcessTimes(IntPtr h, out long c, out long e, out long k, out long u);
  [DllImport("kernel32.dll")] public static extern bool GetExitCodeProcess(IntPtr h, out uint code);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindow(string cls, string title);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
}
'@

$procs = Get-CimInstance Win32_Process | Where-Object { $_.ExecutablePath -like "$Root*ConanSandboxServer*" }
if (-not $procs) { "no server process under $Root"; exit 1 }
$handles = @{}
foreach ($p in $procs) { $handles[[uint32]$p.ProcessId] = @{ Name = $p.Name; H = [P]::OpenProcess(0x1000, $false, [uint32]$p.ProcessId) } }
"watching: " + (($handles.GetEnumerator() | ForEach-Object { "$($_.Key)=$($_.Value.Name)" }) -join ', ')
'utc,pid,name,alive,cpu_ms,read_bytes,write_bytes,other_bytes,window' | Set-Content $Out

while ($true) {
  $now = [DateTime]::UtcNow.ToString('HH:mm:ss.fff')
  $w = [P]::FindWindow('Conan Exiles Control Window', [NullString]::Value); [uint32]$wpid = 0
  if ($w -ne [IntPtr]::Zero) { [void][P]::GetWindowThreadProcessId($w, [ref]$wpid) }
  $anyAlive = $false
  foreach ($kv in $handles.GetEnumerator()) {
    $h = $kv.Value.H; $code = 0; [void][P]::GetExitCodeProcess($h, [ref]$code)
    $alive = ($code -eq 259)  # STILL_ACTIVE
    if ($alive) { $anyAlive = $true }
    $io = New-Object P+IO; [void][P]::GetProcessIoCounters($h, [ref]$io)
    $c=0;$e=0;$k=0;$u=0; [void][P]::GetProcessTimes($h, [ref]$c, [ref]$e, [ref]$k, [ref]$u)
    "$now,$($kv.Key),$($kv.Value.Name),$alive,$([math]::Round(($k+$u)/10000)),$($io.RB),$($io.WB),$($io.OB),$([int]($wpid -eq $kv.Key))" | Add-Content $Out
  }
  if (-not $anyAlive) { "all watched processes exited at $now"; break }
  Start-Sleep -Milliseconds 500
}
