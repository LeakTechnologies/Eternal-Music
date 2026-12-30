# Build the signed-release manifest and the human release-page table from
# artifacts already staged in DistDir. `eternal.json` is signed separately by
# crates/eternal-update's CLI, producing `eternal.json.sig`.
param(
    [Parameter(Mandatory = $true)][ValidateSet('stable', 'beta')][string]$Channel,
    [Parameter(Mandatory = $true)][string]$ReleaseTag,
    [Parameter(Mandatory = $true)][string]$DistDir,
    [Parameter(Mandatory = $true)][string]$OutputDir
)

$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent $PSScriptRoot
$utf8 = New-Object System.Text.UTF8Encoding($false)
$manifestSource = Get-Content -Raw -Encoding UTF8 (Join-Path $repo 'versions/manifest.json') | ConvertFrom-Json
$releaseBase = if ($ReleaseTag -match '^v(.+)$') { $Matches[1] } else { $ReleaseTag }
if ($ReleaseTag -notmatch '^[0-9A-Za-z._-]+$') {
    throw "Release tag contains unsupported characters: $ReleaseTag"
}
if (-not (Test-Path -LiteralPath $DistDir)) {
    throw "Artifact directory does not exist: $DistDir"
}
if (-not (Test-Path -LiteralPath $OutputDir)) {
    New-Item -ItemType Directory -Path $OutputDir -Force | Out-Null
}

function Get-ArtifactSpec([string]$PlatformName) {
    $p = $manifestSource.platforms.PSObject.Properties[$PlatformName].Value
    switch ($PlatformName) {
        'android' {
            @{ Kind = 'apk'; File = "Eternal-$($p.version)-android.apk"; MinOs = 'Android 8.0 (API 26)'; Required = $true }
        }
        'windows' {
            @(
                @{ Kind = 'installer'; File = "Eternal-$($p.version)-windows-x64-setup.exe"; MinOs = 'Windows 10 x64'; Required = $false }
                @{ Kind = 'portable'; File = "Eternal-$($p.version)-windows-x64.zip"; MinOs = 'Windows 10 x64'; Required = $false }
            )
        }
        'android-wear' {
            @{ Kind = 'apk'; File = "Eternal-$($p.version)-wear.apk"; MinOs = 'Android 11 (API 30)'; Required = $false }
        }
        'linux-rpm' {
            @{ Kind = 'rpm'; File = "Eternal-$($p.version)-linux-x64.rpm"; MinOs = 'Fedora 44 x86_64'; Required = $false }
        }
        'macos' {
            @{ Kind = 'pkg'; File = "Eternal-$($p.version)-macos.pkg"; MinOs = 'macOS'; Required = $false }
        }
        default { $null }
    }
}

$platformEntries = [ordered]@{}
$tableRows = New-Object System.Collections.Generic.List[string]
$artifactFiles = New-Object System.Collections.Generic.List[string]

foreach ($name in @('android', 'windows', 'android-wear', 'linux-rpm', 'macos')) {
    $platform = $manifestSource.platforms.PSObject.Properties[$name].Value
    if ($null -eq $platform -or -not $platform.version) { continue }
    $specs = Get-ArtifactSpec $name
    if ($null -eq $specs) { continue }
    if ($specs -is [hashtable]) { $specs = @($specs) }
    $artifacts = [ordered]@{}
    foreach ($spec in $specs) {
        $path = Join-Path $DistDir $spec.File
        if (-not (Test-Path -LiteralPath $path)) {
            if ($spec.Required) {
                throw "Required release artifact is missing: $($spec.File)"
            }
            continue
        }
        $item = Get-Item -LiteralPath $path
        if ($item.Length -le 0 -or $item.Length -gt (512L * 1024L * 1024L)) {
            throw "Artifact size is outside the allowed range: $($spec.File)"
        }
        $sha = (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash.ToLowerInvariant()
        "$sha  $($spec.File)" | Set-Content -LiteralPath "$path.sha256" -Encoding ASCII
        $artifactFiles.Add($spec.File)
        $artifactFiles.Add("$($spec.File).sha256")
        $url = "https://github.com/LeakTechnologies/Eternal-Music/releases/download/$ReleaseTag/$($spec.File)"
        $artifacts[$spec.Kind] = [ordered]@{
            url = $url
            size = [int64]$item.Length
            sha256 = $sha
        }
        $tableRows.Add("| $($platform.display) | ``$($platform.version)`` ($($platform.build)) | $($spec.Kind) | [$($spec.File)]($url) |")
    }
    if ($artifacts.Count -eq 0) { continue }
    $platformEntries[$name] = [ordered]@{
        version = [string]$platform.version
        build = [int64]$platform.build
        protocol_min = 1
        protocol_max = 2
        min_os = $specs[0].MinOs
        artifacts = $artifacts
    }
}

foreach ($required in @('android')) {
    if (-not $platformEntries.Contains($required)) {
        throw "Release manifest is missing required platform '$required'."
    }
}

$manifest = [ordered]@{
    schema = 1
    channel = $Channel
    release = $ReleaseTag
    generated_at = (Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ssZ')
    platforms = $platformEntries
}
$manifestPath = Join-Path $OutputDir 'eternal.json'
$json = ($manifest | ConvertTo-Json -Depth 12) + "`n"
[System.IO.File]::WriteAllText($manifestPath, $json, $utf8)

$notes = New-Object System.Collections.Generic.List[string]
$notes.Add("# Eternal $ReleaseTag")
$notes.Add('')
$notes.Add("Channel: **$Channel**")
$notes.Add('')
$notes.Add('Download links below come from the signed `eternal.json` release manifest. Clients verify the manifest signature and each artifact digest before offering an installation. Verification files are published beside each artifact.')
$notes.Add('')
$notes.Add('| Platform | Version (build) | Artifact | Download |')
$notes.Add('|---|---|---|---|')
foreach ($row in $tableRows) { $notes.Add($row) }
$notes.Add('')
if ($platformEntries.Contains('windows')) {
    $notes.Add('Windows builds are code-signed. Android builds use the release signing key, not the debug key.')
} else {
    $notes.Add('Android builds use the release signing key, not the debug key. The Windows signed installer track is not included in this release.')
}
$notes.Add('Verify downloads against the adjacent `.sha256` files and the signed `eternal.json.sig` manifest signature before installing.')
$notesText = ($notes -join "`n") + "`n"
[System.IO.File]::WriteAllText((Join-Path $OutputDir 'release-notes.md'), $notesText, $utf8)

Write-Host "Built release manifest for $ReleaseTag ($Channel): $($platformEntries.Count) platform(s), $($tableRows.Count) artifact link(s)."
