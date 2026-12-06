# Meridian Terminal (Milestone 10). Started by meridian-terminal.

# On organization computers every command is recorded in the audit log
# (blueprint 7.4). D72: it is recorded *before* it runs, and the recording
# can't be changed or switched off in the session: trying is itself
# recorded (the command that tries runs after it was recorded). Every
# command counts, also ones starting with a space or repeated. Set up
# before the person's own settings, so those can't skip it.
if grep -q '^purpose *= *"organization"' /etc/meridian/purpose.toml 2>/dev/null; then
    HISTCONTROL=
    HISTIGNORE=
    __meridian_last=
    __meridian_send() {
        command meridianctl record-command "$1" >/dev/null 2>&1 &
        builtin disown 2>/dev/null
    }
    __meridian_record() {
        local line number command
        # History switched off: record the command itself.
        # ("prompt": called before the prompt, not for a command.)
        if [[ ! -o history ]]; then
            [ "$1" = prompt ] && return
            case $BASH_COMMAND in __meridian_*) return ;; esac
            __meridian_send "$BASH_COMMAND"
            return
        fi
        line=$(HISTTIMEFORMAT= builtin history 1)
        number=${line%%[!0-9 ]*}
        number=${number// /}
        [ -z "$number" ] || [ "$number" = "$__meridian_last" ] && return
        __meridian_last=$number
        command=${line#*[0-9]  }
        __meridian_send "$command"
    }
    readonly -f __meridian_send
    # Runs before every command; each typed line is recorded once.
    trap '__meridian_record' DEBUG
    readonly -f __meridian_record
fi

# The person's own settings, as in any terminal.
[ -f /etc/bash.bashrc ] && . /etc/bash.bashrc
[ -f ~/.bashrc ] && . ~/.bashrc

# After them: nothing is left out of the history (the usual settings leave
# out lines starting with a space, or keep no history at all), and that
# can't be changed. Before every prompt the recording step is switched back
# on (in case a command removed it), through a setting that can't be
# changed; the person's own prompt settings still run after it. If history
# is switched off, each command is recorded directly instead (see above).
if grep -q '^purpose *= *"organization"' /etc/meridian/purpose.toml 2>/dev/null; then
    HISTCONTROL=
    HISTIGNORE=
    [[ ${HISTSIZE-500} =~ ^[1-9][0-9]*$ ]] || HISTSIZE=500
    readonly HISTCONTROL HISTIGNORE HISTSIZE
    __meridian_again() {
        __meridian_record prompt
        trap '__meridian_record' DEBUG
    }
    readonly -f __meridian_again
    PROMPT_COMMAND="__meridian_again${PROMPT_COMMAND:+; $PROMPT_COMMAND}"
    readonly PROMPT_COMMAND
fi
