# LapCasa

LapCasa is a local photo manager based on [Lap by julyx10 and contributors](https://github.com/julyx10/lap).
Application code is GPL-3.0-or-later; original attribution and notices are retained.

## Windows public beta

[Download LapCasa 0.5.0-beta.3 for Windows x64](https://github.com/GanizaniSitara/LapCasa/releases/tag/v0.5.0-beta.3).
Back up your catalogue and settings before upgrading. Run the unsigned MSI installer.
Setup can download WebView2 if your PC needs it.

- Open a search result and use the arrow keys or mouse wheel to browse matches across folders. Choose **Album** to see neighbouring photos.
- Find photos by description in English; select the interface language separately.
- Review individual model terms before optional downloads. No model weights ship.
- Use offline/local maps by default, or explicitly choose an online provider.
- Open email in your default app's compose/review flow, without automatic sending.
- Keep non-destructive editing history and browse with the light default theme.

FFmpeg/ffprobe are optional and are **not included** in the public download.
Windows x64 can download verified tools from Settings > Search > Model downloads
after licence review. Video processing and FFmpeg-backed formats need these optional tools;
see [optional video tools](docs/optional-video-tools.txt).
Picasa import needs an existing suitable Python interpreter.

Back up your library/settings before upgrading. Previous LapCasa profiles retain
their identifier; original upstream Lap profiles remain separate. See
[privacy](PRIVACY.md), [model downloads](docs/model-downloads.txt),
[offline maps](docs/offline-maps.txt) and [third-party notices](THIRD_PARTY_NOTICES.txt).

## Source and verification

The application binary was compiled from a306de3599f0a52384657ebe5c8cdab659269d24.
The release tag adds documentation, attribution and release records; application/build
source files are unchanged. SOURCE_PROVENANCE.json records that distinction.
The release source ZIP includes all four pinned native source trees; ordinary
Git clones need the public submodules in .gitmodules.

The exact application passed the full browsing/People/visual regression gate,
frontend tests and focused editing/storage tests. See
[regression coverage](docs/regression-suite.txt) for executed scope and remaining
manual/hardware acceptance; beta testing does not establish universal compatibility.
Builds require an already provisioned Rust/MSVC/CMake and Node/pnpm environment.
