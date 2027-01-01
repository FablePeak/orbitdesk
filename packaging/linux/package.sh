# What Orbitdesk's package scripts share (`cargo xtask deb` and `rpm` put it at
# the top of each). The services `orbitdesk service install` sets up are no
# files of the package, so the package looks after them itself: the system's
# unit and every user's. Only what runs the package's own program is touched: a
# service installed from an AppImage or another copy is left alone.

PROGRAM=/usr/bin/orbitdesk
SYSTEM_UNITS=/etc/systemd/system
PROC=/proc
RUN=/run
UNIT=orbitdesk.service
# The line of a unit that runs the package's program.
RUNS_IT="^ExecStart=\"?$PROGRAM\"?( |\$)"

has_systemd() { [ -d "$RUN/systemd/system" ]; }

# A line of /etc/passwd for every account, also for those who are logged in
# from a directory that getent doesn't list.
accounts() {
    {
        getent passwd
        for d in "$RUN"/user/[0-9]*; do
            [ -d "$d" ] && getent passwd "${d##*/}"
        done
    } 2>/dev/null | sort -u
}

# as_user <name> <uid> <command...>: as that account, so that nothing it has
# put in its home folder can make root do something else.
as_user() {
    name=$1 uid=$2
    shift 2
    runuser -u "$name" -- env -u DBUS_SESSION_BUS_ADDRESS XDG_RUNTIME_DIR="$RUN/user/$uid" "$@" </dev/null 2>/dev/null
}

# The processes running the package's program, also a replaced or removed one.
running() {
    for p in "$PROC"/[0-9]*; do
        case $(readlink "$p/exe" 2>/dev/null) in
            "$PROGRAM" | "$PROGRAM (deleted)") echo "${p##*/}" ;;
        esac
    done
}

# Asks them to end, and ends those that haven't after ten seconds. Asked, the
# program's watcher still puts back what a session had changed.
end_program() {
    pids=$(running)
    [ "$pids" ] || return 0
    kill $pids 2>/dev/null
    tries=0
    while [ "$(running)" ] && [ "$tries" -lt 10 ]; do
        sleep 1
        tries=$((tries + 1))
    done
    pids=$(running)
    [ "$pids" ] && kill -9 $pids 2>/dev/null
    return 0
}

# The package is being removed: stop and disable the services, take their unit
# files away (they are useless without the program), and end the program.
# Settings stay.
remove_now() {
    if grep -Eqs "$RUNS_IT" "$SYSTEM_UNITS/$UNIT"; then
        has_systemd && systemctl disable --now "$UNIT" >/dev/null 2>&1
        rm -f "$SYSTEM_UNITS/$UNIT" "$SYSTEM_UNITS"/*.wants/"$UNIT"
        has_systemd && systemctl daemon-reload >/dev/null 2>&1
    fi
    accounts | while IFS=: read -r name _ uid _ _ home _; do
        units="$home/.config/systemd/user"
        as_user "$name" "$uid" grep -Eqs "$RUNS_IT" "$units/$UNIT" || continue
        logged_in=
        [ -d "$RUN/user/$uid" ] && logged_in=yes
        [ "$logged_in" ] && as_user "$name" "$uid" systemctl --user disable --now "$UNIT" >/dev/null
        as_user "$name" "$uid" rm -f "$units/$UNIT" "$units/default.target.wants/$UNIT"
        [ "$logged_in" ] && as_user "$name" "$uid" systemctl --user daemon-reload >/dev/null
    done
    end_program
}

# The package was upgraded: a running service starts the new program.
restart_now() {
    has_systemd || return 0
    if grep -Eqs "$RUNS_IT" "$SYSTEM_UNITS/$UNIT"; then
        systemctl daemon-reload >/dev/null 2>&1
        systemctl try-restart "$UNIT" >/dev/null 2>&1
    fi
    accounts | while IFS=: read -r name _ uid _ _ home _; do
        [ -d "$RUN/user/$uid" ] || continue
        as_user "$name" "$uid" grep -Eqs "$RUNS_IT" "$home/.config/systemd/user/$UNIT" || continue
        as_user "$name" "$uid" systemctl --user try-restart "$UNIT" >/dev/null
    done
}

# The package is being purged (Debian): everyone's settings go too, but for
# an account whose service, left above, runs another copy of the program.
purge_now() {
    remove_now
    other=$(sed -n 's/^User=//p' "$SYSTEM_UNITS/$UNIT" 2>/dev/null)
    accounts | while IFS=: read -r name _ uid _ _ home _; do
        [ "$name" = "$other" ] && continue
        as_user "$name" "$uid" test -e "$home/.config/systemd/user/$UNIT" && continue
        as_user "$name" "$uid" rm -rf -- "$home/.config/orbitdesk"
    done
}

parent_of() {
    while read -r key value _; do
        [ "$key" = PPid: ] && echo "$value"
    done 2>/dev/null <"$PROC/$1/status"
}

# Whether this runs inside one of the program's own sessions (a package handled
# from a remote terminal): ending the program now would end the package manager
# half way through. Then it prints the package manager's process id.
inside() {
    p=$$
    manager=$$
    while [ "${p:-0}" -gt 1 ]; do
        case $(readlink "$PROC/$p/exe" 2>/dev/null) in
            "$PROGRAM" | "$PROGRAM (deleted)")
                echo "$manager"
                return
                ;;
        esac
        case $(cat "$PROC/$p/comm" 2>/dev/null) in
            apt | apt-get | aptitude | dpkg | dnf | dnf5 | yum | rpm | zypper) manager=$p ;;
        esac
        p=$(parent_of "$p")
    done
}

# when_safe <function>: at once, or, from inside a session, when the package
# manager is done, from a unit of its own that outlives the service.
when_safe() {
    manager=$(inside)
    if [ -z "$manager" ]; then
        "$1"
    elif has_systemd && cp "$0" "$RUN/orbitdesk-package-$$.sh" &&
        systemd-run --no-block --collect --quiet /bin/sh "$RUN/orbitdesk-package-$$.sh" later "$manager" "$1"; then
        echo "Orbitdesk: this runs inside one of its sessions, which ends once the package manager is done."
    else
        echo "Orbitdesk: this runs inside one of its sessions; restart the computer when it is done."
    fi
}

if [ "${1:-}" = later ]; then
    while [ -d "$PROC/$2" ]; do sleep 1; done
    "$3"
    rm -f "$0"
    exit 0
fi
