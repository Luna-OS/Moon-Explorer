# Puts the official 7-Zip that Moon Explorer ships (the second archive engine, crates/rf-archive/src/sevenzip.rs) into a folder:
#
#   pwsh scripts/fetch-7zip.ps1 -Arch x64   -Dest publish/7zip          (the release; arm64 likewise)
#   pwsh scripts/fetch-7zip.ps1 -Arch x64   -Dest target/debug/7zip     (to run the app or the tests from a build)
#
# The folder gets 7z.exe, 7z.dll and 7-Zip's License.txt (LGPL, with the unRAR restriction). The setup is downloaded from
# 7-zip.org and checked against the SHA-256 below, so every build ships exactly this 7-Zip: the same version Moon Zip ships
# (Luna-OS/Moon-Zip, scripts/fetch-7zip.cjs). The setup is a 7z archive; it is opened with a 7-Zip that is already there (GitHub's
# Windows runners have one in Program Files) or one given with -Unpacker.
param(
    [Parameter(Mandatory = $true)][ValidateSet('x64', 'arm64')][string]$Arch,
    [Parameter(Mandatory = $true)][string]$Dest,
    [string]$Unpacker
)
$ErrorActionPreference = 'Stop'

$Version = '26.03'
$Hashes = @{
    'x64'   = '0859c524b8a63551848f0c246abddcb1d0b7b656b0fbfe879f8d85e61a9e6edd'
    'arm64' = 'e22ce71c11dcf503c448fe51e56f41830eb4e1344fa5c7731ae63bce533a8e8e'
}
$Name = "7z$($Version.Replace('.', ''))-$Arch.exe"

$marker = Join-Path $Dest 'VERSION'
if ((Test-Path (Join-Path $Dest '7z.exe')) -and (Test-Path $marker) -and ((Get-Content $marker -Raw).Trim() -eq "$Version $Arch")) {
    Write-Host "7-Zip $Version ($Arch) is already in $Dest"
    exit 0
}

if (-not $Unpacker) {
    $Unpacker = @("$env:ProgramFiles\7-Zip\7z.exe", "${env:ProgramFiles(x86)}\7-Zip\7z.exe") | Where-Object { $_ -and (Test-Path $_) } | Select-Object -First 1
}
if (-not $Unpacker) { throw 'No 7-Zip to open the setup with: install 7-Zip or pass -Unpacker <7z.exe>' }

$tmp = Join-Path ([IO.Path]::GetTempPath()) "moon-explorer-7zip-$PID"
New-Item -ItemType Directory $tmp -Force | Out-Null
try {
    $setup = Join-Path $tmp $Name
    Write-Host "Downloading https://www.7-zip.org/a/$Name"
    Invoke-WebRequest -Uri "https://www.7-zip.org/a/$Name" -OutFile $setup -UseBasicParsing
    $hash = (Get-FileHash $setup -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($hash -ne $Hashes[$Arch]) { throw "$Name has SHA-256 $hash, expected $($Hashes[$Arch])" }
    $out = Join-Path $tmp 'out'
    & $Unpacker x -y "-o$out" $setup 7z.exe 7z.dll License.txt | Out-Null
    if ($LASTEXITCODE -ne 0) { throw "Could not unpack $Name (exit code $LASTEXITCODE)" }
    New-Item -ItemType Directory $Dest -Force | Out-Null
    Copy-Item (Join-Path $out '7z.exe'), (Join-Path $out '7z.dll'), (Join-Path $out 'License.txt') $Dest -Force
    Set-Content -Path $marker -Value "$Version $Arch" -NoNewline
    Write-Host "7-Zip $Version ($Arch) is in $Dest"
} finally {
    Remove-Item $tmp -Recurse -Force -ErrorAction SilentlyContinue
}
