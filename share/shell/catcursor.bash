# Opt-in catcursor hook for bash. Source from ~/.bashrc
# Preserves an existing command_not_found_handle (Ubuntu/Debian command-not-found).

if [[ -z "${CATCURSOR_BASH_HOOKED:-}" ]]; then
  CATCURSOR_BASH_HOOKED=1

  if declare -F command_not_found_handle >/dev/null 2>&1; then
    eval "$(declare -f command_not_found_handle | sed '1s/^command_not_found_handle/__catcursor_prev_cnf/')"
  fi

  command_not_found_handle() {
    if command -v catcursor >/dev/null 2>&1; then
      command catcursor react command-not-found >/dev/null 2>&1 &
    fi
    if declare -F __catcursor_prev_cnf >/dev/null 2>&1; then
      __catcursor_prev_cnf "$@"
    else
      printf '%s: %s: command not found\n' "${0##*/}" "$1" >&2
      return 127
    fi
  }

  if [[ "${CATCURSOR_HOOK_EXIT:-}" == "1" ]]; then
    __catcursor_prompt() {
      local status=$?
      if (( status != 0 )) && [[ -n "${CATCURSOR_LAST_CMD:-}" ]]; then
        command catcursor react nonzero-exit >/dev/null 2>&1 &
      fi
      CATCURSOR_LAST_CMD=
      return $status
    }
    PROMPT_COMMAND="__catcursor_prompt${PROMPT_COMMAND:+; $PROMPT_COMMAND}"
    trap 'CATCURSOR_LAST_CMD=$BASH_COMMAND' DEBUG
  fi
fi
