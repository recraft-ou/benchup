#!/usr/bin/env bash
# Run under xvfb-run. Use the packaged launcher without requiring FUSE.
set -euo pipefail

image=$(realpath "$1")
work=$(mktemp -d)
cleanup() {
    if [[ -n ${pid:-} ]]; then
        kill "$pid" 2>/dev/null || true
        wait "$pid" 2>/dev/null || true
    fi
    rm -rf -- "$work"
}
trap cleanup EXIT
cd "$work"
"$image" --appimage-extract >/dev/null
env -i PATH="$PATH" DISPLAY="$DISPLAY" XAUTHORITY="$XAUTHORITY" LANG=C \
    HOME="$work" XDG_RUNTIME_DIR="$work" ./squashfs-root/AppRun &
pid=$!

for _ in {1..30}; do
    sleep 1
    if ! kill -0 "$pid" 2>/dev/null; then
        echo "BenchUp exited before opening its X11 window." >&2
        exit 1
    fi
    if xdotool search --onlyvisible --all --pid "$pid" --name BenchUp >/dev/null; then
        # Give the renderer time to initialize before accepting the window.
        sleep 2
        # The runner has the same libraries installed. A successful launch
        # alone would miss a broken search path or an incomplete AppImage.
        for lib in libxkbcommon.so.0 libxkbcommon-x11.so.0 libxcb-xkb.so.1; do
            if ! grep -Fq "$work/squashfs-root/usr/bin/lib/$lib" "/proc/$pid/maps"; then
                echo "BenchUp did not load $lib from the AppImage." >&2
                exit 1
            fi
        done
        exit 0
    fi
done
echo "BenchUp did not open an X11 window within 30 seconds." >&2
exit 1
