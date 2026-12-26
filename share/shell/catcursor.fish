# Opt-in catcursor hook for fish. Source from ~/.config/fish/config.fish

if not set -q CATCURSOR_FISH_HOOKED
    set -g CATCURSOR_FISH_HOOKED 1

    if functions -q fish_command_not_found
        functions -c fish_command_not_found __catcursor_prev_cnf
    end

    function fish_command_not_found
        if command -q catcursor
            command catcursor react command-not-found >/dev/null 2>&1 &
        end
        if functions -q __catcursor_prev_cnf
            __catcursor_prev_cnf $argv
        else
            __fish_default_command_not_found_handler $argv
        end
    end

    if test "$CATCURSOR_HOOK_EXIT" = "1"
        function __catcursor_on_exit --on-event fish_postexec
            if test $status -ne 0
                command catcursor react nonzero-exit >/dev/null 2>&1 &
            end
        end
    end
end
