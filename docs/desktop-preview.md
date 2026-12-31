# Desktop preview 0.1.0-preview.1

The first Slint application slice is `crates/eternal-app`. It connects the existing
read-only XML importer and playback engine to a Windows desktop window.
This slice was explicitly requested while the Smart Playlist audit remains open.

## Running

From the repository, with its documented native FFmpeg development environment:

```powershell
cargo build --locked -p eternal-app --features native-ffmpeg
powershell -File scripts/stage-ffmpeg-dlls.ps1 -FfmpegBin '<ffmpeg>\bin'
.\target\debug\eternal-app.exe
```

With a custom CARGO_TARGET_DIR, stage FFmpeg's runtime DLLs beside that directory's
executable instead. Pass an XML path as the first argument to import it on startup,
or use Import Library in the window. The default build without native-ffmpeg supports
browsing and disables playback. No media or original library file is written.

Import runs on a worker. A failed import keeps the currently displayed library.
Imported ordinary membership and Smart Playlist caches retain their order and
duplicates; the shell does not silently recompute unresolved Smart Playlist rules.
Search currently filters title, artist and album within the chosen source.

Select a track and press Play to start at that row within the visible queue.
The toolbar toggles play/pause and exposes previous/next, volume and seeking.
The queue-context correction retains earlier visible rows for Previous, and
Previous/Next preserve a paused state. Native queue rules
beyond the observed adjacent movement remain provisional.
The status bar now exposes decoder, seek and audio-output failures from the
player. The last failure stays visible until a new queue, Play, Stop or track-step
attempt. Audio-output failures publish Stopped; unreadable files retain the
existing skip behavior, but an entirely unreadable queue stops after one failed
pass instead of retrying indefinitely, including with Repeat All enabled.
These are provisional Eternal reliability fixes, not verified reference
error-dialog or skip-policy parity. Device initialization before window startup still uses
startup diagnostics. Long status messages are currently elided.

File conversion and Audio CD import now have a tested backend: AAC, ALAC,
MP3, AIFF and WAV through the machine's FFmpeg, and a CD table of
contents reader with raw-sector extraction. **No window control reaches them
yet**, and CD audio extraction is unverified because no audio CD was available.
See the internal conversion and CD import notes. The library list's
rows start at 28 px, up from the historical 22 px and the reference's 18, and
grow with the operating system text scale.

File > Add File to Library and Ctrl+I now open the same audio picker rather than
the XML picker. It offers the scanner's extension list (FLAC included), probes
the chosen files off the UI thread and adds them to the open library; a file
already present is not added twice. The paths are remembered in the application
state and re-probed on the next launch. No file is copied, renamed or tagged,
and Import Library still opens the library XML file. This overlay is provisional;
see the internal library format decision notes.

A second launch of the application focuses the window that is already open and
exits, rather than opening another instance: one named mutex per interactive
session.

With Show Menu Bar on (the default), the bar stays visible and Alt moves the
keyboard onto it and back to the table. With it off, the bar is hidden and Alt
shows it for the session, so the menu is always recoverable.
When the bar has keyboard focus, mnemonic letters are underlined across the
headings. A letter opens its menu without needing to keep Alt held down.
Settings uses N (Setti**n**gs), since Store already uses S. Escape leaves the
menu and clears its cues. Keyboard-opened panels align with their headings.
The native build, application/all-target lint and formatting checks passed;
focus cues, plain-letter View activation and clearing on Escape were checked
in the running preview. Raw captures are local and Git-ignored.

When a track reaches its end, the play date is stamped with that moment and the
play count moves up by one, and the smart playlists are recomputed. That is the
reference desktop behaviour for a finished track, recorded in the internal
research ledger; the memberships on screen are the ones Eternal's rules produce
rather than the ones the imported file happened to cache.

## Desktop baseline and current limits

The first shell follows Eternal's broad desktop arrangement: transport/volume
strip, central display, search, playlist sidebar, view title/summary and the
library table. Exact reference geometry and module observations remain in the
internal research record; the installed artifact identity was separately verified.
The screenshot/accessibility reading corroborates one state, not every option.

Colors, dimensions, standard Slint widgets, source list, native import picker,
search matching and interactions are provisional. This is not a pixel-parity
claim. No third-party artwork is embedded. Exact theme tokens, menus, broader
keyboard interactions, column sorting, alternate library views, editable metadata,
persistent application state and packaging remain open. Music currently browses
all imported tracks; media-specific source routing is a follow-up. Smart Playlist
compatibility findings remain authoritative.

Slint is pinned to cached version 1.18.1; its licensing remains separate from
Eternal's source license. Review the applicable Slint license and dependency notices
before distributing a packaged build.

See [versioning](versioning.md) for preview versus release-candidate tags.

Help > About Eternal is theme-aware and shows the package version, short Git
commit, source date and whether the build is a development or release build.
A modified tracked worktree is called out explicitly. The About surface uses
the active theme accent and ink colours, and draws the chevron paths from those
roles rather than switching between fixed light and dark logo images.

Preferences > Album titles > “Show release year” controls the year appended to
the Get Info album title. The explicit Year field stays visible and editable.


Validation and exact milestone scope are recorded in the internal milestone
notes. The native desktop build, all 91 native-enabled workspace tests,
formatting and the locked offline all-target check passed. Computer Use verified
import, browsing/search, failed-import recovery, playback transport and the
corrected seek tracking. Exact visual parity remains open.

Preview.2 embeds the existing Eternal mark in the window and Windows executable,
and separates the layout from theme tokens. The original preview scope above is
otherwise unchanged.

The appearance catalogue now offers Eternal Light, Eternal Dark and Millennium
from Settings > Appearance and Edit > Preferences. The menu ticks the active
theme. The Preferences filter is browse-only; selecting a theme applies it
immediately, and a selected theme remains active when the filter hides it. The
panel includes a decorative, non-interactive mini-player specimen. Existing
state files migrate to Millennium; new installations start on Eternal Light.
Cross-device appearance sync remains future work.

Post-preview.2 playback reliability check (2026-10-18): all 94 native-enabled
workspace tests pass, including unreadable-queue termination, recovery, skipping
and simulated output-open/write failures. Computer Use observed a deliberately
invalid local audio file producing a visible status-bar error while Play remained
available. This synthetic fixture is private and is not reference parity evidence.

The track activation comparison adds double-click and Enter to start a song,
with Space toggling transport when the table is focused. Single-click only
selects. These bounded gestures were checked in the internal research record;
queue construction and broader interactions retain the limitations above.

The empty-search transport correction keeps an active queue's controls
available even when no visible songs match the query.

The library a machine last opened is remembered, in a small per-user state file
(`%APPDATA%\Eternal\state.plist`), together with the selected source and the
window size. A launch without arguments reopens that library automatically
instead of starting empty, and an explicit path argument still wins. The library
itself is not copied and no second library format is introduced: the state file
only records *where* it is, which keeps library XML the canonical format per the
internal format decision. The state is written when an
import succeeds, so a crash does not lose it. A library that has since moved is
not "recovered" silently — the launch behaves as if nothing was remembered.

Window size and position are stored in **logical** pixels. The logical size is
the same size on any display, so a window remembered on one display is not
blown up on another; the window is given the size in physical pixels, which is
what the window manager applies exactly. A size that does not fit the work
area of the display the window opens on is reduced to it, and a position that
no longer falls on a display is moved back onto one. The process is made
per-monitor DPI aware before the first window exists, because without that the
window manager scales the sizes the application asks for and a size that fits
the display becomes larger than the display.

The size is applied **after** the window is mapped. A size asked for before
that is dropped, and the window comes up at the smallest size its contents
allow, which is the half-size window the original never had.

## Library presentations

The source bar now switches between Songs (full-library table, without the
playlist sidebar/header) and Playlists (the retained source and its table).
Albums, Artists and Genres are disabled pending their real grouped views.
The selected presentation is remembered across launches. Keyboard arrows on a
view tab switch between the implemented presentations; Down or Escape returns
to the song table, and Alt still reaches the menu bar. Switching between Songs
and the active playlist retains their separate selected row and vertical scroll
for the session, provided their ordered rows still match. Changed source/order/
filter results start without a stale selection. Horizontal scroll, every
playlist's individual position and position persistence across restart remain
open. See the internal library-views and queue-menu notes.

Raw screenshots and capture records stay local and Git-ignored, per the owner's
privacy requirement. They are not part of the published repository.

## Context menus

Right-clicking a song opens a menu over the table, placed at the pointer and
dismissed by a click elsewhere or by Escape. It offers only entries that work:
**Play**, **Get Info**, **Show in Windows Explorer**, **Convert to FLAC…**,
**Get Album Artwork**, **Copy Song Details**, **Delete…**, and **Tick/Untick
Song**. The reference lists more - Play Next, Add to Up Next, Ratings and Add to
Playlist submenus - and those are absent rather than greyed, because the queue
cannot insert yet and a greyed entry teaches nothing.

Right-clicking the Now Playing cover offers **Copy Cover Art**, which puts the
picture on the clipboard as a bitmap so it can be pasted into a document or an
editor, and **Show in Windows Explorer**.

The column-header menu is not built: it needs a column model the table does not
have yet.

## The player bar

The strip above the library holds the transport, the volume, the display and the
search field. At normal text size the display is 68 px tall, with 32 px
transport targets, a 64 × 32 px play/pause pill and larger star and mode targets;
the strip grows with the operating system text scale. The primary play/pause
action is a filled pill using the current
track's artwork accent; the theme accent is the idle, missing-artwork and
failed-extraction fallback. The pill keeps its artwork colour while paused and
does not follow album browsing. **Shuffle and repeat are stacked in a column at
the display's right**, so both are visible at once without widening the strip,
and the queue control sits to their right before the search field. Repeat shows
off, all and one by tint and a small `1`, and its label says which state it is in.
The display's metadata row includes the current song's five-star rating; a click
on a star writes the rating through the same host-authoritative path as the
library table. It is hidden for a CD and in the compact player, where the track
table and context menu remain available.

Converting something already in the library does not start at a file dialog:
**File > Convert Audio Files** queues the highlighted song, or the song that is
playing when nothing is highlighted, and the panel offers **Add Selected Song**
for the same thing while it is open.

## The corner cover

The bottom of the source list shows what is playing: the artwork and a
"NOW PLAYING" label, as the original does. It appears only while a track is
loaded, so an empty frame never reads as a failed load. A track with no embedded
cover shows the drawn stand-in rather than a blank square.

Double-clicking the cover opens it full-window on a dark backdrop at the largest
size that fits; a click anywhere, or Escape, puts it back. This is the original's
behaviour, and it is the only way to see a cover at full size without leaving the
library.

## Track information

Select a song, then use File > Get Info or Ctrl+Shift+I. The Get Info preview
shows Summary, Info and Artwork, with Previous/Next
navigation through the current view. It is explicitly view-only: editing and
artwork changes are disabled, and OK/Cancel close without saving metadata.
Unsupported tabs stay disabled. A close request dismisses the panel before the
application; Escape returns to the library. This uses an in-window modal rather
than the reference's separate dialog.

### Native FLAC import verification (2026-10-23)

On build `5d40df0`, File > Add File to Library successfully added an owner-selected
24-bit/96 kHz stereo FLAC from the standard Windows Music folder. Songs search
showed the original XML-imported MP3 and the distinct added FLAC, with its album
tag and duration. Restarting Eternal restored the FLAC from saved added-file
references. No reference operation or music-file modification was required. This
bounded success does not reproduce or explain the owner's earlier failed attempt.
Raw paths and captures are not committed.

On Windows, dropping files, folders or archives from Explorer now reaches the
same import path through Eternal's OLE `IDropTarget`; source files are not moved
or deleted. Other platforms still have no external drop bridge. Individual-file
imports can also lack classification flags required by Smart Playlist rules
(observed Media
Kind, Podcast and Checked unknown diagnostics); affected playlists retain cached
membership instead of proving admission of the new file. Check Songs rather
than assuming a new file will appear in Recently Added. Classification defaults
and refresh semantics need evidence-led follow-up. Import failure details also
need clearer user-facing reporting; do not label all failed probes corrupt audio.

### Import / Convert panel

File > Import / Convert now offers background file conversion with five fixed
encoder presets, an explicit output folder, optional library insertion and
stop-after-current. Its Audio CD page inspects drives; extraction remains disabled
until verified with a real disc. Converted copies currently omit embedded artwork.
See the internal conversion and CD import validation notes.

## One-command Windows build

From the repository root, use `./scripts/build.ps1 -Offline`. Add `-Check` to run
format, workspace clippy and tests; add `-Run` to launch the resulting desktop
preview, or `-Release` for a release build. Example:

```powershell
./scripts/build.ps1 -Offline -Check -Run
```

The script uses the configured Rust environment and FFmpeg location, stages the
runtime DLLs and fails if a step fails. Close Eternal before rebuilding its
executable. It does not terminate applications. `-FfmpegBin` overrides the runtime
tool location; the FFmpeg development installation must still match the Cargo
configuration. Linux/macOS build setup remains separate.
