#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Desk contributors
# SPDX-License-Identifier: GPL-3.0-or-later

# Runs a command in a display of 1280 × 720, the smallest screen Desk is
# made for, with its own session and accessibility buses and the settings
# of a fresh install, as ci/ui-test.sh does for the UI tests. The clips
# of the manual (ci/manual/record.py) are recorded in it.

set -euo pipefail
cd "$(dirname "$0")/../.."

launcher=
for candidate in /usr/libexec/at-spi-bus-launcher /usr/lib/at-spi2-core/at-spi-bus-launcher; do
    [[ -x $candidate ]] && launcher=$candidate && break
done
if [[ -z $launcher ]]; then
    echo "The AT-SPI bus launcher is missing (at-spi2-core)" >&2
    exit 1
fi

export GDK_BACKEND=x11 GSK_RENDERER=cairo
export GTK_A11Y=atspi NO_AT_BRIDGE=0
export XCURSOR_THEME=Adwaita XCURSOR_SIZE=24 XCURSOR_PATH=/usr/share/icons
export XDG_CONFIG_HOME XDG_DATA_HOME XDG_CACHE_HOME
XDG_CONFIG_HOME=$(mktemp -d)
XDG_DATA_HOME=$(mktemp -d)
XDG_CACHE_HOME=$(mktemp -d)
trap 'rm -rf "$XDG_CONFIG_HOME" "$XDG_DATA_HOME" "$XDG_CACHE_HOME"' EXIT
mkdir -p "$XDG_CONFIG_HOME/gtk-4.0"
# GNOME's own font and the buttons of its windows, Close alone.
printf '[Settings]\ngtk-font-name=Adwaita Sans 11\ngtk-decoration-layout=appmenu:close\ngtk-cursor-blink=false\ngtk-cursor-theme-name=Adwaita\ngtk-cursor-theme-size=24\n' \
    > "$XDG_CONFIG_HOME/gtk-4.0/settings.ini"

# Without -noreset the server forgets the accented letters that a clip puts on
# the keyboard when its last client leaves, before the app starts.
xvfb-run --auto-servernum --server-args='-screen 0 1280x720x24 -noreset' \
    dbus-run-session -- bash -c "
        # The arrow of GNOME over the root window, which the windows
        # inherit where they set no pointer of their own.
        xsetroot -cursor_name left_ptr
        '$launcher' --launch-immediately &
        sleep 1
        exec \"\$@\"
    " bash "$@"
