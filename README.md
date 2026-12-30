<p align="center">
  <img src="assets/branding/icons/eternal-512.png" alt="Eternal logo" width="160" height="160">
</p>

<h1 align="center">Eternal</h1>

<p align="center">A local-first music library and desktop player.</p>

Eternal is an early Rust desktop music library and player built around a fast,
local-first library workflow and its own open-source product direction.
The Windows preview includes local playback, existing XML library import and
write-back, file/folder/archive import, conversion, audio CD import and artwork
editing. It remains an early preview; Linux is a full support target that still
requires native end-to-end validation.

Eternal is not a clone. Historical desktop research informs the workflow, but
features are defined and judged by Eternal's product direction. Internal research
records retain exact provenance; the product docs lead with Eternal.

## Getting started

On Windows, `./scripts/build.ps1 -Offline` builds the native preview. Add
`-Check` for checks and tests, or `-Run` to launch. The
[desktop preview guide](docs/desktop-preview.md) lists toolchain and FFmpeg
prerequisites.

See the [desktop preview guide](docs/desktop-preview.md) for build instructions,
supported features and known limitations. The current preview can write back to
the XML library you open. Artwork edits
can modify music files on OK; deletion distinguishes removing a library entry
from moving its file to the Recycle Bin. Use a test library while evaluating it.

Linux/Fedora development and acceptance use a documented budget-laptop baseline;
see the [Linux/Fedora desktop plan](docs/linux-desktop.md). A first native
Fedora build, Wayland launch/audio smoke and real FLAC import/playback are
recorded; packaging and full platform acceptance are still pending. The Windows
desktop is the family-library host for now, with the Linux desktop primarily a
connected client and a planned headless server migration; see
[family library and host migration](docs/family-library-and-host-migration.md).

## Project progress

- [Platform support](docs/platform-support.md)
- [Linux/Fedora desktop plan](docs/linux-desktop.md)
- [Family library and host migration](docs/family-library-and-host-migration.md)
- [Releases and installers](docs/releases.md)
- [Release channels and update plan](docs/update-channel-plan.md)
- [Fresh Releases rules](docs/fresh-releases.md)
- [Version history ledger](docs/version-history.md)
- [Raspberry Pi headless-host evaluation](docs/raspberry-pi-host-plan.md)
- [Security policy](SECURITY.md)
- [Mobile compliance checks](docs/compliance.md)
- [Contributing](CONTRIBUTING.md)
- [Brand language](docs/brand-language.md)
- [Product identity and documentation language](docs/product-identity.md)
- [Versioning policy](docs/versioning.md)
- [Android phone and TV integration](docs/mobile-integration.md)
- [Android TV](docs/android-tv.md)
- [Android Auto](docs/android-auto.md)

The logo above uses a PNG for GitHub mobile compatibility. Editable artwork and
application icon exports are documented in [branding assets](assets/branding/README.md).

## Licence

Eternal is licensed under the GNU General Public License, version 3 or later.
See [LICENSE](LICENSE) for the full licence text,
[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) for bundled font, theme,
FFmpeg and Android dependency notices, and [TRADEMARKS.md](TRADEMARKS.md) for
the project name, logo and fork-branding policy.
