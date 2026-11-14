#Requires -Version 5.1
<#
.SYNOPSIS
  Build and package CLV3000 Plus for Windows.
.DESCRIPTION
  Builds clv-app in release mode, assembles a distributable folder
  (exe + bundled assets), writes a SHA256 checksum, optionally signs the
  executable with signtool (only when CLV_SIGN_CERT is set), and zips the
  result. Signing is strictly optional: with no certificate the script
  prints a note and finishes normally with an unsigned build.

  No credential values are stored in this file. CLV_SIGN_CERT is read from
  the environment at runtime; optional CLV_SIGN_PASSWORD / CLV_SIGN_TIMESTAMP
  are likewise only ever read from the environment.
#>
[CmdletBinding()]
param()

$ErrorActionPreference = "Stop"
Set-StrictMode -Version Latest
# StrictMode 下读取未定义的 $LASTEXITCODE 会报错；先初始化，
# 后续 native command（cargo / signtool）会覆盖它。
$LASTEXITCODE = 0

$Root = Split-Path -Parent $PSScriptRoot
$AppName = "CLV3000 Plus"
$ExeName = "clv3000-plus.exe"

$VersionLine = Select-String -Path (Join-Path $Root "Cargo.toml") -Pattern '^version = "([^"]+)"$' |
    Select-Object -First 1
if (-not $VersionLine) {
    throw "Cannot read workspace version from Cargo.toml"
}
$Version = $VersionLine.Matches[0].Groups[1].Value

$ReleaseDir = Join-Path $Root "target/release"
$Exe = Join-Path $ReleaseDir $ExeName
$Stage = Join-Path $ReleaseDir "clv3000-plus-$Version-win"
$Zip = Join-Path $ReleaseDir "clv3000-plus-$Version-win.zip"
$Checksum = "$Zip.sha256"

Push-Location $Root
try {
    & cargo build -p clv-app --release
    if ($LASTEXITCODE -ne 0) {
        throw "cargo build failed with exit code $LASTEXITCODE"
    }
}
finally {
    Pop-Location
}

if (-not (Test-Path $Exe)) {
    throw "Built executable not found: $Exe"
}

# Assemble the distributable folder (exe + resources).
if (Test-Path $Stage) {
    Remove-Item -Recurse -Force $Stage
}
New-Item -ItemType Directory -Path $Stage -Force | Out-Null
Copy-Item $Exe -Destination $Stage

$Assets = Join-Path $Root "assets"
foreach ($rel in @("icons/icon_app.ico", "icons/icon_app.png", "icons/tray.png")) {
    $src = Join-Path $Assets $rel
    if (Test-Path $src) {
        $dstDir = Join-Path $Stage (Split-Path -Parent $rel)
        New-Item -ItemType Directory -Path $dstDir -Force | Out-Null
        Copy-Item $src -Destination $dstDir
    }
}

# Optional signing — never blocks when credentials are absent.
$Cert = $env:CLV_SIGN_CERT
if ($Cert) {
    $SignTool = Get-Command signtool.exe -ErrorAction SilentlyContinue
    if (-not $SignTool) {
        Write-Warning "CLV_SIGN_CERT is set but signtool.exe was not found in PATH; skipping signing."
    }
    else {
        $signArgs = @("sign", "/fd", "SHA256")
        if (Test-Path $Cert) {
            # Value is a path to a .pfx/.p12 file.
            $signArgs += @("/f", $Cert)
            if ($env:CLV_SIGN_PASSWORD) {
                $signArgs += @("/p", $env:CLV_SIGN_PASSWORD)
            }
        }
        else {
            # Otherwise treat the value as a certificate subject name in the store.
            $signArgs += @("/n", $Cert)
        }
        if ($env:CLV_SIGN_TIMESTAMP) {
            $signArgs += @("/tr", $env:CLV_SIGN_TIMESTAMP, "/td", "SHA256")
        }
        $signArgs += (Join-Path $Stage $ExeName)
        & $SignTool.Source @signArgs
        if ($LASTEXITCODE -ne 0) {
            throw "signtool failed with exit code $LASTEXITCODE"
        }
        Write-Host "Signed $ExeName"
    }
}
else {
    Write-Host "CLV_SIGN_CERT not set - skipping code signing (unsigned build)."
}

# Zip the distributable folder.
if (Test-Path $Zip) {
    Remove-Item -Force $Zip
}
Compress-Archive -Path (Join-Path $Stage "*") -DestinationPath $Zip -CompressionLevel Optimal

# SHA256 checksum for the zip.
$hash = (Get-FileHash -Path $Zip -Algorithm SHA256).Hash.ToLowerInvariant()
"$hash  $(Split-Path -Leaf $Zip)" | Set-Content -Path $Checksum -Encoding ASCII -NoNewline

Write-Host "Built $Zip"
Write-Host "Checksum: $hash ($Checksum)"
