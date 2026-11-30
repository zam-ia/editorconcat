# Read-only sampling; writes only the specified CSV. No process termination or configuration changes.
[CmdletBinding()]
param(
    [ValidateRange(5,3600)][int]$Seconds = 90,
    [ValidateRange(1,30)][int]$Interval = 2,
    [string]$Output = (Join-Path (Get-Location) "concat-performance.csv")
)
$ErrorActionPreference = "Stop"
if (Test-Path -LiteralPath $Output) { throw "Refusing to overwrite $Output" }
$watch = [Diagnostics.Stopwatch]::StartNew()
$previous = @{}
$logical = [Environment]::ProcessorCount
while ($watch.Elapsed.TotalSeconds -lt $Seconds) {
    $now = $watch.Elapsed.TotalSeconds
    $os = Get-CimInstance Win32_OperatingSystem
    $memory = Get-CimInstance Win32_PerfFormattedData_PerfOS_Memory -ErrorAction SilentlyContinue
    $processes = @(Get-Process -Name "concat*" -ErrorAction SilentlyContinue)
    if ($processes.Count -eq 0) { $processes = @($null) }
    foreach ($p in $processes) {
        $pct = $null
        $idKey = $null
        if ($null -ne $p) {
            try {
                $idKey = "$($p.Id):$($p.StartTime.ToUniversalTime().Ticks)"
                if ($previous.ContainsKey($idKey)) {
                    $old = $previous[$idKey]
                    $delta = $now - $old.Time
                    if ($delta -gt 0) {
                        $pct = [math]::Round(100 * ($p.CPU - $old.Cpu) / ($delta * $logical), 1)
                    }
                }
                $previous[$idKey] = @{ Time = $now; Cpu = $p.CPU }
            } catch { $pct = $null }
        }
        [pscustomobject]@{
            Utc = [DateTime]::UtcNow.ToString("o")
            ElapsedSeconds = [math]::Round($now, 2)
            Pid = if ($p) { $p.Id } else { $null }
            CpuPercentOfMachine = $pct
            WorkingSetMB = if ($p) { [math]::Round($p.WorkingSet64 / 1MB, 1) } else { $null }
            PrivateMB = if ($p) { [math]::Round($p.PrivateMemorySize64 / 1MB, 1) } else { $null }
            Threads = if ($p) { $p.Threads.Count } else { $null }
            Responding = if ($p) { $p.Responding } else { $null }
            FreePhysicalMB = [math]::Round($os.FreePhysicalMemory / 1024, 1)
            CommittedMB = if ($memory) { [math]::Round($memory.CommittedBytes / 1MB, 1) } else { $null }
            CommitLimitMB = if ($memory) { [math]::Round($memory.CommitLimit / 1MB, 1) } else { $null }
            PagesInputPerSec = if ($memory) { $memory.PagesInputPersec } else { $null }
        } | Export-Csv -LiteralPath $Output -Append -NoTypeInformation -Encoding UTF8
    }
    Start-Sleep -Seconds $Interval
}
Write-Host "CSV: $Output"
