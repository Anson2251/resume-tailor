param(
    [string]$Version = "",
    [string]$Target = ""
)

$ErrorActionPreference = "Stop"

if ([string]::IsNullOrWhiteSpace($Version)) {
    $match = Select-String -Path "Cargo.toml" -Pattern '^version\s*=\s*"([^"]+)"' | Select-Object -First 1
    $Version = $match.Matches[0].Groups[1].Value
}
$Version = $Version.TrimStart('v')

if ([string]::IsNullOrWhiteSpace($Target)) {
    $bin = "target\release\resume-tailor.exe"
    $arch = if ($env:PROCESSOR_ARCHITECTURE -eq "ARM64") { "arm64" } else { "amd64" }
} else {
    $bin = "target\$Target\release\resume-tailor.exe"
    $arch = if ($Target -like "aarch64-*") { "arm64" } else { "amd64" }
}

$pkgName = "resume-tailor-$Version-windows-$arch"
$stage = "dist\$pkgName"

if (Test-Path $stage) {
    Remove-Item -Recurse -Force $stage
}
New-Item -ItemType Directory -Force -Path $stage | Out-Null

Copy-Item $bin "$stage\resume-tailor.exe"
Copy-Item "public\icons\icon.ico" "$stage\icon.ico"
Copy-Item "LICENSE" "$stage\LICENSE"

Compress-Archive -Path "$stage\*" -DestinationPath "dist\$pkgName.zip" -Force
Remove-Item -Recurse -Force $stage
