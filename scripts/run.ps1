# Launch the most recent Eternal build without hunting for it.
#
# It looks for a binary in the places a build actually writes one, picks the
# newest by write time, stages the FFmpeg DLLs beside it, and starts it detached
# so the console that launched it can be used again.
#
#   scripts\run.ps1                 # newest build, debug preferred on a tie
#   scripts\run.ps1 -Release        # only consider release builds
#   scripts\run.ps1 -Dev            # only consider development builds
#   scripts\run.ps1 -Wait           # stay attached and report the exit code
#   scripts\run.ps1 -Arguments "<library.xml>"
#
# The build itself lives in scripts\build.ps1; this script never compiles
# anything, because running a stale binary is a decision the operator should make
# explicitly rather than one that happens to them.
[CmdletBinding()]
param(
    # Consider only release builds, or only debug ones.
    [switch]$Release,
    # Consider only the development profile. Named -Dev because -Debug is a
    # common parameter PowerShell already owns.
    [switch]$Dev,
    # Stay attached to the process instead of leaving it running.
    [switch]$Wait,
    # Arguments for the application itself.
    [string[]]$Arguments = @(),
    # Print what would be run and why, without starting it.
    [switch]$WhatIf
)

$ErrorActionPreference = 'Stop'
$projectRoot = Split-Path -Parent $PSScriptRoot
Push-Location $projectRoot
try {
    $gitRoot = (& git rev-parse --show-toplevel 2>$null)
    if ($LASTEXITCODE -ne 0) { throw 'Run this script from the Eternal source checkout.' }
    if ([IO.Path]::GetFullPath($gitRoot.Trim()) -ne [IO.Path]::GetFullPath($projectRoot)) {
        throw 'Run this script from the Eternal source checkout.'
    }

    function Test-NativeFfmpeg([string]$Path) {
        # Version-independent: the imported libav runtime is named avcodec-NN.dll.
        $needle = 'avcodec-'
        $stream = [IO.File]::OpenRead($Path)
        try {
            $buffer = New-Object byte[] (1024 * 1024)
            $overlap = 0
            while (($read = $stream.Read($buffer, $overlap, $buffer.Length - $overlap)) -gt 0) {
                $total = $overlap + $read
                $text = [Text.Encoding]::ASCII.GetString($buffer, 0, $total)
                if ($text.Contains($needle)) { return $true }
                $overlap = [Math]::Min($needle.Length - 1, $total)
                [Array]::Copy($buffer, $total - $overlap, $buffer, 0, $overlap)
            }
            return $false
        }
        finally {
            $stream.Dispose()
        }
    }

    if ($Release -and $Dev) { throw 'Choose -Release or -Dev, not both.' }

    $profiles = if ($Release) { @('release') } elseif ($Dev) { @('debug') } else { @('debug', 'release') }
    $candidates = foreach ($profile in $profiles) {
        $path = Join-Path $projectRoot "target/$profile/eternal-app.exe"
        if (Test-Path -LiteralPath $path) {
            Get-Item -LiteralPath $path
        }
    }
    if (-not $candidates) {
        throw 'No build found under target/. Build one with scripts\build.ps1 first.'
    }

    # Newest by write time. When a debug and a release build are equally fresh,
    # the order of $profiles decides, so the debug build wins the tie.
    $binary = $candidates |
        Sort-Object -Property LastWriteTime -Descending |
        Select-Object -First 1

    if (-not (Test-NativeFfmpeg $binary.FullName)) {
        throw "This build has no native FFmpeg decoder ($($binary.FullName)). Rebuild with scripts\build.ps1 before running it."
    }

    $age = (Get-Date) - $binary.LastWriteTime
    Write-Output ("Using {0} ({1:yyyy-MM-dd HH:mm}, {2})" -f
        $binary.FullName,
        $binary.LastWriteTime,
        $(if ($age.TotalMinutes -lt 1) { 'just built' }
          elseif ($age.TotalHours -lt 1) { "{0:N0} minutes old" -f $age.TotalMinutes }
          elseif ($age.TotalDays -lt 1) { "{0:N1} hours old" -f $age.TotalHours }
          else { "{0:N0} days old" -f $age.TotalDays }))

    # A build older than the sources it was made from is worth saying out loud:
    # the usual reason a change "does not work" is that it was never built.
    $newestSource = Get-ChildItem -Path (Join-Path $projectRoot 'crates'), (Join-Path $projectRoot 'Cargo.toml'), (Join-Path $projectRoot 'Cargo.lock') `
        -Recurse -File -Include *.rs, *.slint, *.toml, *.lock -ErrorAction SilentlyContinue |
        Where-Object { $_.FullName -notmatch '[\\/]target[\\/]' } |
        Sort-Object -Property LastWriteTime -Descending |
        Select-Object -First 1
    if ($newestSource -and $newestSource.LastWriteTime -gt $binary.LastWriteTime) {
        Write-Warning ("{0} is newer than this build ({1}); rebuild with scripts\build.ps1" -f
            $newestSource.Name, $binary.LastWriteTime.ToString('HH:mm'))
    }

    # The FFmpeg DLLs must sit beside the executable; staging is idempotent and
    # only copies what is missing or stale.
    $staging = Join-Path $PSScriptRoot 'stage-ffmpeg-dlls.ps1'
    $ffmpegBin = $FfmpegBin
    if (-not $ffmpegBin) {
        if ($env:FFMPEG_DIR) { $ffmpegBin = Join-Path $env:FFMPEG_DIR 'bin' }
        else {
            $configPath = Join-Path $projectRoot '.cargo/config.toml'
            if (Test-Path -LiteralPath $configPath) {
                $configText = Get-Content -LiteralPath $configPath -Raw
                if ($configText -match '(?m)^FFMPEG_DIR\s*=\s*"([^"\r\n]+)"') { $ffmpegBin = Join-Path $Matches[1] 'bin' }
            }
        }
    }
    if ($ffmpegBin -and (Test-Path -LiteralPath (Join-Path $ffmpegBin 'ffmpeg.exe'))) {
        # The staging script covers both target directories itself, so it is
        # handed the folder and nothing else.
        & $staging -FfmpegBin $ffmpegBin
    }
    else {
        Write-Warning 'No FFmpeg bin directory found; playback will be unavailable unless the DLLs are already staged.'
    }

    # Development-only host APK serving is off in normal builds. It requires
    # both a binary compiled with the dev-host-updates feature and an explicit
    # ETERNAL_DEV_HOST_UPDATES=1 runtime opt-in. Only then is local Gradle output
    # advertised to a paired development phone.
    $apk = Join-Path $projectRoot 'android/app/build/outputs/apk/debug/app-debug.apk'
    if ($env:ETERNAL_DEV_HOST_UPDATES -match '^(1|true|yes|on)$' -and -not $env:ETERNAL_APK -and (Test-Path -LiteralPath $apk)) {
        $env:ETERNAL_APK = $apk
        $gradle = Get-Content -LiteralPath (Join-Path $projectRoot 'android/app/build.gradle.kts') -Raw
        if (-not $env:ETERNAL_APK_VERSION_CODE -and $gradle -match '(?m)^\s*versionCode\s*=\s*(\d+)') {
            $env:ETERNAL_APK_VERSION_CODE = $Matches[1]
        }
        if (-not $env:ETERNAL_APK_VERSION_NAME -and $gradle -match '(?m)^\s*versionName\s*=\s*"([^"]+)"') {
            $env:ETERNAL_APK_VERSION_NAME = $Matches[1]
        }
    }

    if ($WhatIf) {
        Write-Output ("Would run: {0} {1}" -f $binary.FullName, ($Arguments -join ' '))
        return
    }

    $startArgs = @{
        FilePath         = $binary.FullName
        PassThru         = $true
    }
    if ($Arguments.Count -gt 0) { $startArgs.ArgumentList = $Arguments }

    if ($Wait) {
        & $binary.FullName @Arguments
        Write-Output ("Exited with code {0}" -f $LASTEXITCODE)
        exit $LASTEXITCODE
    }

    $process = Start-Process @startArgs
    Write-Output ("Started {0} (pid {1})" -f (Split-Path -Leaf $binary.FullName), $process.Id)
    Write-Output ("Logs: {0}" -f (Join-Path $env:APPDATA 'Eternal/eternal.log'))
}
finally {
    Pop-Location
}
