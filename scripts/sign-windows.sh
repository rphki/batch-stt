#!/usr/bin/env bash
# Signs the Windows installer of a release on the maintainer's Mac, with the certificate "Open Source Code
# Signing in the Cloud" from Certum. GitHub builds the program, this only adds the signatures.
#
#   scripts/sign-windows.sh          signs the draft release and puts the signed installer into it
#   scripts/sign-windows.sh v1.2.3   signs a copy of a published release into ~/Downloads, as a test
#   scripts/sign-windows.sh --replace v1.2.3
#                                    replaces the unsigned installer of a published release, for releases
#                                    from before the signing. The program in it stays the same.
#
# Asks for the six-digit code from the app SimplySign. Certum then allows signing for about half an hour.
# The first run also asks for the email address at Certum and keeps it in the global Git configuration.
#
# Needs: brew install jsign makensis sevenzip, and gh, jq and Rust. Never publishes anything.
#
# The maintainer's Tauri projects share this file. Keep it identical in all of them.
set -euo pipefail

fail() { echo "Error: $*" >&2; exit 1; }

cd "$(dirname "$0")/.."
root=$PWD
target=x86_64-pc-windows-msvc
# The folder with package.json, next to src-tauri.
app=.
[[ -d src-tauri ]] || app=viewer

for tool in jsign makensis gh jq cargo openssl; do
  command -v "$tool" > /dev/null || fail "$tool is missing, see the top of $0"
done
unpack=$(command -v 7zz || command -v 7z) || fail "7zz is missing: brew install sevenzip"
# The login below is written to where Jsign 7.7 keeps its own. Check both when raising this.
[[ "$(jsign --version 2> /dev/null)" == *" 7.7"* ]] ||
  fail "this was written for Jsign 7.7, found: $(jsign --version 2> /dev/null)"
tauri=$root/$app/node_modules/.bin/tauri
[[ -x "$tauri" ]] || fail "the packages are missing, install them in $root/$app"

work=$(mktemp -d)
cleanup() {
  git -C "$root" worktree remove --force "$work/source" 2> /dev/null || true
  rm -rf "$work"
}
trap cleanup EXIT

# --- The release -----------------------------------------------------------------------------------
replace=false
if [[ "${1:-}" == --replace ]]; then
  replace=true
  shift
  [[ -n "${1:-}" ]] || fail "which version? For example: $0 --replace v1.2.3"
fi
tag=${1:-}
draft=false
if [[ -z "$tag" ]]; then
  draft=true
  tag=$(gh release list --limit 20 --json tagName,isDraft --jq '.[] | select(.isDraft) | .tagName')
  [[ -n "$tag" ]] || fail "there is no draft release"
  [[ "$tag" != *$'\n'* ]] || fail "there is more than one draft release: $tag"
fi
gh release view "$tag" --json name,body,url,isDraft,targetCommitish,assets > "$work/release.json"
release() { jq -r "$1" "$work/release.json"; }
title=$(release .name)
[[ "$(release .isDraft)" == "$draft" ]] || fail "$tag is a draft. Leave out the version to sign it."
[[ "$title" != INCOMPLETE* ]] || fail "the draft is not complete yet: $(release .url)"

# The same installer under one or more names.
names=$(release '.assets[].name | select(endswith("-setup.exe"))')
[[ -n "$names" ]] || fail "$tag has no installer for Windows"
echo "Signing $title"
mkdir "$work/release"
gh release download "$tag" --dir "$work/release" --pattern '*-setup.exe'
installer=
while read -r name; do
  installer=${installer:-$work/release/$name}
  cmp -s "$installer" "$work/release/$name" || fail "the installers in $tag differ from each other"
done <<< "$names"

# The configuration of the installer has to be from the same commit as the program.
if $draft; then commit=$(release .targetCommitish); else commit=refs/tags/$tag; fi
git fetch -q origin "$commit"
git worktree add -q --detach "$work/source" FETCH_HEAD
version=$(jq -r .version "$app/node_modules/@tauri-apps/cli/package.json")
locked=$(grep -hA1 "@tauri-apps/cli[@\"]" "$work/source/$app"/*lock* || true)
[[ "$locked" == *"$version"* ]] ||
  fail "$tag was built with another version of Tauri than $version. Update the packages in $root/$app."

"$unpack" x -y -o"$work/before" "$installer" > /dev/null
program=$(cd "$work/before" && ls ./*.exe | grep -v uninstall || true)
[[ -f "$work/before/$program" ]] || fail "expected one program in the installer, found: $program"

# --- Log in to Certum ------------------------------------------------------------------------------
server=https://cloudsign.webnotarius.pl
email=$(git config --global certum.email || true)
if [[ -z "$email" ]]; then
  read -rp "Email address at Certum (SimplySign): " email
  [[ "$email" == *@* ]] || fail "this is no email address"
  git config --global certum.email "$email"
fi
cache=$HOME/Library/Caches/jsign/certumcloud
[[ "$(uname)" == Darwin ]] || cache=$HOME/.cache/jsign/certumcloud
token=$cache/$(printf '%s|%s' "$server" "$email" | openssl dgst -sha1 | awk '{print $NF}').json
now=$(date +%s)
# Ten minutes are more than enough for one app, so one code lasts for several.
if ! jq -e --argjson now "$now" '.expiration > ($now + 600) * 1000' "$token" > /dev/null 2>&1; then
  read -rp "Code from SimplySign: " code
  code=${code// /}
  [[ "$code" =~ ^[0-9]{6}$ ]] || fail "the code has six digits"
  # Through stdin, so that the code does not appear in the list of processes.
  answer=$(printf %s "$code" | curl -sS "$server/idp/oauth2.0/accessToken" \
    --data grant_type=password --data client_id=INjfTzBSJ1b18LwtIkCZ \
    --data-urlencode "username=$email" --data-urlencode password@-)
  if ! jq -e '.access_token | strings' <<< "$answer" > /dev/null 2>&1; then
    reason=$(jq -r '.error // "no reason given"' <<< "$answer" 2> /dev/null || echo "unknown answer")
    fail "Certum refused the login ($reason). Each code works only once, so wait for the next one. \
If the address $email is wrong: git config --global --unset certum.email"
  fi
  mkdir -p "$cache"
  (umask 077; rm -f "$token"
    jq --argjson now "$now" '{access_token, expiration: (($now + (.expires_in // 900) - 30) * 1000)}' \
      <<< "$answer" > "$token")
  unset code answer
fi

# --- Sign and pack ---------------------------------------------------------------------------------
# Tauri runs this for the program, the plugins of the installer, the uninstaller and the installer.
# 0 is no valid seed: without a login, Jsign stops instead of sending Certum a wrong code.
jq -n '{bundle: {windows: {signCommand: {cmd: "jsign", args: $ARGS.positional}}}}' --args -- \
  --storetype CERTUMCLOUD --storepass "$email|0" --alg SHA-256 --replace --quiet \
  --tsaurl http://time.certum.pl --tsmode RFC3161 --tsretries 5 --tsretrywait 5 %1 > "$work/tauri.json"

export CARGO_TARGET_DIR=$work/target
mkdir -p "$CARGO_TARGET_DIR/$target/release"
cp "$work/before/$program" "$CARGO_TARGET_DIR/$target/release/"
(cd "$work/source/$app" && "$tauri" bundle --target "$target" --bundles nsis --config "$work/tauri.json")
signed=$(ls "$CARGO_TARGET_DIR/$target/release/bundle/nsis/"*-setup.exe)
[[ -f "$signed" ]] || fail "expected one installer, found: $signed"

# --- Check what users will download ----------------------------------------------------------------
"$unpack" x -y -o"$work/after" "$signed" > /dev/null
list() { (cd "$1" && find . -type f ! -name uninstall.exe | sort); }
diff <(list "$work/before") <(list "$work/after") || fail "the new installer contains other files"
for file in "$signed" "$work/after/$program" "$work/after/uninstall.exe"; do
  rm -f "$file".sig*
  jsign extract --format PEM "$file" > /dev/null || fail "$(basename "$file") is not signed"
done
echo "Signed by:"
openssl pkcs7 -in "$signed.sig.pem" -print_certs -noout | grep '^subject' | grep -i 'open source developer' ||
  fail "the certificate is not the one for open source from Certum"

# --- Deliver ---------------------------------------------------------------------------------------
if ! $draft && ! $replace; then
  copy=$HOME/Downloads/$(basename "${installer%.exe}")-signed.exe
  cp "$signed" "$copy"
  echo "A signed copy for testing, the release is unchanged: $copy"
  exit
fi

upload() {
  for _ in 1 2 3; do gh release upload "$tag" --clobber "$1" && return; sleep 5; done
  return 1
}
[[ "$(gh release view "$tag" --json isDraft --jq .isDraft)" == "$draft" ]] || fail "$tag was published in the meantime"
release .body > "$work/notes.md"
while read -r name; do
  cp "$signed" "$work/release/$name"
done <<< "$names"
if jq -e 'any(.assets[]; .name == "SHA256SUMS")' "$work/release.json" > /dev/null; then
  gh release download "$tag" --dir "$work" --pattern SHA256SUMS
  { grep -v -- '-setup\.exe$' "$work/SHA256SUMS"; (cd "$work/release" && shasum -a 256 ./*-setup.exe | sed 's|\./||'); } |
    sort -k2 > "$work/release/SHA256SUMS"
fi
for file in "$work/release"/*; do
  upload "$file" || fail "the upload of $(basename "$file") failed. Start this again."
done
gh release view "$tag" --json assets > "$work/release.json"
for file in "$work/release"/*; do
  hash=$(shasum -a 256 "$file" | cut -d' ' -f1)
  [[ "$(release ".assets[] | select(.name == \"$(basename "$file")\") | .digest")" == "sha256:$hash" ]] ||
    fail "$(basename "$file") in the draft is not the signed one. Start this again."
done
if $replace; then
  if grep -q 'installer is not signed yet' "$work/notes.md"; then
    sed 's/installer is not signed yet/installer is signed/' "$work/notes.md" > "$work/signed.md"
    gh release edit "$tag" --notes-file "$work/signed.md" > /dev/null
  fi
  echo "Signed. The release now has the signed installer: $(gh release view "$tag" --json url --jq .url)"
  exit
fi
# Always with the tag: without it GitHub replaces the tag of a draft.
url=$(gh release edit "$tag" --tag "$tag" --title "${title#UNSIGNED }")
echo "Signed. Check and publish the draft: $url"
