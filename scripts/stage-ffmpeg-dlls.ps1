# Stage the libAV runtime DLLs next to the built binaries.
#
# Windows resolves DLLs from the executable's directory before PATH, so copying
# them next to each target/output directory is both the most reliable development
# setup and what a packaged build requires anyway.
#
# Usage:
#   powershell -File scripts/stage-ffmpeg-dlls.ps1
#   powershell -File scripts/stage-ffmpeg-dlls.ps1 -FfmpegBin 'D:\ffmpeg\bin'
#
# With no argument the script uses $env:FFMPEG_DIR\bin.

param(
    [string]$FfmpegBin = ''
)

$ErrorActionPreference = 'Stop'

if (-not $FfmpegBin) {
    if ($env:FFMPEG_DIR) {
        $FfmpegBin = Join-Path $env:FFMPEG_DIR 'bin'
    }
}
if (-not $FfmpegBin) {
    Write-Error 'No FFmpeg bin directory. Pass -FfmpegBin or set FFMPEG_DIR.'
    exit 1
}
$RepoRoot = Split-Path -Parent $PSScriptRoot

if (-not (Test-Path -LiteralPath $FfmpegBin)) {
    throw "FFmpeg bin directory not found: $FfmpegBin"
}

$dlls = Get-ChildItem -LiteralPath $FfmpegBin -Filter '*.dll' -File
if (-not $dlls) {
    throw "No DLLs found in $FfmpegBin"
}

# Directories that contain executables needing the DLLs at run time.
$targets = @(
    (Join-Path $RepoRoot 'target\debug'),
    (Join-Path $RepoRoot 'target\release')
)
foreach ($sub in @('examples', 'deps')) {
    foreach ($base in $targets) {
        $targets += (Join-Path $base $sub)
    }
}

$copied = 0
foreach ($dir in $targets | Select-Object -Unique) {
    if (-not (Test-Path -LiteralPath $dir)) { continue }
    foreach ($dll in $dlls) {
        $destinationDll = Join-Path $dir $dll.Name
        $existingDll = Get-Item -LiteralPath $destinationDll -ErrorAction SilentlyContinue
        # Copy-Item preserves timestamps. Avoid rewriting unchanged installed DLLs
        # on every build (and avoid locking errors from an identical loaded DLL).
        if ($existingDll -and $existingDll.Length -eq $dll.Length -and $existingDll.LastWriteTimeUtc -eq $dll.LastWriteTimeUtc) { continue }
        Copy-Item -LiteralPath $dll.FullName -Destination $destinationDll -Force
        $copied++
    }
}

Write-Output "staged $($dlls.Count) DLLs into $($targets.Count) directories ($copied copies)"
$dlls | ForEach-Object { Write-Output "  $($_.Name)" }
