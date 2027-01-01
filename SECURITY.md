# Security policy

BatchSTT turns dictations and other recordings into text. Recordings are processed on the Mac and never
uploaded. Texts are sent to an AI service only if the user has set one up and asks for it. Security issues
are taken seriously, and responsible disclosure is appreciated.

## Supported versions

The project is in an early stage (`0.x`). Fixes are made on `main` and published as a new release, there
are no updates for older versions.

| Version | Supported |
| --- | --- |
| Latest `0.x` release | yes |
| Older releases | no |

The macOS build is signed and notarized by Apple, the Windows installer is signed. The Linux build is **not signed**.
Download all of them only from this repository's
[releases page](https://github.com/rphki/batch-stt/releases).

## Reporting a vulnerability

**Please do not report security vulnerabilities through public GitHub issues.**

Report them privately through GitHub's private vulnerability reporting:

1. Go to the repository's **Security** tab.
2. Click **Report a vulnerability**, or [open the form directly](https://github.com/rphki/batch-stt/security/advisories/new).
3. Describe the issue, how to reproduce it and its possible impact, with the versions of BatchSTT and macOS.
   Please do not attach private recordings.

What to expect:

- an acknowledgement within 7 days,
- an assessment and, if confirmed, a plan for a fix,
- credit in the release notes, unless you prefer to stay anonymous.

Please allow reasonable time for a fix before disclosing the issue publicly.

## Scope

Relevant are, for example:

- recordings leaving the Mac, or texts being sent without the user asking for it,
- API keys appearing outside the keychain, or being sent to another service than their own,
- crafted recordings, transcripts, folder notes or answers of an AI service that run code, or that cause
  crashes, hangs or excessive memory use,
- the app reading or changing files outside the folders the user added, apart from its own settings and the
  speech models,
- recordings or corrections being overwritten or damaged without the user choosing it,
- weaknesses in how the speech models are downloaded, or in the published downloads.

Not in scope:

- warnings from Windows that the installer is not known yet (SmartScreen),
- text, JSON and corrections being saved unencrypted beside each recording. This is intended,
- mistakes in the transcribed text,
- what an AI service does with the texts it was sent.

## How the project handles security

- API keys are stored in the macOS keychain.
- The app asks before it sends anything to an address outside the user's own network.
- HTML from folder notes and AI services is cleaned before it is shown.
- CodeQL scans the source code weekly.
- GitHub Actions are pinned to commit SHAs.
