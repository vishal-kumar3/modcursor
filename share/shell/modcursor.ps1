# Opt-in modcursor hook for Windows PowerShell 5.1 and PowerShell 7. Dot-source from $PROFILE.
# Preserves an existing CommandNotFoundAction and prompt function.
# Keep this file ASCII: 5.1 reads files without a BOM in the ANSI code page.

if (-not (Test-Path -LiteralPath 'variable:global:__modcursorExe')) {
    $global:__modcursorExe = $null
    # Resolved before hooking, so that looking for modcursor never reaches the handler below.
    foreach ($candidate in @(Get-Command -Name 'modcursor.exe' -CommandType Application -ErrorAction Ignore)) {
        $global:__modcursorExe = $candidate.Path
        break
    }
    if (-not $global:__modcursorExe) {
        $candidate = "$env:LOCALAPPDATA\Programs\modcursor\modcursor.exe"
        if (Test-Path -LiteralPath $candidate) { $global:__modcursorExe = $candidate }
    }
}

if ($global:__modcursorExe -and -not (Test-Path -LiteralPath 'variable:global:__modcursorHooked')) {
    $global:__modcursorHooked = $true
    $global:__modcursorMissing = -1
    $global:__modcursorHistory = 0
    foreach ($entry in @(Get-History -Count 1)) { $global:__modcursorHistory = $entry.Id }

    # Starts and does not wait. The hidden console keeps "not running" off the terminal.
    function global:__modcursorReact([string] $Reaction) {
        try {
            $info = New-Object System.Diagnostics.ProcessStartInfo
            $info.FileName = $global:__modcursorExe
            $info.Arguments = "react $Reaction"
            $info.UseShellExecute = $false
            $info.CreateNoWindow = $true
            $process = [System.Diagnostics.Process]::Start($info)
            if ($process) { $process.Dispose() }
        } catch {
            # A reaction is never worth an error in the user's shell.
        }
    }

    $global:__modcursorPreviousNotFound = $ExecutionContext.InvokeCommand.CommandNotFoundAction
    $ExecutionContext.InvokeCommand.CommandNotFoundAction = {
        param($Name, $Lookup)
        # Only commands typed at the prompt. One command line can raise this twice
        # (PowerShell also tries "get-<name>"), so react once per history entry.
        if ($Lookup.CommandOrigin -eq 'Runspace') {
            $id = 0
            foreach ($entry in @(Get-History -Count 1)) { $id = $entry.Id }
            if ($global:__modcursorMissing -ne $id) {
                $global:__modcursorMissing = $id
                __modcursorReact 'command-not-found'
            }
        }
        if ($global:__modcursorPreviousNotFound) {
            $global:__modcursorPreviousNotFound.Invoke($Name, $Lookup)
        }
    }

    $global:__modcursorPrompt = $function:prompt

    # Report commands that fail; MODCURSOR_HOOK_EXIT=0 turns this off.
    function global:prompt {
        $succeeded = $?
        foreach ($entry in @(Get-History -Count 1)) {
            # The same id as last time means an empty Enter.
            if ($entry.Id -ne $global:__modcursorHistory) {
                # A command that was not found has already been reported.
                if (-not $succeeded -and $global:__modcursorMissing -ne $global:__modcursorHistory -and
                    $entry.ExecutionStatus -ne 'Stopped' -and $env:MODCURSOR_HOOK_EXIT -ne '0') {
                    # Cmdlets have no exit code.
                    $code = Get-Variable -Name LASTEXITCODE -Scope Global -ValueOnly -ErrorAction Ignore
                    if (-not $code) { $code = 1 }
                    __modcursorReact "nonzero-exit $code"
                }
                $global:__modcursorHistory = $entry.Id
                $global:__modcursorMissing = -1
            }
        }
        # Give the wrapped prompt the same $? that this one saw.
        if (-not $succeeded) { Write-Error 'modcursor' -ErrorAction Ignore }
        & $global:__modcursorPrompt
    }
}
