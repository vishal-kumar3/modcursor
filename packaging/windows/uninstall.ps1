# Remove the per-user install. The config file and your own models in %APPDATA%\catcursor stay.
# Keep this file ASCII: 5.1 reads files without a BOM in the ANSI code page.
$ErrorActionPreference = 'Stop'

$target = Join-Path $env:LOCALAPPDATA 'Programs\catcursor'
$data = Join-Path $env:LOCALAPPDATA 'catcursor'
$exe = Join-Path $target 'catcursor.exe'

# Ask a running copy to quit first, so that it restores the system pointer itself.
if (Test-Path -LiteralPath $exe) {
    # 5.1 turns redirected native stderr ("not running") into a terminating error under Stop.
    $ErrorActionPreference = 'Continue'
    & $exe quit 2>&1 | Out-Null
    $ErrorActionPreference = 'Stop'
}
$mine = { Get-Process -Name $args[0] -ErrorAction SilentlyContinue | Where-Object { $_.Path -and $_.Path.StartsWith("$target\", [StringComparison]::OrdinalIgnoreCase) } }
for ($i = 0; $i -lt 20 -and (& $mine 'catcursor'); $i++) { Start-Sleep -Milliseconds 250 }
# The settings window, or an overlay that did not answer. The guard restores the pointer.
& $mine 'catcursor' | Stop-Process -Force
for ($i = 0; $i -lt 20 -and (& $mine 'catcursor-guard'); $i++) { Start-Sleep -Milliseconds 250 }
if (& $mine 'catcursor-guard') {
    throw 'catcursor-guard.exe is still running. Wait a moment and run uninstall.ps1 again.'
}

$run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
if ((Get-Item -LiteralPath $run).GetValueNames() -contains 'catcursor') {
    Remove-ItemProperty -LiteralPath $run -Name 'catcursor'
}

$menu = [Environment]::GetFolderPath('Programs')
foreach ($name in 'catcursor', 'catcursor settings') {
    $link = Join-Path $menu "$name.lnk"
    if (Test-Path -LiteralPath $link) { Remove-Item -LiteralPath $link -Force }
}

$key = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Environment', $true)
$path = [string]$key.GetValue('Path', '', 'DoNotExpandEnvironmentNames')
$entries = @($path -split ';' | Where-Object { $_ })
$kept = @($entries | Where-Object { $_.TrimEnd('\') -ne $target })
if ($kept.Count -ne $entries.Count) {
    $key.SetValue('Path', ($kept -join ';'), $key.GetValueKind('Path'))
    [Environment]::SetEnvironmentVariable('CATCURSOR_PATH_CHANGED', $null, 'User')
}
$key.Close()

# The profile line written by "hooks install" tests for the hook, so it may stay.
# A running folder cannot be removed.
Set-Location -LiteralPath $env:LOCALAPPDATA
foreach ($folder in $target, $data) {
    if (Test-Path -LiteralPath $folder) { Remove-Item -LiteralPath $folder -Recurse -Force }
}

Write-Host 'catcursor is removed. Your settings are still in' (Join-Path $env:APPDATA 'catcursor')
