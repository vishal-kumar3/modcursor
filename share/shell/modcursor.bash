# Opt-in modcursor hook for bash. Source from ~/.bashrc
# Preserves an existing command_not_found_handle (Ubuntu/Debian command-not-found).

if [[ -z "${MODCURSOR_BASH_HOOKED:-}" ]]; then
  MODCURSOR_BASH_HOOKED=1

  if declare -F command_not_found_handle >/dev/null 2>&1; then
    eval "$(declare -f command_not_found_handle | sed '1s/^command_not_found_handle/__modcursor_prev_cnf/')"
  fi

  command_not_found_handle() {
    if command -v modcursor >/dev/null 2>&1; then
      (command modcursor react command-not-found >/dev/null 2>&1 &)
    fi
    if declare -F __modcursor_prev_cnf >/dev/null 2>&1; then
      __modcursor_prev_cnf "$@"
    else
      printf '%s: %s: command not found\n' "${0##*/}" "$1" >&2
      return 127
    fi
  }

  # Report commands that fail; MODCURSOR_HOOK_EXIT=0 turns this off.
  __modcursor_prompt() {
    local status=$?
    if (( ${MODCURSOR_RAN:-0} && status != 0 )) && [[ "${MODCURSOR_HOOK_EXIT:-1}" != "0" ]] &&
      command -v modcursor >/dev/null 2>&1; then
      # The subshell keeps job control messages off the terminal.
      (command modcursor react nonzero-exit "$status" >/dev/null 2>&1 &)
    fi
    MODCURSOR_RAN=0
    return $status
  }
  PROMPT_COMMAND="__modcursor_prompt${PROMPT_COMMAND:+; $PROMPT_COMMAND}"
  # PS0 is expanded only when a command is about to run, so an empty Enter does not repeat.
  MODCURSOR_PS0=x
  PS0='${MODCURSOR_PS0:((MODCURSOR_RAN=1,0)):0}'"${PS0:-}"
fi
