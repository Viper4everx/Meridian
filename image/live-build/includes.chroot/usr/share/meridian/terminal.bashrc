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
    __meridian_record() {
        local line number command
        line=$(HISTTIMEFORMAT= builtin history 1)
        number=${line%%[!0-9 ]*}
        number=${number// /}
        [ -z "$number" ] || [ "$number" = "$__meridian_last" ] && return
        __meridian_last=$number
        command=${line#*[0-9]  }
        command meridianctl record-command "$command" >/dev/null 2>&1 &
        builtin disown 2>/dev/null
    }
    # Runs before every command; each typed line is recorded once.
    trap '__meridian_record' DEBUG
    readonly -f __meridian_record
fi

# The person's own settings, as in any terminal.
[ -f /etc/bash.bashrc ] && . /etc/bash.bashrc
[ -f ~/.bashrc ] && . ~/.bashrc

# After them: nothing is left out of the history (the usual settings leave
# out lines starting with a space), and that can't be changed.
if grep -q '^purpose *= *"organization"' /etc/meridian/purpose.toml 2>/dev/null; then
    HISTCONTROL=
    HISTIGNORE=
    readonly HISTCONTROL HISTIGNORE
fi
