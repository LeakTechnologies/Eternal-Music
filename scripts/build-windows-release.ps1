param(
    [Parameter(Mandatory = $true)][string]$Version,
    [Parameter(Mandatory = $true)][string]$AppVersion,
    [string]$FfmpegDir = $env:FFMPEG_DIR,
    [string]$Iscc = '',
    [string]$SigningThumbprint = '',
    [switch]$SkipInstaller
)

$ErrorActionPreference = 'Stop'
$Repo = Split-Path -Parent $PSScriptRoot
$Dist = Join-Path $Repo 'dist'
$AppDir = Join-Path $Dist 'Eternal'

function Get-Signtool {
    $cmd = Get-Command signtool.exe -ErrorAction SilentlyContinue
    if ($cmd) { return $cmd.Source }
    foreach ($base in @(
            (Join-Path ${env:ProgramFiles(x86)} 'Windows Kits\10\bin'),
            (Join-Path $env:ProgramFiles 'Windows Kits\10\bin'))) {
        if (Test-Path -LiteralPath $base) {
            $found = Get-ChildItem -LiteralPath $base -Recurse -Filter signtool.exe -ErrorAction SilentlyContinue |
                Where-Object { $_.FullName -match '\\x64\\' } |
                Sort-Object FullName -Descending |
                Select-Object -First 1
            if ($found) { return $found.FullName }
        }
    }
    throw 'signtool.exe was not found. Install the Windows SDK signing tools.'
}

function Sign-ReleaseFile([string]$Path) {
    if (-not $SigningThumbprint) {
        throw 'SigningThumbprint is required when signing is requested.'
    }
    $signtool = Get-Signtool
    & $signtool sign /fd SHA256 /sha1 $SigningThumbprint /tr 'http://timestamp.digicert.com' /td SHA256 "$Path"
    if ($LASTEXITCODE -ne 0) {
        throw "signtool failed for $Path"
    }
}

if (-not $FfmpegDir) {
    throw 'FfmpegDir (or FFMPEG_DIR) is required.'
}
if (-not (Test-Path (Join-Path $FfmpegDir 'bin'))) {
    throw "No FFmpeg bin directory under $FfmpegDir"
}

$env:FFMPEG_DIR = $FfmpegDir
Push-Location $Repo
try {
    & cargo build -p eternal-app --release --features eternal-app/native-ffmpeg
    if ($LASTEXITCODE -ne 0) {
        throw 'The release build failed.'
    }

    if (Test-Path $AppDir) {
        Remove-Item -LiteralPath $AppDir -Recurse -Force
    }
    New-Item -ItemType Directory -Path (Join-Path $AppDir 'licenses') -Force | Out-Null

    Copy-Item (Join-Path $Repo 'target\release\eternal-app.exe') (Join-Path $AppDir 'Eternal.exe')
    if ($SigningThumbprint) {
        Sign-ReleaseFile (Join-Path $AppDir 'Eternal.exe')
    }
    Copy-Item (Join-Path $FfmpegDir 'bin\*.dll') $AppDir
    $ffmpegLicense = Join-Path $FfmpegDir 'LICENSE.txt'
    if (-not (Test-Path -LiteralPath $ffmpegLicense)) {
        throw "FFmpeg LICENSE.txt is required for the release licence bundle: $ffmpegLicense"
    }
    $licensesDir = Join-Path $AppDir 'licenses'
    Copy-Item -LiteralPath $ffmpegLicense -Destination (Join-Path $licensesDir 'ffmpeg-LICENSE.txt')
    Copy-Item -LiteralPath (Join-Path $Repo 'LICENSE') -Destination (Join-Path $licensesDir 'LICENSE')
    Copy-Item -LiteralPath (Join-Path $Repo 'THIRD_PARTY_NOTICES.md') -Destination (Join-Path $licensesDir 'THIRD_PARTY_NOTICES.md')
    Copy-Item -LiteralPath (Join-Path $Repo 'TRADEMARKS.md') -Destination (Join-Path $licensesDir 'TRADEMARKS.md')
    Copy-Item -LiteralPath (Join-Path $Repo 'crates\eternal-app\assets\fonts\README.md') -Destination (Join-Path $licensesDir 'README-fonts.md')
    Get-ChildItem (Join-Path $Repo 'crates\eternal-app\assets\fonts') -Filter 'OFL-*.txt' |
        Copy-Item -Destination $licensesDir
    foreach ($notice in @('CATPPUCCIN-NOTICE.txt', 'ITERM2-LICENSE.txt', 'PROVENANCE.md')) {
        $source = Join-Path $Repo "assets\themes\$notice"
        if (-not (Test-Path -LiteralPath $source)) {
            throw "Theme licence/provenance file is missing: $source"
        }
        Copy-Item -LiteralPath $source -Destination (Join-Path $licensesDir $notice)
    }

    $zip = Join-Path $Dist "Eternal-$Version-windows-x64.zip"
    if (Test-Path $zip) { Remove-Item -LiteralPath $zip -Force }
    Compress-Archive -Path (Join-Path $AppDir '*') -DestinationPath $zip

    if (-not $SkipInstaller) {
        if (-not $Iscc) {
            $Iscc = (Get-Command iscc -ErrorAction SilentlyContinue).Source
        }
        if (-not $Iscc) {
            $programFilesX86 = [Environment]::GetFolderPath('ProgramFilesX86')
            foreach ($folder in @('Inno Setup 7', 'Inno Setup 6')) {
                $candidate = Join-Path $programFilesX86 "$folder\ISCC.exe"
                if (Test-Path $candidate) { $Iscc = $candidate; break }
            }
        }
        if (-not $Iscc) {
            throw 'Inno Setup (ISCC.exe) was not found. Install Inno Setup 6/7 or pass -Iscc.'
        }
        $iss = Join-Path $Repo 'installer\eternal.iss'
        & $Iscc "/DEternalVersion=$AppVersion" "/DEternalFullVersion=$Version" "/DSourceDir=$AppDir" $iss
        if ($LASTEXITCODE -ne 0) {
            throw 'Inno Setup failed.'
        }
        if ($SigningThumbprint) {
            $installer = Join-Path $Dist "Eternal-$Version-windows-x64-setup.exe"
            if (-not (Test-Path -LiteralPath $installer)) {
                throw "Expected installer was not produced: $installer"
            }
            Sign-ReleaseFile $installer
        }
    }

    Get-ChildItem $Dist -File | Where-Object { $_.Name -match '\.(exe|zip)$' } | ForEach-Object {
        $hash = (Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
        "$hash  $($_.Name)" | Set-Content -LiteralPath "$($_.FullName).sha256" -Encoding ASCII
        Write-Output "$($_.Name)  $hash"
    }
}
finally {
    Pop-Location
}
