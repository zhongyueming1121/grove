# Build with PowerShell 7, the MSVC x64 Rust toolchain, Windows SDK and WiX 3.14.
param([string]$WixBin = "$env:WIX\bin", [string]$OutputDir = "$PSScriptRoot\dist")
$ErrorActionPreference = 'Stop'
Push-Location $PSScriptRoot
try {
    if (-not $IsWindows -or -not (rustc -vV | Select-String '^host: x86_64-pc-windows-msvc$')) {
        throw 'Run this script on Windows x64 using the MSVC Rust toolchain.'
    }
    foreach ($tool in 'candle.exe','light.exe') {
        if (-not (Test-Path (Join-Path $WixBin $tool))) { throw "Missing WiX tool $tool in $WixBin" }
    }
    $metadata = cargo metadata --no-deps --locked --format-version 1 | ConvertFrom-Json
    if ($LASTEXITCODE) { throw 'Cannot read Cargo metadata' }
    $version = $metadata.packages[0].version
    $exe = Join-Path $metadata.target_directory 'release\grove.exe'
    cargo build --locked --release --bin grove
    if ($LASTEXITCODE) { throw 'Release build failed' }
    if ((Get-Item $exe).VersionInfo.ProductVersion -ne $version) {
        throw 'Executable version does not match Cargo metadata'
    }
    $output = New-Item -Force -ItemType Directory -Path $OutputDir
    $msi = Join-Path $output.FullName 'Grove-windows-x64.msi'
    $object = Join-Path $metadata.target_directory 'release\Grove.wixobj'
    & "$WixBin\candle.exe" -nologo -arch x64 "-dGroveVersion=$version" "-dGroveExe=$exe" -out $object windows\Grove.wxs
    if ($LASTEXITCODE) { throw 'WiX compilation failed' }
    & "$WixBin\light.exe" -nologo -spdb -out $msi $object
    if ($LASTEXITCODE) { throw 'MSI link or validation failed' }
    $hash = (Get-FileHash -Algorithm SHA256 $msi).Hash.ToLowerInvariant()
    "$hash  $(Split-Path $msi -Leaf)" | Set-Content "$msi.sha256" -Encoding ascii
    Write-Output "Grove $version  $msi  SHA256 $hash"
} finally {
    Pop-Location
}
