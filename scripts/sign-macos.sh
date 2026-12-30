#!/usr/bin/env bash
# Runs a Tauri build for macOS and has it signed and notarized by Apple, if the credentials are there.
#
#   scripts/sign-macos.sh <folder of the DMG> <build command...>
#
# Credentials, on GitHub from the secrets of the same names:
#   APPLE_CERTIFICATE           "Developer ID Application" certificate with its key (.p12), as base64
#   APPLE_CERTIFICATE_PASSWORD  password of the .p12 file
#   APPLE_API_ISSUER            issuer ID of the App Store Connect API key
#   APPLE_API_KEY               ID of that key
#   APPLE_API_KEY_CONTENT       content of its .p8 file
#
# Without any of them the build is only signed ad hoc (tauri.conf.json). With some of them it fails,
# because Tauri would skip the notarization with no more than a warning.
#
# The maintainer's Tauri projects share this file. Keep it identical in all of them.
set -euo pipefail

folder=$1
shift

names=(APPLE_CERTIFICATE APPLE_CERTIFICATE_PASSWORD APPLE_API_ISSUER APPLE_API_KEY APPLE_API_KEY_CONTENT)
missing=()
for name in "${names[@]}"; do
  [[ -n "${!name:-}" ]] || missing+=("$name")
done

if (( ${#missing[@]} == ${#names[@]} )); then
  # An unset secret arrives as an empty value, which Tauri would try to use.
  unset "${names[@]}"
  echo "::warning::No Apple credentials: this macOS build is neither signed nor notarized."
  exec "$@"
fi
if (( ${#missing[@]} )); then
  echo "::error::Missing Apple credentials: ${missing[*]}"
  exit 1
fi

private=$(mktemp -d)
mount="$private/dmg"
cleanup() {
  hdiutil detach "$mount" -quiet 2>/dev/null || true
  rm -rf "$private"
}
trap cleanup EXIT

export APPLE_API_KEY_PATH="$private/key.p8"
(umask 077 && printf '%s\n' "$APPLE_API_KEY_CONTENT" > "$APPLE_API_KEY_PATH")
unset APPLE_API_KEY_CONTENT
# Replaces the "-" (ad hoc) in tauri.conf.json. Tauri compares it with the certificate.
export APPLE_SIGNING_IDENTITY="Developer ID Application"

"$@"

# Check what users will download, not what the build says.
shopt -s nullglob
images=("$folder"/*.dmg)
(( ${#images[@]} == 1 )) || { echo "::error::Expected one DMG in $folder, found ${#images[@]}"; exit 1; }
codesign --verify --verbose=2 "${images[0]}"
mkdir "$mount"
# A DMG with a license asks for consent, and without an answer hdiutil gives up. No pipe from `yes`:
# pipefail would take its end for a failure.
if ! PAGER=cat hdiutil attach "${images[0]}" -nobrowse -readonly -mountpoint "$mount" \
  < <(yes 2> /dev/null) > "$private/attach.log" 2>&1; then
  tail -n 5 "$private/attach.log"
  echo "::error::Could not open ${images[0]}"
  exit 1
fi
apps=("$mount"/*.app)
(( ${#apps[@]} == 1 )) || { echo "::error::Expected one app in the DMG, found ${#apps[@]}"; exit 1; }
codesign --verify --deep --strict --verbose=2 "${apps[0]}"
xcrun stapler validate "${apps[0]}"
spctl --assess --type execute --verbose=2 "${apps[0]}"
