# Per-user install of modcursor. Run from the unpacked zip; no administrator rights needed.
#   powershell -ExecutionPolicy Bypass -File install.ps1
# Keep this file ASCII: 5.1 reads files without a BOM in the ANSI code page.
$ErrorActionPreference = 'Stop'

$source = $PSScriptRoot
$target = Join-Path $env:LOCALAPPDATA 'Programs\modcursor'
$exe = Join-Path $target 'modcursor.exe'

foreach ($required in 'modcursor.exe', 'modcursor-guard.exe', 'models', 'shell\modcursor.ps1', 'uninstall.ps1') {
    if (-not (Test-Path -LiteralPath (Join-Path $source $required))) {
        throw "$required is missing next to install.ps1; unpack the whole zip first."
    }
}
if ([IO.Path]::GetFullPath($source).TrimEnd('\') -eq $target) {
    throw 'Run install.ps1 from the unpacked zip, not from the installed folder.'
}

# Stop a running copy. Ask first, so that it restores the system pointer itself.
if (Test-Path -LiteralPath $exe) {
    # 5.1 turns redirected native stderr ("not running") into a terminating error under Stop.
    $ErrorActionPreference = 'Continue'
    & $exe quit 2>&1 | Out-Null
    $ErrorActionPreference = 'Stop'
    $mine = { Get-Process -Name $args[0] -ErrorAction SilentlyContinue | Where-Object { $_.Path -and $_.Path.StartsWith("$target\", [StringComparison]::OrdinalIgnoreCase) } }
    for ($i = 0; $i -lt 20 -and (& $mine 'modcursor'); $i++) { Start-Sleep -Milliseconds 250 }
    # The settings window, or an overlay that did not answer. The guard restores the pointer.
    & $mine 'modcursor' | Stop-Process -Force
    for ($i = 0; $i -lt 20 -and (& $mine 'modcursor-guard'); $i++) { Start-Sleep -Milliseconds 250 }
    if (& $mine 'modcursor-guard') {
        throw 'modcursor-guard.exe is still running. Wait a moment and run install.ps1 again.'
    }
}

New-Item -ItemType Directory -Force -Path $target, (Join-Path $target 'shell'), (Join-Path $target 'models') | Out-Null
foreach ($file in 'modcursor.exe', 'modcursor-guard.exe', 'uninstall.ps1', 'LICENSE', 'shell\modcursor.ps1') {
    $from = Join-Path $source $file
    if (Test-Path -LiteralPath $from) {
        Copy-Item -LiteralPath $from -Destination (Join-Path $target $file) -Force
    }
}
foreach ($model in Get-ChildItem -LiteralPath (Join-Path $source 'models') -Directory) {
    $to = Join-Path (Join-Path $target 'models') $model.Name
    if (Test-Path -LiteralPath $to) { Remove-Item -LiteralPath $to -Recurse -Force }
    Copy-Item -LiteralPath $model.FullName -Destination $to -Recurse
}
# Downloaded files are marked as remote, which RemoteSigned refuses to run.
Get-ChildItem -LiteralPath $target -Recurse -File | Unblock-File

$menu = [Environment]::GetFolderPath('Programs')
$shell = New-Object -ComObject WScript.Shell
foreach ($entry in @(@('modcursor', 'run'), @('modcursor settings', 'settings'))) {
    $link = $shell.CreateShortcut((Join-Path $menu "$($entry[0]).lnk"))
    $link.TargetPath = $exe
    $link.Arguments = $entry[1]
    $link.WorkingDirectory = $target
    # Minimised: the console closes itself at once.
    $link.WindowStyle = 7
    $link.Save()
}

# Edit the registry value directly, so that %VARIABLES% in PATH are not expanded for good.
$key = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Environment', $true)
$path = [string]$key.GetValue('Path', '', 'DoNotExpandEnvironmentNames')
$entries = @($path -split ';' | Where-Object { $_ })
if (-not ($entries | Where-Object { $_.TrimEnd('\') -eq $target })) {
    $kind = [Microsoft.Win32.RegistryValueKind]::ExpandString
    if ($path) { $kind = $key.GetValueKind('Path') }
    $key.SetValue('Path', (($entries + $target) -join ';'), $kind)
    # Deleting a variable that does not exist still tells running programs to reload.
    [Environment]::SetEnvironmentVariable('MODCURSOR_PATH_CHANGED', $null, 'User')
}
$key.Close()

Write-Host "Installed to $target"
Write-Host 'Start "modcursor" from the Start menu, or open a new terminal and run: modcursor'
Write-Host 'Terminal reactions: modcursor hooks install'
Write-Host 'Start at login:     modcursor autostart enable'
