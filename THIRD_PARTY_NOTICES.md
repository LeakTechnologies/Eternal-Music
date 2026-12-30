# Third-party notices

Eternal is distributed under the GNU General Public License, version 3 or
later. The full licence text is in [LICENSE](LICENSE), and branding is covered
by [TRADEMARKS.md](TRADEMARKS.md). The corresponding source for each published
build is available from the Eternal repository at the matching release tag.

This file summarises the third-party components and assets distributed with
Eternal. It does not replace the full licence texts shipped with the
application.

## Interface and display fonts

Eternal bundles fourteen font families under the SIL Open Font License 1.1:

- Roboto
- Creato Display
- Poppins
- Michroma
- Instrument Sans
- Plus Jakarta Sans
- Manrope
- IBM Plex Sans
- Inter
- Source Sans 3
- IBM Plex Mono
- JetBrains Mono
- Geist Mono
- IBM Plex Serif

The complete licence text for each family is included beside the font files and
in packaged builds under `licenses/OFL-*.txt`. Reserved font names are respected;
families with reserved names are used unmodified as described in
`README-fonts.md`. Copyright and licence notices for each family are contained
in the corresponding `OFL-*.txt` file.

## Theme palette data

Eternal's appearance catalogue uses terminal palette colour values as design
inputs. It does not include a terminal emulator, renderer or other terminal
implementation.

- Catppuccin palette data is covered by the MIT licence in
  `CATPPUCCIN-NOTICE.txt`.
- iTerm2-Color-Schemes palette collection data is covered by the MIT licence in
  `ITERM2-LICENSE.txt`; individual theme authors retain their original rights
  and attribution. Source provenance and per-record source URLs are recorded in
  `PROVENANCE.md`.

Eternal's own light, dark and classic palettes are original theme roles.

## FFmpeg (Windows release builds)

Windows release builds bundle unmodified FFmpeg shared libraries built by
BtbN's FFmpeg-Builds project, used under the LGPL. The build links them
dynamically and includes the FFmpeg licence as `licenses/ffmpeg-LICENSE.txt`.
Upstream FFmpeg source and build information are available from
<https://ffmpeg.org/> and <https://github.com/BtbN/FFmpeg-Builds>. Eternal does
not statically link or modify those libraries.

## Android dependencies

Android builds include third-party libraries under their respective open-source
licences. The packaged APK retains upstream licence resources where present and
includes the project licence and these notices under `assets/licenses/`.

## Trademarks and affiliations

Eternal is an independent project. Other product and service names remain the
property of their respective owners and are mentioned only when a real
compatibility or attribution requirement applies.
