# Fail before Android builds if UI sources contain malformed UTF-8 or common mojibake.
$ErrorActionPreference = "Stop"
$root = [System.IO.Path]::Combine($PSScriptRoot, '..', 'app', 'src', 'main')
$utf8 = New-Object System.Text.UTF8Encoding($false, $true)
$markers = @([char]0x00C3, [char]0x00C2, [char]0xFFFD)
$pair = [string][char]0x00E2 + [char]0x20AC
$files = Get-ChildItem -LiteralPath $root -Recurse -File |
  Where-Object { $_.Extension -in ".kt", ".xml" }

foreach ($file in $files) {
  $text = [System.IO.File]::ReadAllText($file.FullName, $utf8)
  $lines = $text -split "`r?`n"
  for ($index = 0; $index -lt $lines.Count; $index++) {
    $line = $lines[$index]
    if ($markers | Where-Object { $line.Contains([string]$_) }) {
      throw "Text encoding marker in $($file.FullName):$($index + 1)"
    }
    if ($line.Contains($pair)) {
      throw "Text encoding marker in $($file.FullName):$($index + 1)"
    }
  }
}
Write-Host "Text encoding check passed ($($files.Count) Android source files)."
