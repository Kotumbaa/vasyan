# Embedded helper. All three paths are local, on the same filesystem.
set -eu
PATH=/usr/bin:/bin
app=$1
work=$2
parent=$3
next="$work/vasyan.app"
old="$work/previous.app"
[[ -d "$app" && -x "$next/Contents/MacOS/vasyan" && "$work" == "${app%/*}"/.vasyan-update-* ]]
identity=$(stat -f '%d:%i' "$app")
touch "$work/ready"
for ((i=0;i<300;i++)); do
    kill -0 "$parent" 2>/dev/null || break
    sleep 0.1
done
if kill -0 "$parent" 2>/dev/null || [[ $(stat -f '%d:%i' "$app") != "$identity" ]]; then
    exit 1
fi
mv "$app" "$old"
restore() {
    mv "$old" "$app" || exit 1
    VASYAN_RESTORED=1 "$app/Contents/MacOS/vasyan" &
    exit 1
}
mv "$next" "$app" || restore
VASYAN_UPDATE_START=1 "$app/Contents/MacOS/vasyan" >"$work/startup" &
pid=$!
for ((i=0;i<300;i++)); do
    if ! kill -0 "$pid" 2>/dev/null; then
        mv "$app" "$next"
        restore
    fi
    if grep -qx 'vasyan-window-ready' "$work/startup"; then
        rm -rf "$old"
        rm -f "$work/startup" "$work/ready"
        rmdir "$work"
        exit 0
    fi
    sleep 0.1
done
# Never kill a slow launch or discard the backup without an acknowledgement.
exit 1
