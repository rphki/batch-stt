# BatchSTT

BatchSTT turns dictations and other voice recordings into text, whole folders at a time. Afterwards you
listen back, correct the text and turn it into something you can use, all in one desktop app.

- **Batch transcription:** point it at a folder, choose a language and a model, press *Start*. Subfolders
  are included and recordings that already have a text are skipped.
- **Local:** Whisper runs on your own computer. Your recordings are never uploaded.
- **Review:** play a recording segment by segment, correct what was misheard and tick it off when it is done.
- **Optional AI:** a language model cleans up the text or turns it into a structured version, on your own
  computer or with a cloud service of your choice.

![A dictation split into segments, with the list of recordings and the player](docs/images/review.webp)

BatchSTT is **built for the Mac first**, because Whisper is fast on Apple chips. It also runs on
Windows. The version for Linux is **experimental**: try it out, your mileage may vary.

> **Status:** early stage (`0.x`). The app is available in English and German.

## Features

### Transcribe whole folders

![A folder being transcribed, with the progress of each recording](docs/images/transcribe.webp)

- The queue shows the progress of every recording and the latest text. The computer stays awake until
  everything is done, so you can let it run overnight.
- Choose the language or let Whisper detect it.
- Choose between three models. The app downloads the one you need once from Hugging Face. After that,
  transcribing works without internet.

  | Model | Download |
  | --- | --- |
  | Best quality (Whisper large-v3) | 3.1 GB |
  | Faster (Whisper large-v3-turbo) | 1.6 GB |
  | Small (Whisper small) | 0.5 GB |

- If Whisper gets stuck repeating itself, the app notices and tries again.

### Listen back and correct

- Play each segment on its own or the whole recording, at the speed you like.
- Let the app mark passages Whisper was not sure about.
- Correct a segment and go back to the original at any time.
- Search the texts of all folders, mark important recordings and see what is still to review.

### Clean up with AI

![The compiled text next to the original segments](docs/images/compiled-text.webp)

- *Clean up with AI* repairs misheard words and removes fillers, for one segment or the whole recording. You
  can compare every change with the original and undo it.
- *Compiled text* joins the segments into one continuous text with paragraphs, headings and lists, which you
  can save as Markdown.
- Use a **local server** such as Ollama, LM Studio or llama.cpp, or a **cloud service** (Claude, OpenAI,
  Mistral or Grok) with your own API key.

AI is optional. Transcribing, playing and correcting work without it.

*The recordings and texts in the screenshots are made up.*

## Privacy

- Recordings never leave your computer.
- Texts are only sent to an AI service if you set one up and start it yourself. Before anything goes to an
  address outside your own network, the app asks.
- API keys are kept in the keychain of the system, not in a file.
- Results are plain files next to each recording: `.txt` with the text, `.json` with the segments and times,
  `.edits.json` with your corrections and `.ai.json` with the changes made by AI. They are not encrypted.

## System requirements

| | Mac | Windows and Linux |
| --- | --- | --- |
| System | **macOS 26.2** or later | Windows 10/11, or (experimental) a Linux with WebKitGTK 4.1 (Ubuntu 22.04 or later) |
| Processor | Apple chip (M1 or later), **no Intel Macs** | 64-bit Intel or AMD with AVX2 (since about 2013 to 2015) |
| Whisper runs on | the GPU, with [MLX](https://github.com/ml-explore/mlx) | the graphics card (Nvidia, AMD or Intel, with Vulkan 1.2) or the processor, with [whisper.cpp](https://github.com/ggml-org/whisper.cpp) |

macOS 26.2 (Tahoe) came out in December 2025 and is a free update for every Mac with an Apple chip.

### How fast is it?

- **Mac:** an M5 with 24 GB transcribes at about ten times the speed of listening with the best model, so 10
  hours of recordings take about 1 hour.
- **Windows and Linux:** it depends on the graphics card. Without a suitable one the processor does the work.
  That is much slower, and with the best model often slower than listening. The small model is therefore
  preselected.

**Try it on your computer:** on the first start, BatchSTT offers a short trial. It downloads the smallest
Whisper model (about 75 MB), transcribes one minute of a test recording and estimates how long 1 hour of
recording takes. On Windows and Linux it measures both the graphics card and the processor and uses the faster
one. The trial model is only for measuring: the model you choose for your recordings is a different one and is
downloaded once, for the first transcription. You can repeat the trial under *Test this computer*. If the
graphics driver causes trouble, choose *Processor only* there.

**Local AI for the texts** is usable on an M5 with 24 GB, but not outstanding. On computers with less memory
or without a large graphics card, a cloud service usually gives better results.

## Download and installation

Download BatchSTT from the [latest release](https://github.com/rphki/batch-stt/releases/latest) and pick the
file for your system:

| System | File |
| --- | --- |
| macOS (Apple chip) | `BatchSTT_<version>_aarch64.dmg` |
| Windows | `BatchSTT_<version>_x64-setup.exe` |
| Debian, Ubuntu and relatives (experimental) | `BatchSTT_<version>_amd64.deb` |
| Fedora and relatives (experimental) | `BatchSTT-<version>-1.x86_64.rpm` |

Each release also contains the installers under fixed names, so these links always download the
latest version: [Mac](https://github.com/rphki/batch-stt/releases/latest/download/BatchSTT-mac.dmg),
[Windows](https://github.com/rphki/batch-stt/releases/latest/download/BatchSTT-windows-setup.exe),
[Linux](https://github.com/rphki/batch-stt/releases/latest/download/BatchSTT-linux.deb).

**macOS**

Open the `.dmg` and drag BatchSTT into the *Applications* folder. The app is signed and notarized by Apple.
On the first start, macOS only asks whether you want to open an app from the internet.

**Windows**

Run the installer. It is signed by "Open Source Developer Raphael Kirchner". Windows may still warn at first,
until enough people have downloaded the app. Click *More info* and then *Run anyway*.

**Linux**

Install the package with your package manager, for example `sudo apt install ./BatchSTT_*_amd64.deb`.

## Audio formats

| Format | Mac | Windows | Linux |
| --- | --- | --- | --- |
| MP3, WAV, FLAC, AIFF, CAF, OGG/Vorbis | yes | yes | yes |
| M4A, MP4, 3GA, AAC (such as iPhone voice memos) | yes, read by macOS | read by Windows (Media Foundation) | needs `ffmpeg` installed |
| AMR | yes, read by macOS | depends on the system | depends on the installed `ffmpeg` |
| WMA, AVI | no | not tested | not tested |

BatchSTT contains no AAC decoder of its own, because AAC raises licensing questions. It leaves these formats
to the operating system. If a file cannot be read, the app says so. Convert it to MP3 or WAV first.

## Known limits

- On Windows and Linux, the graphics card support has so far only been tested in automated builds with a
  simulated card.
- There are no word timestamps. Quantized and English-only models are not supported.
- Whisper makes mistakes, especially with names and unclear speech. When it retries a difficult passage, the
  result can differ from run to run and is occasionally nonsense. Check important texts against the recording.

## Development

BatchSTT is built with Tauri 2: a Rust core with a Svelte frontend.

| Folder | Contents |
| --- | --- |
| `src/` | Whisper on Apple MLX, a Rust port of mlx-whisper, with a small command line program |
| `viewer/` | the desktop app, see [viewer/README.md](viewer/README.md) (in German) |
| `scripts/` | setup, build and comparison |

### Building on a Mac

Requirements: Rust, Node.js, and Xcode with the Metal Toolchain
(`xcodebuild -downloadComponent MetalToolchain`). `python3` is only used during setup, to fetch CMake into
`.deps/`.

```bash
scripts/setup.sh
cd viewer
npm install
npx tauri dev      # run the app in development mode
npx tauri build    # DMG in viewer/target/release/bundle/dmg/
```

After the setup, `npm run tauri dev` and `pnpm tauri dev` also work from the root folder.

### Building on Windows and Linux

Instead of Xcode you need CMake, LLVM (libclang), a C++ compiler and the
[Vulkan SDK](https://vulkan.lunarg.com/sdk/home), on Linux also the
[packages for Tauri](https://tauri.app/start/prerequisites/#linux). Skip `scripts/setup.sh` and set
`CMAKE=cmake`. [release.yml](.github/workflows/release.yml) shows every step.

### Checks

```bash
cd viewer
npm run check      # type-check the frontend
cargo test -p batch-stt-archive -p batch-stt-ai -p batch-stt-whisper
```

### Command line (Mac)

```bash
scripts/build.sh
target/release/batch-stt RECORDING --language en --json result.json
```

The default model is `mlx-community/whisper-large-v3-mlx`. The command line program does not download it, so it
must already be in the Hugging Face cache, for example because the app has loaded it. `--json` also writes
the segments and times.

`scripts/compare.sh RECORDING [MODEL] [LANGUAGE] [RUNS]` compares text and speed with the earlier Python
version, [batch-stt-mlx](https://github.com/rphki/batch-stt-mlx). It expects that project in
`../mlx-whisper-batch`, or wherever `OLD_PROJECT` points.

### Publishing a new version

Raise the version, describe it in [RELEASE_NOTES.md](RELEASE_NOTES.md) and merge both into `main`. A changed version
in `viewer/src-tauri/tauri.conf.json` builds the installers for Mac, Windows and Linux and puts them into a draft
release. When all are there, it adds them once more under fixed names such as `BatchSTT-mac.dmg`. The websites
link to these, so do not change them. Publishing the draft creates the tag. **Never publish a draft called INCOMPLETE**, because these links would then lead nowhere. If a
build failed, start the failed jobs again under *Actions → Release*.

The release first checks the dependencies for known vulnerabilities and unapproved licenses ([deny.toml](viewer/deny.toml))
and stops if it finds any. It also runs the CodeQL scan, which does not stop it. Look under *Security → Code
scanning* before you publish.

The Mac version is signed and notarized if the repository has the Apple credentials as secrets, listed in
[sign-macos.sh](scripts/sign-macos.sh). Without them it is only signed ad hoc.

The Windows version is not signed on GitHub, so the finished draft is called UNSIGNED. On the Mac, run
`scripts/sign-windows.sh` and enter the code from the app SimplySign. It signs the installer in the draft and removes
the word from the title. **Never publish a draft called UNSIGNED.** To try the command without changing anything, give it a
published version, for example `scripts/sign-windows.sh v0.4.1`.

### Technical notes

- Recordings that are not 16 kHz mono are resampled differently than in ffmpeg, so single words can differ from
  the Python version.
- As in mlx-whisper 0.4.3, the timestamp rules can block all tokens when a passage is retried. The result is
  nonsense text.
- `mlx-rs` is pinned to a commit that includes MLX 0.32.4.

## Background

BatchSTT was made to transcribe a large archive of dictations locally instead of paying for a cloud service. It
is the successor of [batch-stt-mlx](https://github.com/rphki/batch-stt-mlx), a Python program for the Mac.

## Contributing

Bug reports and ideas are welcome as [issues](https://github.com/rphki/batch-stt/issues). Please do not attach
private recordings. Report vulnerabilities privately, see [SECURITY.md](SECURITY.md).

## Author

BatchSTT is made by Raphael Kirchner.

- Built with AI agents. I show how in my workshops: [rphki.com](https://rphki.com)
- Consulting for software and AI projects: [customwebcode.com](https://customwebcode.com)

## License

The source code is licensed under [Apache-2.0](LICENSE).

The application icon in [`viewer/src-tauri/icons/`](viewer/src-tauri/icons/) is excluded: Copyright 2026 Raphael
Kirchner, all rights reserved (see [its license](viewer/src-tauri/icons/LICENSE) and [NOTICE](NOTICE)). Forks and
redistributed builds must use their own icon.

The photo in [`viewer/src/photo/`](viewer/src/photo/) is excluded as well: Copyright 2026 Johanna Soll, all rights
reserved (see [its license](viewer/src/photo/LICENSE)). Forks and redistributed builds must remove it.

The licenses of the libraries in the app are listed under *About BatchSTT → Third-party licenses*.
