# Read-only sampling; writes only the specified CSV. No process termination or configuration changes.
[CmdletBinding()]
param(
    [ValidateRange(5,3600)][int]$Seconds = 90,
    [ValidateRange(1,30)][int]$Interval = 2,
    [string]$Output = (Join-Path (Get-Location) "concat-performance.csv")
)
$ErrorActionPreference = "Stop"
if (Test-Path -LiteralPath $Output) { throw "Refusing to overwrite $Output" }

# WM_NULL is handled by the target window's UI thread. SendMessageTimeout
# therefore gives us a lightweight external event-loop round-trip without
# injecting code or modifying the project being edited.
if (-not ("ConcatWindowProbe" -as [type])) {
    Add-Type @"
using System;
using System.Runtime.InteropServices;
public static class ConcatWindowProbe {
    [DllImport("user32.dll", SetLastError=true)]
    public static extern IntPtr SendMessageTimeout(
        IntPtr hWnd, uint msg, UIntPtr wParam, IntPtr lParam,
        uint flags, uint timeout, out UIntPtr result);
}
"@
}

function Get-WindowLatencyMs($Process) {
    if ($null -eq $Process -or $Process.MainWindowHandle -eq [IntPtr]::Zero) { return $null }
    $answer = [UIntPtr]::Zero
    $timer = [Diagnostics.Stopwatch]::StartNew()
    $ok = [ConcatWindowProbe]::SendMessageTimeout(
        $Process.MainWindowHandle, 0, [UIntPtr]::Zero, [IntPtr]::Zero,
        2, 1000, [ref]$answer)
    $timer.Stop()
    if ($ok -eq [IntPtr]::Zero) { return $null }
    return [math]::Round($timer.Elapsed.TotalMilliseconds, 2)
}

function Get-GpuCounters {
    $engines = @(Get-CimInstance Win32_PerfFormattedData_GPUPerformanceCounters_GPUEngine -ErrorAction SilentlyContinue)
    $memory = @(Get-CimInstance Win32_PerfFormattedData_GPUPerformanceCounters_GPUAdapterMemory -ErrorAction SilentlyContinue)
    $sum = {
        param([string]$Kind)
        [math]::Round((($engines | Where-Object Name -Match "engtype_$Kind" |
            Measure-Object UtilizationPercentage -Sum).Sum), 1)
    }
    [pscustomobject]@{
        ThreeD = & $sum "3D"
        Decode = & $sum "VideoDecode"
        Encode = & $sum "VideoEncode"
        Copy = & $sum "Copy"
        DedicatedMB = [math]::Round((($memory | Measure-Object DedicatedUsage -Sum).Sum) / 1MB, 1)
        SharedMB = [math]::Round((($memory | Measure-Object SharedUsage -Sum).Sum) / 1MB, 1)
    }
}

function Get-AcpiTemperatureC {
    $zones = @(Get-CimInstance -Namespace root/wmi -ClassName MSAcpi_ThermalZoneTemperature -ErrorAction SilentlyContinue)
    if ($zones.Count -eq 0) { return $null }
    $values = @($zones | ForEach-Object { $_.CurrentTemperature / 10.0 - 273.15 })
    return [math]::Round(($values | Measure-Object -Maximum).Maximum, 1)
}

$watch = [Diagnostics.Stopwatch]::StartNew()
$previous = @{}
$logical = [Environment]::ProcessorCount
while ($watch.Elapsed.TotalSeconds -lt $Seconds) {
    $now = $watch.Elapsed.TotalSeconds
    $os = Get-CimInstance Win32_OperatingSystem
    $memory = Get-CimInstance Win32_PerfFormattedData_PerfOS_Memory -ErrorAction SilentlyContinue
    $disk = Get-CimInstance Win32_PerfFormattedData_PerfDisk_PhysicalDisk -ErrorAction SilentlyContinue |
        Where-Object Name -EQ "_Total" | Select-Object -First 1
    $gpu = Get-GpuCounters
    $temperature = Get-AcpiTemperatureC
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
            MainWindowLatencyMs = Get-WindowLatencyMs $p
            FreePhysicalMB = [math]::Round($os.FreePhysicalMemory / 1024, 1)
            CommittedMB = if ($memory) { [math]::Round($memory.CommittedBytes / 1MB, 1) } else { $null }
            CommitLimitMB = if ($memory) { [math]::Round($memory.CommitLimit / 1MB, 1) } else { $null }
            PagesInputPerSec = if ($memory) { $memory.PagesInputPersec } else { $null }
            PageReadsPerSec = if ($memory) { $memory.PageReadsPersec } else { $null }
            Gpu3DPercent = $gpu.ThreeD
            GpuDecodePercent = $gpu.Decode
            GpuEncodePercent = $gpu.Encode
            GpuCopyPercent = $gpu.Copy
            GpuDedicatedMB = $gpu.DedicatedMB
            GpuSharedMB = $gpu.SharedMB
            DiskReadMBps = if ($disk) { [math]::Round($disk.DiskReadBytesPersec / 1MB, 2) } else { $null }
            DiskWriteMBps = if ($disk) { [math]::Round($disk.DiskWriteBytesPersec / 1MB, 2) } else { $null }
            DiskQueue = if ($disk) { $disk.CurrentDiskQueueLength } else { $null }
            DiskLatencyMs = if ($disk) { [math]::Round($disk.AvgDisksecPerTransfer * 1000, 2) } else { $null }
            AcpiThermalC = $temperature
        } | Export-Csv -LiteralPath $Output -Append -NoTypeInformation -Encoding UTF8
    }
    Start-Sleep -Seconds $Interval
}
Write-Host "CSV: $Output"
