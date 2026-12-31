# Remove the per-user install. The config file and your own models in %APPDATA%\modcursor stay.
# Keep this file ASCII: 5.1 reads files without a BOM in the ANSI code page.
$ErrorActionPreference = 'Stop'

$target = Join-Path $env:LOCALAPPDATA 'Programs\modcursor'
$data = Join-Path $env:LOCALAPPDATA 'modcursor'
$exe = Join-Path $target 'modcursor.exe'

# Ask a running copy to quit first, so that it restores the system pointer itself.
if (Test-Path -LiteralPath $exe) {
    # 5.1 turns redirected native stderr ("not running") into a terminating error under Stop.
    $ErrorActionPreference = 'Continue'
    & $exe quit 2>&1 | Out-Null
    $ErrorActionPreference = 'Stop'
}
$mine = { Get-Process -Name $args[0] -ErrorAction SilentlyContinue | Where-Object { $_.Path -and $_.Path.StartsWith("$target\", [StringComparison]::OrdinalIgnoreCase) } }
for ($i = 0; $i -lt 20 -and (& $mine 'modcursor'); $i++) { Start-Sleep -Milliseconds 250 }
# The settings window, or an overlay that did not answer. The guard restores the pointer.
& $mine 'modcursor' | Stop-Process -Force
for ($i = 0; $i -lt 20 -and (& $mine 'modcursor-guard'); $i++) { Start-Sleep -Milliseconds 250 }
if (& $mine 'modcursor-guard') {
    throw 'modcursor-guard.exe is still running. Wait a moment and run uninstall.ps1 again.'
}

$run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
if ((Get-Item -LiteralPath $run).GetValueNames() -contains 'modcursor') {
    Remove-ItemProperty -LiteralPath $run -Name 'modcursor'
}

$menu = [Environment]::GetFolderPath('Programs')
foreach ($name in 'modcursor', 'modcursor settings') {
    $link = Join-Path $menu "$name.lnk"
    if (Test-Path -LiteralPath $link) { Remove-Item -LiteralPath $link -Force }
}

$key = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Environment', $true)
$path = [string]$key.GetValue('Path', '', 'DoNotExpandEnvironmentNames')
$entries = @($path -split ';' | Where-Object { $_ })
$kept = @($entries | Where-Object { $_.TrimEnd('\') -ne $target })
if ($kept.Count -ne $entries.Count) {
    $key.SetValue('Path', ($kept -join ';'), $key.GetValueKind('Path'))
    [Environment]::SetEnvironmentVariable('MODCURSOR_PATH_CHANGED', $null, 'User')
}
$key.Close()

# The profile line written by "hooks install" tests for the hook, so it may stay.
# A running folder cannot be removed.
Set-Location -LiteralPath $env:LOCALAPPDATA
foreach ($folder in $target, $data) {
    if (Test-Path -LiteralPath $folder) { Remove-Item -LiteralPath $folder -Recurse -Force }
}

Write-Host 'modcursor is removed. Your settings are still in' (Join-Path $env:APPDATA 'modcursor')
