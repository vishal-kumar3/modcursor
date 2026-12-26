# Opt-in catcursor hook for zsh. Source from ~/.zshrc
# Preserves an existing command_not_found_handler.

if [[ -z "${CATCURSOR_ZSH_HOOKED:-}" ]]; then
  CATCURSOR_ZSH_HOOKED=1

  if (( $+functions[command_not_found_handler] )); then
    functions[__catcursor_prev_cnf]=$functions[command_not_found_handler]
  fi

  command_not_found_handler() {
    if command -v catcursor >/dev/null 2>&1; then
      command catcursor react command-not-found >/dev/null 2>&1 &!
    fi
    if (( $+functions[__catcursor_prev_cnf] )); then
      __catcursor_prev_cnf "$@"
    else
      print -u2 -- "zsh: command not found: $1"
      return 127
    fi
  }

  if [[ "${CATCURSOR_HOOK_EXIT:-}" == "1" ]]; then
    __catcursor_precmd() {
      # `status` is read-only in zsh.
      local exit_status=$?
      if (( exit_status != 0 )); then
        command catcursor react nonzero-exit >/dev/null 2>&1 &!
      fi
      return $exit_status
    }
    precmd_functions+=(__catcursor_precmd)
  fi
fi
