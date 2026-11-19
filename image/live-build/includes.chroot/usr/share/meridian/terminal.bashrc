# Meridian Terminal (Milestone 10). Started by meridian-terminal.
# The person's own settings first, as in any terminal.
[ -f /etc/bash.bashrc ] && . /etc/bash.bashrc
[ -f ~/.bashrc ] && . ~/.bashrc

# On organization computers every command is recorded in the audit log
# (blueprint 7.4), when Enter is pressed. Every command counts, also ones
# starting with a space or repeated.
if grep -q '^purpose *= *"organization"' /etc/meridian/purpose.toml 2>/dev/null; then
    HISTCONTROL=
    HISTIGNORE=
    __meridian_last=
    __meridian_record() {
        local line number command
        line=$(HISTTIMEFORMAT= builtin history 1)
        number=${line%%[!0-9 ]*}
        number=${number// /}
        [ -z "$number" ] || [ "$number" = "$__meridian_last" ] && return
        __meridian_last=$number
        command=${line#*[0-9]  }
        meridianctl record-command "$command" >/dev/null 2>&1 &
        disown 2>/dev/null
    }
    PROMPT_COMMAND="__meridian_record${PROMPT_COMMAND:+; $PROMPT_COMMAND}"
fi
