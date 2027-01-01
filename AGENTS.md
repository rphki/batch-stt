# Instructions for coding agents

What the app does and how to build it is in [README.md](README.md).

## Language

**English in the repository:** everything that lands in the repository is written in English: README, ARCHITECTURE, SPEC, `STATUS.md`, change specs, instructions for agents, comments, commit messages and pull requests. This holds even if the conversation with the maintainer is in German. Only texts for users of the product are in the languages of the product.

## Releases

When the maintainer asks for a release, follow [Publishing a new version](README.md#publishing-a-new-version). The maintainer only has to click twice and run one command, so always give the links:

1. Prepare the new version as a pull request and send its link. The version is in `viewer/package.json`, `viewer/package-lock.json`, `viewer/src-tauri/tauri.conf.json`, the four `Cargo.toml` files of the app (`ai`, `core`, `src-tauri`, `whisper`) and `viewer/Cargo.lock`. Write `RELEASE_NOTES.md` anew, its first line is `# BatchSTT <version>`. Merging the pull request starts the build by itself.
2. When the draft is no longer called INCOMPLETE, it is called UNSIGNED. Send its link and ask the maintainer to run `scripts/sign-windows.sh` on the Mac, which signs the Windows installer and needs a code from their phone. The maintainer then checks the draft and clicks *Publish release*, which creates the tag. Never push a tag yourself.

Never offer a prefilled `releases/new` link: it publishes an empty release at once, and the download links of the websites (`releases/latest/download/…`) then lead nowhere.

## Project status in `STATUS.md`

A repository can have a `STATUS.md` in its root. The maintainer's project dashboard shows its front matter. The file is optional: if it is missing, nothing is missing, so do not create an empty one.

- **Fields, all optional:** `status` (`active`, `stable`, `paused`, `inactive`), `note`, `next_step`, `waiting_for` (`raphael`, `agent`), `priority` (`high`, `medium`; leave it out for normal), `updated` (last checked, `YYYY-MM-DD`). Projects marked `inactive` are no longer developed and appear dimmed at the end of the list. All of the maintainer's repositories share these names.
- **Only what the repository does not already show:** decisions, reasons, the next step. No versions, open specs or releases.
- **Never secret:** the status is not hidden context. What not everyone may read belongs neither here nor in another note.
- **`HANDOVER.md`**, also optional, holds the detailed handover when one line is not enough. The dashboard links it, but only `next_step` becomes a task. If you change one of the two files, check the other.
- **Upkeep:** if you change the project and find a `STATUS.md`, check that it is still true. Do not invent anything.
- **`workbench.yaml`** tells the same dashboard how to list this repository: name, IDE, start command, port and the file that holds the version. If you change one of these, update it. It also lists the tools (`needs`) and the files outside Git (`files`) that work on this repository requires: whoever introduces one adds it in the same step. Nothing secret belongs in it.
