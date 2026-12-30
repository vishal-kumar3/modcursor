# Opt-in catcursor hook for Windows PowerShell 5.1 and PowerShell 7. Dot-source from $PROFILE.
# Preserves an existing CommandNotFoundAction and prompt function.
# Keep this file ASCII: 5.1 reads files without a BOM in the ANSI code page.

if (-not (Test-Path -LiteralPath 'variable:global:__catcursorExe')) {
    $global:__catcursorExe = $null
    # Resolved before hooking, so that looking for catcursor never reaches the handler below.
    foreach ($candidate in @(Get-Command -Name 'catcursor.exe' -CommandType Application -ErrorAction Ignore)) {
        $global:__catcursorExe = $candidate.Path
        break
    }
    if (-not $global:__catcursorExe) {
        $candidate = "$env:LOCALAPPDATA\Programs\catcursor\catcursor.exe"
        if (Test-Path -LiteralPath $candidate) { $global:__catcursorExe = $candidate }
    }
}

if ($global:__catcursorExe -and -not (Test-Path -LiteralPath 'variable:global:__catcursorHooked')) {
    $global:__catcursorHooked = $true
    $global:__catcursorMissing = -1
    $global:__catcursorHistory = 0
    foreach ($entry in @(Get-History -Count 1)) { $global:__catcursorHistory = $entry.Id }

    # Starts and does not wait. The hidden console keeps "not running" off the terminal.
    function global:__catcursorReact([string] $Reaction) {
        try {
            $info = New-Object System.Diagnostics.ProcessStartInfo
            $info.FileName = $global:__catcursorExe
            $info.Arguments = "react $Reaction"
            $info.UseShellExecute = $false
            $info.CreateNoWindow = $true
            $process = [System.Diagnostics.Process]::Start($info)
            if ($process) { $process.Dispose() }
        } catch {
            # A reaction is never worth an error in the user's shell.
        }
    }

    $global:__catcursorPreviousNotFound = $ExecutionContext.InvokeCommand.CommandNotFoundAction
    $ExecutionContext.InvokeCommand.CommandNotFoundAction = {
        param($Name, $Lookup)
        # Only commands typed at the prompt. One command line can raise this twice
        # (PowerShell also tries "get-<name>"), so react once per history entry.
        if ($Lookup.CommandOrigin -eq 'Runspace') {
            $id = 0
            foreach ($entry in @(Get-History -Count 1)) { $id = $entry.Id }
            if ($global:__catcursorMissing -ne $id) {
                $global:__catcursorMissing = $id
                __catcursorReact 'command-not-found'
            }
        }
        if ($global:__catcursorPreviousNotFound) {
            $global:__catcursorPreviousNotFound.Invoke($Name, $Lookup)
        }
    }

    $global:__catcursorPrompt = $function:prompt

    # Report commands that fail; CATCURSOR_HOOK_EXIT=0 turns this off.
    function global:prompt {
        $succeeded = $?
        foreach ($entry in @(Get-History -Count 1)) {
            # The same id as last time means an empty Enter.
            if ($entry.Id -ne $global:__catcursorHistory) {
                # A command that was not found has already been reported.
                if (-not $succeeded -and $global:__catcursorMissing -ne $global:__catcursorHistory -and
                    $entry.ExecutionStatus -ne 'Stopped' -and $env:CATCURSOR_HOOK_EXIT -ne '0') {
                    # Cmdlets have no exit code.
                    $code = Get-Variable -Name LASTEXITCODE -Scope Global -ValueOnly -ErrorAction Ignore
                    if (-not $code) { $code = 1 }
                    __catcursorReact "nonzero-exit $code"
                }
                $global:__catcursorHistory = $entry.Id
                $global:__catcursorMissing = -1
            }
        }
        # Give the wrapped prompt the same $? that this one saw.
        if (-not $succeeded) { Write-Error 'catcursor' -ErrorAction Ignore }
        & $global:__catcursorPrompt
    }
}
