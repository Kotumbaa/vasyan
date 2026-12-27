#!/bin/bash
# Build the shared GPUI client as a locally signed, self-contained application.
set -euo pipefail
cd "$(dirname "$0")/.."
[[ "$(uname -s)" == Darwin ]] || { echo "Для сборки нужен macOS" >&2; exit 1; }
export MACOSX_DEPLOYMENT_TARGET="${MACOSX_DEPLOYMENT_TARGET:-13.0}"
case "$(rustc -vV | sed -n 's/^host: //p')" in
    aarch64-apple-darwin) arch=arm64 ;;
    x86_64-apple-darwin) arch=x86_64 ;;
    *) echo "Нужен Rust для macOS" >&2; exit 1 ;;
esac
version=$(sed -n 's/^version = "\(.*\)"/\1/p' crates/vasyan-gpui/Cargo.toml)
[[ -n "$version" ]]
cargo build --release -p vasyan-gpui

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
app="$work/vasyan.app"
contents="$app/Contents"
mkdir -p "$contents/MacOS" "$contents/Resources" "$work/AppIcon.iconset" dist
install -m 755 "${CARGO_TARGET_DIR:-target}/release/vasyan-gpui" "$contents/MacOS/vasyan"
lipo "$contents/MacOS/vasyan" -verify_arch "$arch"
for size in 16 32 128 256 512; do
    for scale in 1 2; do
        pixels=$((size * scale))
        suffix=""
        if [[ "$scale" == 2 ]]; then suffix="@2x"; fi
        sips -z "$pixels" "$pixels" assets/logo.png --out \
            "$work/AppIcon.iconset/icon_${size}x${size}${suffix}.png" >/dev/null
    done
done
iconutil -c icns "$work/AppIcon.iconset" -o "$contents/Resources/AppIcon.icns"
cat > "$contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
    <key>CFBundleName</key><string>vasyan</string>
    <key>CFBundleDisplayName</key><string>vasyan</string>
    <key>CFBundleIdentifier</key><string>app.vasyan.desktop</string>
    <key>CFBundleExecutable</key><string>vasyan</string>
    <key>CFBundleIconFile</key><string>AppIcon</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleShortVersionString</key><string>$version</string>
    <key>CFBundleVersion</key><string>$version</string>
    <key>CFBundleDevelopmentRegion</key><string>ru</string>
    <key>LSMinimumSystemVersion</key><string>$MACOSX_DEPLOYMENT_TARGET</string>
    <key>NSHighResolutionCapable</key><true/>
    <key>NSBonjourServices</key><array><string>_vasyan._tcp</string></array>
    <key>NSLocalNetworkUsageDescription</key><string>Для управления музыкой с телефона через LAN Connect в локальной сети.</string>
</dict></plist>
PLIST
plutil -lint "$contents/Info.plist"
codesign --force --sign - "$app"
codesign --verify --strict --deep "$app"
zip="Vasyan-$version-macos-$arch.zip"
ditto -c -k --keepParent "$app" "dist/$zip"
ditto -x -k "dist/$zip" "$work/check"
codesign --verify --strict --deep "$work/check/vasyan.app"
(cd dist && shasum -a 256 "$zip" > "$zip.sha256")
echo "Готово: dist/$zip"
