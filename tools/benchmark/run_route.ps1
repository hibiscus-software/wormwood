# /*
#  * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
#  * licensed under the terms of the MIT license which can be found in the
#  * root directory of this project.
#  */
#
# Runs the benchmark route (handoff 08e, src/debug/route/) once on the
# release build and leaves the run's log, screenshot and CSV in a folder.
# See docs/decisions/0018-performance.md, "Slice baseline".
#
#   tools\benchmark\run_route.ps1 -Name high-clear-1
#   tools\benchmark\run_route.ps1 -Name ultra-storm -Quality Ultra -Storm
#   tools\benchmark\run_route.ps1 -Name high-clear-detail -Detail
#   tools\benchmark\run_route.ps1 -Name high-clear-load -Load
#   tools\benchmark\run_route.ps1 -Name high-clear-memory -Memory
#
# One run at a time: it refuses to start while the game, cargo or rustc is
# running, since any of them spoils the figures, and it ends with exit
# code 3 and the word DISTURBED if a compiler ran meanwhile. Build first
# (cargo build --release); close Unreal and anything else on the GPU.
#
# -Storm    17:00 under the thunderstorm preset (the second standard run).
# -Detail   the second run: GPU time by pass, counts at the end of each leg.
# -Load     the fixed load beside the town leg.
# -Build    the build to run: release (default) or profiling, the quick
#           link (cargo build --profile profiling).
# -Memory   not a timed run: every 10 s the process's memory and the
#           card's are noted in <Name>-memory.csv.

param(
    [Parameter(Mandatory = $true)][string]$Name,
    [string]$Quality = "High",
    [switch]$Storm,
    [switch]$Detail,
    [switch]$Load,
    [switch]$Memory,
    [string]$Out = "target\route",
    [string]$Build = "release"
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
Set-Location $root

$busy = Get-Process -Name wormwood, cargo, rustc -ErrorAction SilentlyContinue
if ($busy) {
    Write-Error ("not started: running already: " + (($busy | ForEach-Object { $_.Name } | Sort-Object -Unique) -join ", "))
    exit 1
}
$exe = Join-Path $root "target\$Build\wormwood.exe"
if (-not (Test-Path $exe)) {
    Write-Error "not started: $exe is not built"
    exit 1
}
$folder = Join-Path $root $Out
New-Item -ItemType Directory -Force $folder | Out-Null

# Only this run's variables: nothing left over from the shell.
Get-ChildItem Env: | Where-Object { $_.Name -like "WORMWOOD_*" } | ForEach-Object {
    Remove-Item ("Env:" + $_.Name)
}
$env:WORMWOOD_MAP = "slice01"
$env:WORMWOOD_PROFILE = $folder
$env:WORMWOOD_CAPTURE = Join-Path $folder "$Name.png"
$env:WORMWOOD_CAPTURE_SHOT = "route"
$env:WORMWOOD_CAPTURE_QUALITY = $Quality
if ($Storm) {
    $env:WORMWOOD_CAPTURE_TIME = "17"
    $env:WORMWOOD_CAPTURE_WEATHER = "thunderstorm"
}
if ($Detail) { $env:WORMWOOD_CAPTURE_ROUTE_DETAIL = "1" }
if ($Load) { $env:WORMWOOD_CAPTURE_ROUTE_LOAD = "1" }

$log = Join-Path $folder "$Name.log"
$game = Start-Process -FilePath $exe -WorkingDirectory $root -PassThru `
    -RedirectStandardOutput $log -RedirectStandardError (Join-Path $folder "$Name.err.log")

# Keep the handle, or the exit code is lost.
$null = $game.Handle
$rows = @("seconds,working_set_mib,private_mib,gpu_used_mib")
$began = Get-Date
$disturbed = $false
$tick = 0
$shell = New-Object -ComObject WScript.Shell
while (-not $game.HasExited) {
    Start-Sleep -Seconds 2
    $tick++
    # An unfocused window is paced to the monitor's 60 Hz by the desktop
    # compositor whatever vsync says: bring the game to the front while it
    # loads (and leave the machine alone while it runs).
    if ($tick -le 10) { $null = $shell.AppActivate($game.Id) }
    # A compiler at work beside the game spoils its frame times.
    if (Get-Process -Name cargo, rustc -ErrorAction SilentlyContinue) { $disturbed = $true }
    if ($Memory -and ($tick % 5 -eq 0)) {
        $game.Refresh()
        if ($game.HasExited) { break }
        $gpu = ""
        try {
            $gpu = (& nvidia-smi --query-gpu=memory.used --format=csv,noheader,nounits | Select-Object -First 1).Trim()
        } catch {}
        $rows += "{0:F0},{1:F0},{2:F0},{3}" -f ((Get-Date) - $began).TotalSeconds,
            ($game.WorkingSet64 / 1MB), ($game.PrivateMemorySize64 / 1MB), $gpu
    }
}
$game.WaitForExit()
if ($Memory) {
    $rows | Set-Content -Encoding utf8 (Join-Path $folder "$Name-memory.csv")
}

# The game's log goes to one of the two streams; show the route's lines.
Get-ChildItem $folder -Filter "$Name*.log" | ForEach-Object {
    $lines = Select-String -Path $_.FullName -Pattern "route: |panicked|ERROR" | ForEach-Object { $_.Line }
    $lines | Where-Object { $_ -notmatch "route: stall of" } | ForEach-Object { $_ -replace "^\S+\s+INFO wormwood::debug::route: ", "" }
    $stalls = @($lines | Where-Object { $_ -match "route: stall of" }).Count
    if ($stalls -gt 0) { Write-Output "$stalls stalls listed in $($_.Name) and the CSV" }
}
if ($disturbed) {
    Write-Output "DISTURBED: cargo or rustc ran during this run; take it again"
    exit 3
}
exit $game.ExitCode
