# Build a clean desktop kit. No settings or library files are ever included.
# Use release.ps1 for a complete release.
param([switch]$SkipBuild)
$ErrorActionPreference = 'Stop'
Push-Location -LiteralPath $PSScriptRoot
try {
    if (-not $SkipBuild) {
        & .\build-windows.ps1
    }
    python -I -B maintenance/third_party.py
    if ($LASTEXITCODE) { throw 'Third-party notices need review' }
    python -I -B maintenance/distribution.py
    if ($LASTEXITCODE) { throw 'Build input review failed' }
    $window = Get-Item -LiteralPath 'desktop\target\release\vault-desktop.exe'
    $version = $window.VersionInfo.FileVersion
    if ($version -notmatch '^\d+\.\d+\.\d+(?:\+[A-Za-z0-9-]+(?:\.[A-Za-z0-9-]+)*)?$') { throw 'Invalid desktop version' }
    $name = "Offline-Vault-$version-Windows-x64"
    $base = Join-Path $PSScriptRoot 'dist'
    $folder = Join-Path $base $name
    $zip = "$folder.zip"
    if ((Test-Path -LiteralPath $folder) -or (Test-Path -LiteralPath $zip)) {
        throw 'This version is already staged. Keep it and select a new version before packaging.'
    }
    $app = Join-Path $folder 'App'
    New-Item -Path $app -ItemType Directory | Out-Null
    Copy-Item -LiteralPath $window.FullName -Destination (Join-Path $folder 'Offline Vault.exe')
    Copy-Item -LiteralPath 'desktop\START HERE.txt','desktop\Preview desktop.cmd','desktop\Open Vault.cmd','desktop\Preview offline.cmd' -Destination $folder
    Copy-Item -LiteralPath 'target\release\offline-vault.exe' -Destination (Join-Path $app 'OfflineVault.exe')
    Copy-Item -LiteralPath 'native\libzim\COPYING','native\RUNTIME.txt','QUICKSTART.txt','assets\THIRD-PARTY-NOTICES.txt' -Destination $app
    if (Test-Path -LiteralPath 'LICENSE') { Copy-Item -LiteralPath 'LICENSE' -Destination (Join-Path $folder 'LICENSE.txt') }
    $rows = @(Get-Content -LiteralPath 'native\runtime.sha256')
    if ($rows.Count -ne 6) { throw 'Unexpected reader component count' }
    foreach ($row in $rows) {
        $hash,$leaf = $row.Split(' ')
        if ($leaf -notmatch '^[a-zA-Z0-9.-]+\.dll$') { throw 'Unexpected reader file name' }
        $source = Join-Path 'target\release' $leaf
        if ((Get-FileHash -LiteralPath $source).Hash -ne $hash) { throw "Reader mismatch $leaf" }
        Copy-Item -LiteralPath $source -Destination $app
    }
    $programs = Get-ChildItem -LiteralPath $app -File | Where-Object { $_.Extension -in @('.dll','.exe') }
    $programs | ForEach-Object { "$((Get-FileHash -LiteralPath $_.FullName).Hash) $($_.Name)" } |
        Set-Content -LiteralPath (Join-Path $app 'SHA256SUMS.txt') -Encoding ascii
    $result = & (Join-Path $folder 'Offline Vault.exe') --self-test | Out-String
    if ($LASTEXITCODE -ne 0 -or $result -notmatch 'Vault desktop passed') { throw "Desktop self-test failed $result" }
    $files = @(Get-ChildItem -LiteralPath $folder -Recurse -File -Force)
    if ($files.Count -notin @(17,18) -or ($files | Where-Object { $_.Extension -in @('.sqlite','.db','.log','.part') })) {
        throw 'Unexpected desktop package contents'
    }
    # Name every entry here. Windows PowerShell 5.1 would write backslashes.
    Add-Type -AssemblyName System.IO.Compression, System.IO.Compression.FileSystem
    $archive = [IO.Compression.ZipFile]::Open($zip,[IO.Compression.ZipArchiveMode]::Create)
    try {
        foreach ($file in $files) {
            $entry = $name + '/' + $file.FullName.Substring($folder.Length + 1).Replace('\','/')
            [void][IO.Compression.ZipFileExtensions]::CreateEntryFromFile($archive,$file.FullName,$entry,[IO.Compression.CompressionLevel]::Optimal)
        }
    } finally {
        $archive.Dispose()
    }
    "$((Get-FileHash -LiteralPath $zip).Hash)  $name.zip" | Set-Content -LiteralPath "$zip.sha256" -Encoding ascii
    python -I -B maintenance/distribution.py --kit
    if ($LASTEXITCODE) { throw 'ZIP review failed. Do not share this version.' }
    Write-Output $result
    Write-Output $zip
} finally {
    Pop-Location
}
