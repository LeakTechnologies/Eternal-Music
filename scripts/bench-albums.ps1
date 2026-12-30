# Repeatable album-index performance check.
#
# The test builds a synthetic library, times the legacy linear grouping, then
# times the cached build and a cache hit. It prints the metrics; no library or
# user data is read or written.
[CmdletBinding()]
param(
    [ValidateRange(100, 50000)]
    [int]$Albums = 5000
)

$ErrorActionPreference = 'Stop'
$projectRoot = Split-Path -Parent $PSScriptRoot
Push-Location $projectRoot
try {
    $gitRoot = (& git rev-parse --show-toplevel).Trim()
    if ($LASTEXITCODE -ne 0 -or [IO.Path]::GetFullPath($gitRoot) -ne [IO.Path]::GetFullPath($projectRoot)) {
        throw 'Run this script from the Eternal source checkout.'
    }
    $env:ETERNAL_BENCH_ALBUMS = $Albums.ToString()
    & cargo test -p eternal-app --bin eternal-app large_album_index_is_built_once_and_reused -- --nocapture
    if ($LASTEXITCODE -ne 0) {
        throw 'Album benchmark failed.'
    }
} finally {
    Remove-Item Env:ETERNAL_BENCH_ALBUMS -ErrorAction SilentlyContinue
    Pop-Location
}
