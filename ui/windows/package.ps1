# Produce the two entries accepted by tokencat-updater's Windows installer.
$ErrorActionPreference = 'Stop'
Push-Location $PSScriptRoot
try {
    $target = $env:CARGO_TARGET_DIR
    if (-not $target) { $target = Join-Path $PSScriptRoot 'obj\cargo' }
    cargo build --release -p tokencat-ffi --locked --target-dir $target
    if ($LASTEXITCODE) { throw 'tokencat-ffi build failed' }

    $dll = Join-Path $target 'release\tokencat_ffi.dll'
    dotnet publish TokenCat.csproj -c Release -r win-x64 --self-contained true -p:PublishSingleFile=true "-p:NativeDll=$dll" -o dist\publish
    if ($LASTEXITCODE) { throw 'TokenPet publish failed' }
    $exe = Join-Path $PSScriptRoot 'dist\publish\TokenCat.exe'
    & $exe --self-test | Out-Host
    if ($LASTEXITCODE) { throw 'TokenPet self-test failed' }
    Compress-Archive -LiteralPath @($exe, '..\..\LICENSE') -DestinationPath dist\TokenCat-Windows.zip -Force
}
finally {
    Pop-Location
}
