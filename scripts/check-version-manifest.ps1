# Validate versions/manifest.json against the public build files and the ledger.
$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent $PSScriptRoot
$utf8 = New-Object System.Text.UTF8Encoding($false, $true)

function Read-Utf8([string]$RelativePath) {
    $path = Join-Path $repo $RelativePath
    if (-not (Test-Path -LiteralPath $path)) {
        throw "Missing required file: $RelativePath"
    }
    return [System.IO.File]::ReadAllText($path, $utf8)
}

function Assert-SemVer([string]$Value, [string]$Platform) {
    if ($Value -notmatch '^[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.-]+)?$') {
        throw "Invalid version for ${Platform}: '$Value'"
    }
}

$manifest = (Read-Utf8 'versions/manifest.json') | ConvertFrom-Json
if ($manifest.schema -ne 1) {
    throw "Unsupported version manifest schema: $($manifest.schema)"
}

$required = @('android', 'windows', 'linux-rpm', 'macos', 'android-wear')
$names = @($manifest.platforms.PSObject.Properties | ForEach-Object { $_.Name })
foreach ($name in $required) {
    if ($names -notcontains $name) {
        throw "Version manifest is missing platform '$name'."
    }
}

function Get-Platform([string]$Name) {
    return $manifest.platforms.PSObject.Properties[$Name].Value
}

foreach ($name in $names) {
    $platform = Get-Platform $name
    $status = [string]$platform.status
    if ($status -in @('current', 'development')) {
        if (-not $platform.version -or $null -eq $platform.build) {
            throw "Platform '$name' is '$status' and must have version and build."
        }
        Assert-SemVer ([string]$platform.version) $name
        if ([int64]$platform.build -lt 1) {
            throw "Platform '$name' build must be a positive integer."
        }
    } elseif ($status -in @('pending', 'planned')) {
        if ($platform.version -or $null -ne $platform.build) {
            throw "Platform '$name' is '$status' and must not claim a version/build."
        }
    } else {
        throw "Platform '$name' has unsupported status '$status'."
    }
}

function Assert-BuildFileVersion([string]$Name, [string]$RelativePath) {
    $platform = Get-Platform $Name
    $text = Read-Utf8 $RelativePath
    $match = [regex]::Match($text, 'versionName\s*=\s*"([^"]+)"')
    $build = [regex]::Match($text, 'versionCode\s*=\s*([0-9]+)')
    if (-not $match.Success -or -not $build.Success) {
        throw "Could not read version/build for '$Name' from $RelativePath."
    }
    if ([string]$platform.version -ne $match.Groups[1].Value) {
        throw "Manifest version for '$Name' is '$($platform.version)' but $RelativePath has '$($match.Groups[1].Value)'."
    }
    if ([int64]$platform.build -ne [int64]$build.Groups[1].Value) {
        throw "Manifest build for '$Name' is '$($platform.build)' but $RelativePath has '$($build.Groups[1].Value)'."
    }
}

Assert-BuildFileVersion 'android' 'android/app/build.gradle.kts'
Assert-BuildFileVersion 'android-wear' 'android/wear/build.gradle.kts'

$windows = Get-Platform 'windows'
$cargo = Read-Utf8 'crates/eternal-app/Cargo.toml'
$cargoMatch = [regex]::Match($cargo, '(?ms)^\[package\].*?^version\s*=\s*"([^"]+)"')
if (-not $cargoMatch.Success) {
    throw 'Could not read the Windows package version from crates/eternal-app/Cargo.toml.'
}
if ([string]$windows.version -ne $cargoMatch.Groups[1].Value) {
    throw "Manifest version for 'windows' is '$($windows.version)' but crates/eternal-app/Cargo.toml has '$($cargoMatch.Groups[1].Value)'."
}

$ledger = Read-Utf8 'docs/version-history.md'
foreach ($name in $names) {
    $platform = Get-Platform $name
    if ($platform.version) {
        $entry = "``$($platform.version)`` ($($platform.build))"
        if (-not $ledger.Contains($entry)) {
            throw "Version history ledger is missing '$entry' for platform '$name'."
        }
    }
}

Write-Host "Version manifest check passed ($($names.Count) platforms)."
