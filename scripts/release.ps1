# Builds the release files to give to other people: the exe with build paths removed, its MD5 and
# SHA-256 hashes, the licence and crate notices, and a source zip of the committed tree. The exe is
# signed if a certificate is set up. Nothing is uploaded. It refuses to build from uncommitted changes.
#   powershell -ExecutionPolicy Bypass -File scripts\release.ps1 [-OutDir dist]
# To sign, set DL_CONN_RS_SIGN_THUMBPRINT to a certificate's thumbprint in your Windows certificate store.
# Never put a key or password in this repo.
param(
    [string]$OutDir = 'dist',
    [switch]$BuildOnly
)
$ErrorActionPreference = 'Stop'
$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"
$root = Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)
Set-Location $root

# Otherwise the exe and the source zip given with it could differ.
if (-not $BuildOnly -and (git status --porcelain)) {
    Write-Output 'There are uncommitted changes. Commit them, then build the release.'
    exit 1
}

$fresh = Join-Path $root 'target\notices.txt'
& powershell -NoProfile -ExecutionPolicy Bypass -File (Join-Path $root 'scripts\notices.ps1') -OutFile $fresh | Out-Null
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
$committed = Join-Path $root 'assets\THIRD_PARTY_NOTICES.txt'
if ((Get-FileHash $fresh).Hash -ne (Get-FileHash $committed).Hash) {
    Write-Output 'assets\THIRD_PARTY_NOTICES.txt is out of date. Run scripts\notices.ps1.'
    exit 1
}

$cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $env:USERPROFILE '.cargo' }
$rustupHome = if ($env:RUSTUP_HOME) { $env:RUSTUP_HOME } else { Join-Path $env:USERPROFILE '.rustup' }
# Setting this replaces the flags in .cargo\config.toml, so the static CRT is repeated here. The
# longest prefixes come first, because the compiler applies the last match.
$env:RUSTFLAGS = @(
    '-C target-feature=+crt-static',
    '-C control-flow-guard',
    "--remap-path-prefix=$env:USERPROFILE=user",
    "--remap-path-prefix=$rustupHome=rustup",
    "--remap-path-prefix=$cargoHome\registry\src=crates",
    "--remap-path-prefix=$root=dl-conn-rs"
) -join ' '
cargo build --release --locked --target-dir target\dist
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
$exe = Join-Path $root 'target\dist\release\DayShiftResolver.exe'

# Anything that identifies this PC or its user mustn't be in something given to others.
$text = [Text.Encoding]::GetEncoding(28591).GetString([IO.File]::ReadAllBytes($exe))
$leaks = @($env:USERNAME, $env:USERPROFILE, $root, '\Users\', '\.cargo\', '\.rustup\') | Where-Object { $_ -and $text.Contains($_) }
if ($leaks) {
    Write-Output "The exe contains machine paths: $($leaks -join ', ')"
    exit 1
}
# The live tests build with test-hooks into the same crate. That must never be what ships.
if ($text.Contains('DL_CONN_RS_DATA_DIR')) {
    Write-Output 'The exe was built with test hooks.'
    exit 1
}
Write-Output ("{0}: {1:N1} MB, no machine paths" -f $exe, ((Get-Item $exe).Length / 1MB))
if ($BuildOnly) { exit 0 }

New-Item -ItemType Directory -Force $OutDir | Out-Null
# Only this script's own files are removed, so an old release can't be uploaded with a new one.
Get-ChildItem $OutDir -File | Where-Object {
    $_.Name -match '^((dl-conn-rs|DayShiftResolver)(\.exe(\.md5|\.sha256)?|-[\d.]+-source\.zip)|THIRD_PARTY_NOTICES\.txt|LICENSE\.txt|update\.(txt|sig))$'
} | Remove-Item -Force
$out = Join-Path $OutDir 'DayShiftResolver.exe'
Copy-Item $exe $out -Force
Copy-Item $committed (Join-Path $OutDir 'THIRD_PARTY_NOTICES.txt') -Force

if ($env:DL_CONN_RS_SIGN_THUMBPRINT) {
    $signtool = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\*\x64\signtool.exe" | Sort-Object FullName | Select-Object -Last 1
    if (-not $signtool) { throw 'signtool.exe not found. Install the Windows SDK.' }
    & $signtool.FullName sign /sha1 $env:DL_CONN_RS_SIGN_THUMBPRINT /fd SHA256 /tr http://timestamp.digicert.com /td SHA256 $out
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    Write-Output 'Signed.'
} else {
    Write-Output 'Not signed: DL_CONN_RS_SIGN_THUMBPRINT is not set, so users will see "Unknown publisher".'
}
foreach ($algorithm in 'MD5', 'SHA256') {
    $hash = (Get-FileHash $out -Algorithm $algorithm).Hash.ToLower()
    Set-Content (Join-Path $OutDir "DayShiftResolver.exe.$($algorithm.ToLower())") "$hash  DayShiftResolver.exe" -Encoding ASCII
    Write-Output "${algorithm}: $hash"
}

Copy-Item (Join-Path $root 'LICENSE') (Join-Path $OutDir 'LICENSE.txt') -Force
$metadata = cargo metadata --locked --no-deps --format-version 1 | ConvertFrom-Json
$version = $metadata.packages[0].version

# The updater's manifest: what the app downloads and checks, signed so a mirror or a bad network
# can't hand it another exe.
$sha256 = (Get-FileHash $out -Algorithm SHA256).Hash.ToLower()
$manifest = Join-Path $OutDir 'update.txt'
$lines = @(
    'product=DayShift Resolver',
    "version=$version",
    "size=$((Get-Item $out).Length)",
    "sha256=$sha256"
)
Set-Content $manifest $lines -Encoding ASCII

$keyPath = $env:DAYSHIFT_UPDATE_KEY
$keyPassword = $env:DAYSHIFT_UPDATE_KEY_PASSWORD
if (-not $keyPath) {
    throw 'DAYSHIFT_UPDATE_KEY is not set, so update.txt can''t be signed. Set it to the .pfx from scripts\new-update-key.ps1.'
}
$certificate = New-Object System.Security.Cryptography.X509Certificates.X509Certificate2($keyPath, $keyPassword)
$signing = [System.Security.Cryptography.X509Certificates.ECDsaCertificateExtensions]::GetECDsaPrivateKey($certificate)
if (-not $signing) { throw 'The update key has no ECDSA private key.' }
$bytes = [IO.File]::ReadAllBytes($manifest)
$signature = $signing.SignData($bytes, [System.Security.Cryptography.HashAlgorithmName]::SHA256)
if (-not $signing.VerifyData($bytes, $signature, [System.Security.Cryptography.HashAlgorithmName]::SHA256)) {
    throw 'The update signature did not verify with the signing key.'
}
[IO.File]::WriteAllBytes((Join-Path $OutDir 'update.sig'), $signature)

# The signing key must be one the app already trusts, or no copy will accept this update.
$public = $signing.ExportParameters($false).Q
$publicHex = (($public.X | ForEach-Object { $_.ToString('x2') }) -join '') +
             (($public.Y | ForEach-Object { $_.ToString('x2') }) -join '')
$embedded = Get-Content (Join-Path $root 'src\update.rs') |
    Select-String '"([0-9a-f]{128})"' |
    ForEach-Object { $_.Matches } |
    ForEach-Object { $_.Groups[1].Value }
if ($embedded -notcontains $publicHex) {
    throw "The signing key isn't one of PUBLIC_KEYS in src/update.rs. No app would accept this update."
}
Write-Output "Update manifest signed: $manifest"

$source = Join-Path $OutDir "DayShiftResolver-$version-source.zip"
git archive --format=zip --prefix="DayShiftResolver-$version/" -o $source HEAD
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
Write-Output "Source: $source"
