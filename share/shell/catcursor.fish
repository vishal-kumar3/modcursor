# Opt-in catcursor hook for fish. Source from ~/.config/fish/config.fish

if not set -q CATCURSOR_FISH_HOOKED
    set -g CATCURSOR_FISH_HOOKED 1

    if functions -q fish_command_not_found
        functions -c fish_command_not_found __catcursor_prev_cnf
    end

    function fish_command_not_found
        if command -q catcursor
            command catcursor react command-not-found >/dev/null 2>&1 &
            disown $last_pid 2>/dev/null
        end
        if functions -q __catcursor_prev_cnf
            __catcursor_prev_cnf $argv
        else
            __fish_default_command_not_found_handler $argv
        end
    end

    # Report commands that fail; CATCURSOR_HOOK_EXIT=0 turns this off.
    function __catcursor_on_exit --on-event fish_postexec
        set -l code $status
        if test $code -ne 0; and test "$CATCURSOR_HOOK_EXIT" != 0; and command -q catcursor
            command catcursor react nonzero-exit $code >/dev/null 2>&1 &
            # Otherwise `exit` can warn about still-active jobs.
            disown $last_pid 2>/dev/null
        end
    end
end
