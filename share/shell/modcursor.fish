# Opt-in modcursor hook for fish. Source from ~/.config/fish/config.fish

if not set -q MODCURSOR_FISH_HOOKED
    set -g MODCURSOR_FISH_HOOKED 1

    if functions -q fish_command_not_found
        functions -c fish_command_not_found __modcursor_prev_cnf
    end

    function fish_command_not_found
        if command -q modcursor
            command modcursor react command-not-found >/dev/null 2>&1 &
            disown $last_pid 2>/dev/null
        end
        if functions -q __modcursor_prev_cnf
            __modcursor_prev_cnf $argv
        else
            __fish_default_command_not_found_handler $argv
        end
    end

    # Report commands that fail; MODCURSOR_HOOK_EXIT=0 turns this off.
    function __modcursor_on_exit --on-event fish_postexec
        set -l code $status
        if test $code -ne 0; and test "$MODCURSOR_HOOK_EXIT" != 0; and command -q modcursor
            command modcursor react nonzero-exit $code >/dev/null 2>&1 &
            # Otherwise `exit` can warn about still-active jobs.
            disown $last_pid 2>/dev/null
        end
    end
end
