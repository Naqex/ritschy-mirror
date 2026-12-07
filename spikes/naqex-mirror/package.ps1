[CmdletBinding()]
param([switch]$Build)
$ErrorActionPreference = 'Stop'
Push-Location $PSScriptRoot
try {
    if ($Build) {
        cargo +stable-x86_64-pc-windows-gnu build --release --locked --offline
        if ($LASTEXITCODE -ne 0) { throw 'Release build failed.' }
    }
    $executable = Join-Path $PSScriptRoot 'target\release\naqex-mirror.exe'
    if (-not (Test-Path -LiteralPath $executable)) { throw 'Build the Release executable first.' }
    $destination = Join-Path $PSScriptRoot 'target\release\NaqexMirror-kit'
    New-Item -ItemType Directory -Path $destination -Force | Out-Null
    Copy-Item -LiteralPath $executable -Destination (Join-Path $destination 'naqex-mirror.exe')
    foreach ($file in @('Setup-InputSharing.ps1', 'INPUT_SHARING.md')) {
        Copy-Item -LiteralPath (Join-Path $PSScriptRoot $file) -Destination (Join-Path $destination $file)
    }
    Copy-Item -LiteralPath (Join-Path $PSScriptRoot '..\..\LICENSE') -Destination (Join-Path $destination 'LICENSE')
    $branding = Join-Path $destination 'assets'
    New-Item -ItemType Directory -Path $branding -Force | Out-Null
    Copy-Item -LiteralPath (Join-Path $PSScriptRoot '..\..\assets\app.ico') -Destination (Join-Path $branding 'app.ico')
    Copy-Item -LiteralPath (Join-Path $PSScriptRoot '..\..\docs\icon.png') -Destination (Join-Path $branding 'icon.png')
    $readme = [IO.File]::ReadAllText((Join-Path $PSScriptRoot 'README.md')).Replace('../../docs/', 'docs/')
    [IO.File]::WriteAllText((Join-Path $destination 'README.md'), $readme, [Text.UTF8Encoding]::new($false))
    $kitDocs = Join-Path $destination 'docs'
    New-Item -ItemType Directory -Path $kitDocs -Force | Out-Null
    foreach ($document in @('NATIVE_IMPLEMENTATION.md', 'STATUS.md', 'REWRITE_PROPOSAL.md')) {
        $content = [IO.File]::ReadAllText((Join-Path $PSScriptRoot ('..\..\docs\' + $document))).Replace('../spikes/naqex-mirror/README.md', '../README.md').Replace('../spikes/naqex-mirror/INPUT_SHARING.md', '../INPUT_SHARING.md')
        [IO.File]::WriteAllText((Join-Path $kitDocs $document), $content, [Text.UTF8Encoding]::new($false))
    }
    $launcher = "Start-Process -FilePath (Join-Path `$PSScriptRoot 'naqex-mirror.exe') -ArgumentList '--show' -WindowStyle Normal`r`n"
    [IO.File]::WriteAllText((Join-Path $destination 'Start-Mirror.ps1'), $launcher, [Text.UTF8Encoding]::new($false))
    $manifest = [ordered]@{
        Product = 'Naqex Mirror native prototype'
        Version = (Select-String -LiteralPath (Join-Path $PSScriptRoot 'Cargo.toml') -Pattern '^version = "([^"]+)"$' | Select-Object -First 1).Matches[0].Groups[1].Value
        Attribution = 'Derived from RitschyMirror, Copyright (c) 2026 RitschyRigz, MIT'
        ExecutableSha256 = (Get-FileHash -LiteralPath (Join-Path $destination 'naqex-mirror.exe') -Algorithm SHA256).Hash
        Bytes = (Get-Item -LiteralPath $executable).Length
    }
    $manifest | ConvertTo-Json | Set-Content -LiteralPath (Join-Path $destination 'manifest.json') -Encoding utf8
    Write-Output 'Portable prototype packaged under target/release/NaqexMirror-kit; no settings or secrets included.'
} finally {
    Pop-Location
}
