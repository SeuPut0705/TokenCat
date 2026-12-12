# Produce the two entries accepted by tokencat-updater's Windows installer.
param([string]$ExpectedVersion)

$ErrorActionPreference = 'Stop'
Push-Location $PSScriptRoot
try {
    $metadata = cargo metadata --format-version 1 --no-deps --locked | ConvertFrom-Json
    if ($LASTEXITCODE) { throw 'Cargo metadata failed' }
    $version = ($metadata.packages | Where-Object name -eq 'tokencat-ffi').version
    if (!$version -or ($ExpectedVersion -and $version -cne $ExpectedVersion)) {
        throw "Unexpected Rust version '$version' (expected '$ExpectedVersion')"
    }
    cargo build --release -p tokencat-ffi --locked
    if ($LASTEXITCODE) { throw 'tokencat-ffi build failed' }

    $dll = Join-Path $metadata.target_directory 'release\tokencat_ffi.dll'
    dotnet publish TokenCat.csproj -c Release -r win-x64 --self-contained true --disable-build-servers -p:PublishSingleFile=true "-p:NativeDll=$dll" -o dist\publish
    if ($LASTEXITCODE) { throw 'TokenPet publish failed' }
    $exe = Join-Path $PSScriptRoot 'dist\publish\TokenCat.exe'
    if ((Get-ChildItem dist\publish -Name) -join ',' -cne 'TokenCat.exe') {
        throw 'Expected only TokenCat.exe in dist\publish'
    }
    $product = (Get-Item $exe).VersionInfo.ProductVersion
    Write-Output "TokenCat.exe ProductVersion $product"
    if ($product -cne $version) { throw "Expected ProductVersion $version" }
    & $exe --self-test | Out-Host
    if ($LASTEXITCODE) { throw 'TokenPet self-test failed' }
    Compress-Archive -LiteralPath @($exe, '..\..\LICENSE') -DestinationPath dist\TokenCat-Windows.zip -Force
    $zip = [System.IO.Compression.ZipFile]::OpenRead((Resolve-Path dist\TokenCat-Windows.zip))
    try {
        $names = ($zip.Entries.FullName | Sort-Object) -join ','
        if ($names -cne 'LICENSE,TokenCat.exe') { throw "Invalid ZIP contents: $names" }
    }
    finally { $zip.Dispose() }
}
finally {
    Pop-Location
}
