# Windows desktop development entry point. Does not close running applications.
[CmdletBinding()]
param(
    [switch]$Release,
    [switch]$Check,
    [switch]$Run,
    [switch]$Offline,
    [string]$FfmpegBin = ''
)
$ErrorActionPreference = 'Stop'
$projectRoot = Split-Path -Parent $PSScriptRoot
Push-Location $projectRoot
$originalPath = $env:PATH
try {
    $gitRoot = (& git rev-parse --show-toplevel).Trim()
    if ($LASTEXITCODE -ne 0 -or [IO.Path]::GetFullPath($gitRoot) -ne [IO.Path]::GetFullPath($projectRoot)) {
        throw 'Run this script from the Eternal source checkout.'
    }
    if (-not $FfmpegBin) {
        if ($env:FFMPEG_DIR) { $FfmpegBin = Join-Path $env:FFMPEG_DIR 'bin' }
        else {
            $configText = Get-Content -LiteralPath '.cargo/config.toml' -Raw
            if ($configText -match '(?m)^FFMPEG_DIR\s*=\s*"([^"\r\n]+)"') { $FfmpegBin = Join-Path $Matches[1] 'bin' }
        }
    }
    if (-not $FfmpegBin -or -not (Test-Path -LiteralPath (Join-Path $FfmpegBin 'ffmpeg.exe'))) {
        throw 'Supply -FfmpegBin pointing to the FFmpeg bin directory.'
    }
    $env:PATH = $FfmpegBin + [IO.Path]::PathSeparator + $env:PATH
    $cargoFlags = @('--locked')
    if ($Offline) { $cargoFlags += '--offline' }
    function Invoke-CargoStep([string[]]$CargoArguments) {
        & cargo @CargoArguments
        if ($LASTEXITCODE -ne 0) { throw "Cargo step failed: $($CargoArguments -join ' ')" }
    }
    if ($Check) {
        Invoke-CargoStep (@('fmt', '--all', '--', '--check'))
        Invoke-CargoStep (@('clippy') + $cargoFlags + @('--workspace', '--all-targets', '--features', 'eternal-app/native-ffmpeg', '--', '-D', 'warnings'))
    }
    $profile = if ($Release) { 'release' } else { 'debug' }
    $buildArgs = @('rustc') + $cargoFlags + @('-p', 'eternal-app', '--bin', 'eternal-app', '--features', 'native-ffmpeg')
    if ($Release) { $buildArgs += '--release' }
    $hostDescription = & rustc -vV
    if ($LASTEXITCODE -ne 0) { throw 'Could not identify the Rust toolchain.' }
    if ($hostDescription -match 'host: .*windows-gnu') { $buildArgs += @('--', '-C', 'link-arg=-Wl,--strip-debug') }
    Invoke-CargoStep $buildArgs
    & (Join-Path $PSScriptRoot 'stage-ffmpeg-dlls.ps1') -FfmpegBin $FfmpegBin
    if ($Check) {
        Invoke-CargoStep (@('test') + $cargoFlags + @('--workspace', '--features', 'eternal-app/native-ffmpeg'))
    }
    $binary = Join-Path $projectRoot "target/$profile/eternal-app.exe"
    Write-Output "Built $binary"
    if ($Run) { & $binary }
} finally {
    $env:PATH = $originalPath
    Pop-Location
}
