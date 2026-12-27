# Instructions for coding agents

What the app does and how to build it is in [README.md](README.md).

## Project status in `STATUS.md`

A repository can have a `STATUS.md` in its root. The maintainer's project dashboard shows its front matter. The file is optional: if it is missing, nothing is missing, so do not create an empty one.

- **Fields, all optional:** `status` (`aktiv`, `stabil`, `ruht`, `inaktiv`), `notiz` (note), `naechster_schritt` (next step), `wartet_auf` (waiting for: `raphael`, `agent`), `stand` (last checked, `YYYY-MM-DD`). Projects marked `inaktiv` are no longer developed and appear dimmed at the end of the list. The names are German because all of the maintainer's repositories share them.
- **Only what the repository does not already show:** decisions, reasons, the next step. No versions, open specs or releases.
- **Never secret:** the status is not hidden context. What not everyone may read belongs neither here nor in another note.
- **`HANDOVER.md`**, also optional, holds the detailed handover when one line is not enough. The dashboard links it, but only `naechster_schritt` becomes a task. If you change one of the two files, check the other.
- **Upkeep:** if you change the project and find a `STATUS.md`, check that it is still true. Do not invent anything.
- **`workbench.yaml`** tells the same dashboard how to list this repository: name, IDE, start command, port and the file that holds the version. If you change one of these, update it. It also lists the tools (`needs`) and the files outside Git (`files`) that work on this repository requires: whoever introduces one adds it in the same step. Nothing secret belongs in it.
