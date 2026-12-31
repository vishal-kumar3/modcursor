# Opt-in modcursor hook for zsh. Source from ~/.zshrc
# Preserves an existing command_not_found_handler.

if [[ -z "${MODCURSOR_ZSH_HOOKED:-}" ]]; then
  MODCURSOR_ZSH_HOOKED=1

  if (( $+functions[command_not_found_handler] )); then
    functions[__modcursor_prev_cnf]=$functions[command_not_found_handler]
  fi

  command_not_found_handler() {
    if command -v modcursor >/dev/null 2>&1; then
      command modcursor react command-not-found >/dev/null 2>&1 &!
    fi
    if (( $+functions[__modcursor_prev_cnf] )); then
      __modcursor_prev_cnf "$@"
    else
      print -u2 -- "zsh: command not found: $1"
      return 127
    fi
  }

  # Report commands that fail; MODCURSOR_HOOK_EXIT=0 turns this off.
  __modcursor_preexec() {
    __modcursor_ran=1
  }
  __modcursor_precmd() {
    # `status` is read-only in zsh.
    local exit_status=$?
    if (( ${__modcursor_ran:-0} && exit_status != 0 )) && [[ "${MODCURSOR_HOOK_EXIT:-1}" != "0" ]] &&
      (( $+commands[modcursor] )); then
      command modcursor react nonzero-exit $exit_status >/dev/null 2>&1 &!
    fi
    __modcursor_ran=0
    return $exit_status
  }
  preexec_functions+=(__modcursor_preexec)
  precmd_functions+=(__modcursor_precmd)
fi
