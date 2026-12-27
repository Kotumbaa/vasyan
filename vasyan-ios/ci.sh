#!/bin/bash
# Run from any directory on a Mac with Xcode 26.1 or later.
set -euo pipefail
cd "$(dirname "$0")"
work=$(mktemp -d /tmp/vasyan-ci.XXXXXX)
trap 'rm -rf "$work"' EXIT

function run_suite {
    local suite=$1
    shift
    echo "Running $suite"
    xcrun swiftc -swift-version 5 -module-cache-path "$work/modules" "$@" "Tests/$suite.swift" -o "$work/$suite"
    "$work/$suite"
}

xcodebuild -version
run_suite WorkerTests Sources/{Worker,Bandcamp,LibraryAPI,Discovery,CatalogSearch,SoundCloudAlbums,Audiomack,PlaybackQueue}.swift
run_suite AudioTests Sources/{Worker,Bandcamp,Sound,AudioCache}.swift
run_suite LoudnessTests -O Sources/Loudness.swift

# Isolate the build from local signing settings, user schemes and previous products.
mkdir "$work/Vasyan.xcodeproj" "$work/Payload"
cp Vasyan.xcodeproj/project.pbxproj "$work/Vasyan.xcodeproj/"
cp -R Sources Assets.xcassets Info.plist "$work/"
xcodebuild -quiet -project "$work/Vasyan.xcodeproj" -scheme Vasyan -configuration Release \
    -destination 'generic/platform=iOS' -derivedDataPath "$work/Derived" \
    CODE_SIGNING_ALLOWED=NO CODE_SIGNING_REQUIRED=NO CODE_SIGN_IDENTITY= DEVELOPMENT_TEAM= \
    DEBUG_INFORMATION_FORMAT=dwarf GCC_GENERATE_DEBUGGING_SYMBOLS=NO build

app="$work/Derived/Build/Products/Release-iphoneos/Vasyan.app"
plist="$app/Info.plist"
version=$(/usr/libexec/PlistBuddy -c 'Print CFBundleShortVersionString' "$plist")
build=$(/usr/libexec/PlistBuddy -c 'Print CFBundleVersion' "$plist")
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ && "$build" =~ ^[0-9]+$ ]] || exit 1
if [[ ${GITHUB_REF_TYPE:-} == tag && ${GITHUB_REF_NAME:-} != "ios-v$version" ]]; then
    echo "Expected tag ios-v$version for this build" >&2
    exit 1
fi

[[ "$(/usr/libexec/PlistBuddy -c 'Print CFBundleIdentifier' "$plist")" == dev.vasyan.ios.localplayer ]]
[[ "$(/usr/libexec/PlistBuddy -c 'Print CFBundleSupportedPlatforms:0' "$plist")" == iPhoneOS ]]
[[ -x "$app/Vasyan" ]]
xcrun lipo "$app/Vasyan" -verify_arch arm64
if codesign -d "$app" 2>/dev/null || [[ -n $(find "$app" \( -name _CodeSignature -o -name '*.mobileprovision' -o -name '*.p12' -o -name '*.pem' \) -print -quit) ]]; then
    echo 'Refusing to distribute a signed app or signing material' >&2
    exit 1
fi

ipa="Vasyan-$version-unsigned.ipa"
ditto "$app" "$work/Payload/Vasyan.app"
(
    cd "$work"
    zip -qry "$ipa" Payload
    unzip -tq "$ipa"
    shasum -a 256 "$ipa" > "$ipa.sha256"
)
mkdir -p build/unsigned
cp "$work/$ipa" "$work/$ipa.sha256" build/unsigned/
echo "Vasyan $version ($build) — build/unsigned/$ipa"
