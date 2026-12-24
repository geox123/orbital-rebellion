#Requires -Version 7.0
# Compare the same 540 frames of Concord Valley with one thread and automatic sizing.
[CmdletBinding()]
param(
    [string]$ExePath = "$PSScriptRoot/../target/release/orbital-rebellion-game.exe",
    [ValidateSet('low', 'medium', 'high', 'ultra')]
    [string]$Preset = 'high',
    [ValidateRange(1, [int]::MaxValue)]
    [int]$Runs = 2
)
$ErrorActionPreference = 'Stop'
$game = (Resolve-Path -LiteralPath $ExePath).Path
$useRtk = Get-Command rtk -ErrorAction SilentlyContinue
$options = '--sector', 'concord_valley', '--smoke-test-frames', '540'

function Get-TimingField([string]$Line, [string]$Field) {
    if ($Line -notmatch "(?:^|\s)$Field=(\d+(?:\.\d+)?)(?:\s|$)") {
        throw "Missing $Field in benchmark output. Check the release build. $Line"
    }
    [double]::Parse($Matches[1], [Globalization.CultureInfo]::InvariantCulture)
}

function Get-RunMedian([double[]]$Values, [string]$Format = 'F3') {
    $sorted = @($Values | Sort-Object)
    $mid = $sorted.Count -shr 1
    $median = $sorted[$mid]
    if ($sorted.Count % 2 -eq 0) { $median = ($sorted[$mid - 1] + $median) / 2 }
    $median.ToString($Format, [Globalization.CultureInfo]::InvariantCulture)
}

$old = @{}
foreach ($key in 'ORBITAL_CAPTURE','ORBITAL_MOVIE','ORBITAL_VIEW','ORBITAL_SHOT','ORBITAL_BENCHMARK','ORBITAL_PRESET','ORBITAL_THREADS','ORBITAL_FRAME_TRACE','ORBITAL_CPU_SKIN') {
    $old[$key] = [Environment]::GetEnvironmentVariable($key)
}
$rows = @()
$stalls = @()
Push-Location "$PSScriptRoot/.."
try {
    $env:ORBITAL_FRAME_TRACE = $null
    $env:ORBITAL_CPU_SKIN = $null
    $env:ORBITAL_CAPTURE = $null
    $env:ORBITAL_MOVIE = $null
    $env:ORBITAL_VIEW = $null
    $env:ORBITAL_BENCHMARK = '1'
    $env:ORBITAL_SHOT = 'fireteams'
    $env:ORBITAL_PRESET = $Preset.ToLowerInvariant()
    for ($run = 1; $run -le $Runs; $run++) {
        # Reverse each pair to balance the cost of running first.
        $order = if ($run % 2) { '1', 'auto' } else { 'auto', '1' }
        foreach ($mode in $order) {
            $env:ORBITAL_THREADS = if ($mode -eq '1') { '1' } else { $null }
            Write-Output "Run $run of $Runs  /  $Preset  /  threads $mode"
            $log = if ($useRtk) { rtk proxy $game @options } else { & $game @options }
            if ($LASTEXITCODE -ne 0 -or !($log -match '^SMOKE_TEST_OK .*frames=540\b')) {
                throw "Incomplete benchmark. $log"
            }
            $frame = $log -match '^FRAME_TIMING '
            $cpu = $log -match '^CPU_TIMING '
            Write-Output $frame $cpu
            # Older packages predate STALL_TIMING. Keep their comparison usable.
            $stall = $log -match '^STALL_TIMING '
            if ($stall) {
                Write-Output $stall
                $stalls += [pscustomobject]@{
                    Mode = $mode
                    P99 = Get-TimingField $stall frame_p99_ms
                    Peak = Get-TimingField $stall frame_max_ms
                    Slow = Get-TimingField $stall frames_over_33_33_ms
                    Upload = Get-TimingField $stall upload_p50_ms
                    UploadPeak = Get-TimingField $stall upload_max_ms
                }
            }
            $geometry = (Get-TimingField $cpu actors_ms) + (Get-TimingField $cpu detail_ms) + (Get-TimingField $cpu upload_ms)
            $rows += [pscustomobject]@{
                Mode = $mode
                Threads = Get-TimingField $cpu threads
                Workers = Get-TimingField $cpu workers_used
                Geometry = $geometry
                Frame = Get-TimingField $frame median_ms
                P95 = Get-TimingField $frame p95_ms
                FPS = Get-TimingField $frame avg_fps
            }
        }
    }
} finally {
    foreach ($key in $old.Keys) { [Environment]::SetEnvironmentVariable($key, $old[$key]) }
    Pop-Location
}

Write-Output 'Medians across runs. Geometry time includes actors, detail and upload. Workers shows how many threads ran jobs.'
$summary = foreach ($mode in '1', 'auto') {
    $group = @($rows | Where-Object Mode -EQ $mode)
    [pscustomobject]@{
        Mode = $mode
        Threads = ($group.Threads | Sort-Object -Unique) -join ','
        Workers = ($group.Workers | Sort-Object -Unique) -join ','
        GeometryMs = Get-RunMedian $group.Geometry
        FrameMs = Get-RunMedian $group.Frame
        P95Ms = Get-RunMedian $group.P95
        AvgFPS = Get-RunMedian $group.FPS 'F2'
    }
}
$summary | Format-Table -AutoSize | Out-String -Width 120
if ($stalls.Count -eq $rows.Count) {
    Write-Output 'P99 and upload are medians across runs. Peaks are maxima. Slow frames exceed 33.33 ms, summed across runs.'
    $timing = foreach ($mode in '1', 'auto') {
        $group = @($stalls | Where-Object Mode -EQ $mode)
        [pscustomobject]@{
            Mode = $mode
            Runs = $group.Count
            P99Ms = Get-RunMedian $group.P99
            PeakMs = ($group.Peak | Measure-Object -Maximum).Maximum
            SlowFrames = ($group.Slow | Measure-Object -Sum).Sum
            UploadMs = Get-RunMedian $group.Upload
            UploadPeakMs = ($group.UploadPeak | Measure-Object -Maximum).Maximum
        }
    }
    $timing | Format-Table -AutoSize | Out-String -Width 120
}
