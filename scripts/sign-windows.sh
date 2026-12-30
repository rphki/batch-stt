#!/usr/bin/env bash
# Runs a Tauri build for Windows and has it signed by Microsoft Artifact Signing, if the credentials are
# there. Needs a GitHub runner with Windows and its Bash.
#
#   scripts/sign-windows.sh <folder of the installer> <build command...>
#
# The build command must end with options of `tauri build`, because `--config <file>` is added to it.
#
# Credentials, on GitHub from the secrets of the same names:
#   AZURE_TENANT_ID            directory (tenant) ID
#   AZURE_CLIENT_ID            application (client) ID of the app registration that may sign
#   AZURE_CLIENT_SECRET        its client secret, which expires
#   ARTIFACT_SIGNING_ENDPOINT  address for the region of the account, https://weu.codesigning.azure.net
#                              for West Europe
#   ARTIFACT_SIGNING_ACCOUNT   name of the Artifact Signing account
#   ARTIFACT_SIGNING_PROFILE   name of its certificate profile
#
# Without any of them the build is not signed. With some of them it fails.
#
# To change the provider, replace the names of the credentials and the part "Provider" below.
#
# The maintainer's Tauri projects share this file. Keep it identical in all of them.
set -euo pipefail

folder=$1
shift

names=(AZURE_TENANT_ID AZURE_CLIENT_ID AZURE_CLIENT_SECRET
  ARTIFACT_SIGNING_ENDPOINT ARTIFACT_SIGNING_ACCOUNT ARTIFACT_SIGNING_PROFILE)
missing=()
for name in "${names[@]}"; do
  [[ -n "${!name:-}" ]] || missing+=("$name")
done

if (( ${#missing[@]} == ${#names[@]} )); then
  unset "${names[@]}"
  echo "::warning::No credentials for signing: this Windows build is not signed."
  exec "$@"
fi
if (( ${#missing[@]} )); then
  echo "::error::Missing credentials for signing: ${missing[*]}"
  exit 1
fi

# With forward slashes, which Windows programs, JSON and Bash all understand.
work=$(cygpath -m "$(mktemp -d)")
trap 'rm -rf "$work"' EXIT

signtool=$(printf '%s\n' "/c/Program Files (x86)/Windows Kits/10/bin/"10.*/x64/signtool.exe | sort -V | tail -1)
[[ -x "$signtool" ]] || { echo "::error::signtool.exe not found"; exit 1; }
signtool=$(cygpath -m "$signtool")

# --- Provider: sets the arguments for signtool -----------------------------------------------------
version=1.0.151
curl -sSfLo "$work/client.zip" "https://api.nuget.org/v3-flatcontainer/microsoft.artifactsigning.client/$version/microsoft.artifactsigning.client.$version.nupkg"
echo "35375a4bc4e1102da729fc3d8d9925f774c3baae6b8b7ff6398d948ca9ab0d8a *$work/client.zip" | sha256sum -c
7z x -y -o"$work/client" "$work/client.zip" > /dev/null
# Only the credentials from the environment, nothing the machine may offer.
jq -n '{
  Endpoint: env.ARTIFACT_SIGNING_ENDPOINT,
  CodeSigningAccountName: env.ARTIFACT_SIGNING_ACCOUNT,
  CertificateProfileName: env.ARTIFACT_SIGNING_PROFILE,
  ExcludeCredentials: ["ManagedIdentityCredential", "WorkloadIdentityCredential",
    "SharedTokenCacheCredential", "VisualStudioCredential", "VisualStudioCodeCredential",
    "AzureCliCredential", "AzurePowerShellCredential", "AzureDeveloperCliCredential",
    "InteractiveBrowserCredential"]
}' > "$work/metadata.json"
sign=(/fd SHA256 /tr http://timestamp.acs.microsoft.com /td SHA256
  /dlib "$work/client/bin/x64/Azure.CodeSigning.Dlib.dll" /dmdf "$work/metadata.json")
# ---------------------------------------------------------------------------------------------------

# Tauri runs this for the program, the plugins of the installer, the uninstaller and the installer.
# The variable keeps Git Bash from taking options such as /fd for paths.
MSYS2_ARG_CONV_EXCL='*' jq -n '{bundle: {windows: {signCommand: {cmd: $ARGS.positional[0], args: $ARGS.positional[1:]}}}}' \
  --args "$signtool" sign "${sign[@]}" %1 > "$work/tauri.json"

"$@" --config "$work/tauri.json"

# Check what users will download, not what the build says.
shopt -s nullglob
installers=("$folder"/*-setup.exe)
(( ${#installers[@]} == 1 )) || { echo "::error::Expected one installer in $folder, found ${#installers[@]}"; exit 1; }
# /pa: the rules for programs. /tw: a warning, which also fails here, if the time stamp is missing.
MSYS2_ARG_CONV_EXCL='*' "$signtool" verify /pa /tw /v "$(cygpath -m "${installers[0]}")"
