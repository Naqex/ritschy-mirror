[CmdletBinding()]
param(
    [switch]$Install,
    [switch]$OpenSettings,
    [string]$InstallerPath
)
$ErrorActionPreference = 'Stop'
$version = '0.102.3101.0'
$candidates = @(
    (Join-Path $env:LOCALAPPDATA 'PowerToys\PowerToys.exe'),
    (Join-Path $env:LOCALAPPDATA 'Programs\PowerToys\PowerToys.exe'),
    (Join-Path $env:ProgramFiles 'PowerToys\PowerToys.exe')
)
$runner = $candidates | Where-Object { Test-Path -LiteralPath $_ } | Select-Object -First 1
if (-not $runner -and $Install) {
    if (-not $InstallerPath) {
        $InstallerPath = Join-Path $env:TEMP "Naqex-PowerToysUserSetup-$version-x64.exe"
        if (-not (Test-Path -LiteralPath $InstallerPath)) {
            $url = "https://github.com/microsoft/PowerToys/releases/download/v0.102.3101/PowerToysUserSetup-$version-x64.exe"
            Invoke-WebRequest -UseBasicParsing -Uri $url -OutFile $InstallerPath
        }
    }
    $signature = Get-AuthenticodeSignature -LiteralPath $InstallerPath
    if ($signature.Status -ne 'Valid' -or $signature.SignerCertificate.Subject -notmatch '^CN=Microsoft Corporation,') {
        throw 'Installer must have a valid Microsoft Corporation signature.'
    }
    if ((Get-Item -LiteralPath $InstallerPath).Length -ne 323951160) {
        throw 'Unexpected installer size for pinned PowerToys version.'
    }
    if ((Get-FileHash -LiteralPath $InstallerPath -Algorithm SHA256).Hash -ne '4B4C49A31E8B7E6A36647CCD3033ACB0AD56C306595A9409E59865C3C27D1CF2') {
        throw 'Installer hash does not match the pinned signed release.'
    }
    $settingsRoot = Join-Path $env:LOCALAPPDATA 'Microsoft\PowerToys'
    $general = Join-Path $settingsRoot 'settings.json'
    $module = Join-Path $settingsRoot 'MouseWithoutBorders\settings.json'
    # Seed only a fresh profile; never overwrite an owner's existing PowerToys settings.
    if (-not (Test-Path -LiteralPath $general) -and -not (Test-Path -LiteralPath $module)) {
        $enabled = [ordered]@{}
        # EnabledModules.cs in the pinned Microsoft release is the schema source.
        foreach ($name in @(
            'FancyZones', 'Image Resizer', 'File Explorer Preview', 'File Explorer', 'Shortcut Guide',
            'PowerRename', 'Keyboard Manager', 'PowerToys Run', 'ColorPicker',
            'CropAndLock', 'Awake', 'MouseWithoutBorders', 'FindMyMouse', 'AltWindowCycle',
            'MouseHighlighter', 'MouseJump', 'AlwaysOnTop', 'MousePointerCrosshairs',
            'QuickAccent', 'TextExtractor', 'AdvancedPaste', 'Measure Tool', 'Hosts',
            'File Locksmith', 'Peek', 'RegistryPreview', 'CmdNotFound',
            'EnvironmentVariables', 'NewPlus', 'Workspaces', 'CmdPal', 'ZoomIt',
            'AutoHideCursor', 'CursorWrap', 'MouseButtonLock', 'LightSwitch',
            'PowerDisplay', 'GrabAndMove'
        )) { $enabled[$name] = ($name -eq 'MouseWithoutBorders') }
        $utf8 = [Text.UTF8Encoding]::new($false)
        New-Item -ItemType Directory -Path (Split-Path $module) -Force | Out-Null
        [IO.File]::WriteAllText($general, ([ordered]@{
            startup = $false; run_elevated = $false; enabled = $enabled
            show_whats_new_after_updates = $false; enable_quick_access = $false
        } | ConvertTo-Json -Depth 6), $utf8)
        [IO.File]::WriteAllText($module, ([ordered]@{
            name = 'MouseWithoutBorders'; version = '1.1'
            properties = [ordered]@{
                UseService = @{ value = $false }
                ShareClipboard = @{ value = $false }
                TransferFile = @{ value = $false }
                MoveMouseRelatively = @{ value = $true }
                WrapMouse = @{ value = $false }
                BlockMouseAtScreenCorners = @{ value = $true }
                BlockScreenSaverOnOtherMachines = @{ value = $false }
                DisableEasyMouseWhenForegroundWindowIsFullscreen = @{ value = $true }
            }
        } | ConvertTo-Json -Depth 6), $utf8)
        Write-Output 'Fresh profile: only Mouse Without Borders enabled; no startup/service/clipboard/file sharing.'
    } else {
        Write-Output 'Existing PowerToys settings preserved. Enable/configure Mouse Without Borders in its settings.'
    }
    # The signed per-user installer may register its own local-subnet firewall exception.
    # No custom firewall rule, driver or SYSTEM service is installed by this script.
    $process = Start-Process -FilePath $InstallerPath -ArgumentList '/quiet', '/norestart' -PassThru -WindowStyle Hidden
    $process.WaitForExit()
    if ($process.ExitCode -notin @(0, 3010)) { throw "PowerToys setup failed: $($process.ExitCode)." }
    $runner = $candidates | Where-Object { Test-Path -LiteralPath $_ } | Select-Object -First 1
    if ($runner) {
        # Setup starts a runner before it returns. Stop only processes in this new install
        # so they cannot keep default modules alive; the next launch reads the preset.
        $installRoot = (Split-Path $runner) + [IO.Path]::DirectorySeparatorChar
        Get-CimInstance Win32_Process | Where-Object {
            $_.ExecutablePath -and $_.ExecutablePath.StartsWith($installRoot, [StringComparison]::OrdinalIgnoreCase)
        } | ForEach-Object { Stop-Process -Id $_.ProcessId -ErrorAction SilentlyContinue }
    }
}
if (-not $runner) { throw 'PowerToys not installed. Run ./Setup-InputSharing.ps1 -Install on each PC.' }
Write-Output 'PowerToys installed. This does not establish a peer connection.'
if ($OpenSettings) {
    Start-Process -FilePath $runner -ArgumentList '--open-settings=MouseWithoutBorders'
}
