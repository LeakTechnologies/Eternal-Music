# Android TV

Status: exploratory Android TV client in the shared Eternal APK. The source now
includes library browsing, album/artist detail, external artist profiles with
portraits, settings, in-place updates and a full player. Hardware acceptance of
the latest source build is still pending; do not claim TV parity or release
readiness from source alone.

## Surface and scope

- A separate `TvMainActivity` is reachable from Android TV's leanback launcher.
  The phone `MainActivity` and its touch UI are unchanged.
- The TV shell reuses `MainScreenViewModel`, `Discovery`, `SyncClient`,
  `MediaController` and `PlaybackService`; it does not create a second catalog,
  player or library authority.
- Home is a set of horizontal shelves: Most Played Artists, Most Played Albums
  and Playlists. D-pad browsing covers Albums, Artists, Songs and Playlists.
  Album, artist and playlist cards open detail screens rather than starting
  playback immediately; Play and Shuffle live in those screens.
- Playlist membership comes from the host in its stored order. A playlist with
  no custom cover uses a generated mosaic of member artwork (or a playlist glyph
  when empty), never a missing-art tile. `cover_track_id` is carried in the
  protocol for a future custom-cover picker; the generated cover remains the
  default.
- The shared `AccessibleTheme` pass also normalises the TV palette roles because
  TV activities use the same `EternalTheme` resolver; D-pad focus and card
  sizing stay TV-specific.
- The full player uses the blurred artwork backdrop, palette-derived accent,
  squared-off missing-art fallback and a compact technical line. It exposes
  shuffle, repeat, queue, previous/play/next, seek progress and close. The seek
  bar owns left/right only while focused; up/down leave it for the rest of the
  controls, and holding left/right scrubs continuously.
- The 88 dp mini-player uses the same active-mode blip beneath shuffle and
  repeat as the full player.
- Player titles are rendered white with the existing artwork-derived shadow, so
  a mid-grey cover cannot drag the title into the background. Artist, album and
  secondary metadata keep their palette-aware ink.
- Album and artist detail open with Play focused rather than Back. Artist
  biography is not drawn when no biography is available; the About surface is
  hidden instead of exposing provider configuration errors.
- Detail navigation keeps a back stack, and grid/detail scroll positions are
  restored when returning. Returning from an album opened inside an artist
  restores that artist page rather than the top-level artist grid.
- Artist detail uses small, plain `Albums` and `Songs` labels at the top of their
  sections, without sticky dark bars. The album cards share the available row
  width, and their artwork grows with the card instead of leaving narrow cards
  separated by oversized gaps. Album titles remain one line; the focused title
  scrolls when it does not fit rather than splitting inside a word. The
  album-title marquee draws the measured glyphs directly at the animated offset
  instead of moving a cached text texture, which avoids the shimmer/aliasing
  seen on the TV display.
- The artist page uses its portrait/backdrop as a subdued animated lava field
  behind the content, under the contrast scrim. Library list/grid, Home, pairing,
  connecting, offline and status surfaces use a separate dark theme-derived lava
  field; Settings stays flat, and the full player and player bar keep their
  existing lava treatment.
- Context actions open as a right-side list with an icon and label per row,
  plus a titled header and close control. They are not a stack of pill buttons;
  focus is a row highlight.
- The full player owns a separate focus requester from the library content, and
  takes focus after its slide. The play button remains focusable while the
  stream prepares (clicks are ignored until ready) so initial focus never lands
  on a disabled control. Collapsed player navigation is explicit: header down
  to artist links, artist links down to album, album down to seek, seek down to
  Play, transport down to the panel handle, and the panel handle up to Play.
  Artist links and album remain independently focusable. The Info/Lyrics/Credits
  panel starts on its selected tab, wires tab left/right/up explicitly, and its
  close arrow moves down to the selected tab. Closing the panel restores focus
  to the panel handle; closing Up Next restores it to the queue button. D-pad
  validation on the Hisense remains required before calling this accepted.
- TV section, collection and rail headers use compact type and padding. The
  Albums grid is sized so its second row keeps artist names visible rather than
  spending the viewport on the title band.
- Artist portraits update the visible library cards after a detail refresh; an
  unavailable portrait falls back to the artist's album artwork, and only a
  genuinely missing album image uses the neutral artist placeholder.
- A streamed track's play is posted back to the host after five seconds. The
  desktop applies it as a completed play, refreshes smart playlists and saves
  the library, so its play count changes while the TV continues playing.
- Semicolon-separated performer tags are split for the Artists index while the
  underlying tag is left untouched.
- Settings owns the host address and connection state; the library header only
  shows a connection blip. Font choice and connection details persist in
  SharedPreferences. A confirmed drop shows one transient overlay notice and
  does not repeat on each reconnect attempt; browsing no longer carries a
  persistent offline banner.
- Pairing uses the existing six-digit desktop code and LAN discovery, with a
  manual address fallback for a remote's on-screen keyboard.

## Backdrop treatment

- The full player is the only continuously animated surface. It uses eight
  artwork-derived tones in a normalized Gaussian field; the centres have wide
  independent drift paths so dark and light tones travel across the frame
  instead of owning fixed corners.
- Every animated TV lava centre is capped to a subdued luminance before it
  reaches the shader. Bright or white artwork tones are pulled toward the page
  background, while normal coloured tones keep their hue. The artist page
  prefers the portrait palette over a wide backdrop photo, and the mini-player
  field uses only artwork colours rather than the page background or a white
  highlight. This keeps the field artwork-coloured and prevents a white wash
  behind text.
- The 88 dp mini-player field is rendered at 960×108, matching the strip
  aspect instead of squeezing a 16:9 surface into a short bar. It runs at about
  one-third of the full-player time scale and dims the artwork colours by a
  further quarter, so the bar stays calm under the track text. It still pauses
  when the full player is open.
- Album, artist and playlist detail use a calm palette-only wash: the raw
  dominant vibrant, muted and accent tones over the app background. They do not
  upscale an artwork bitmap, use the 4x4 mesh or animate per frame.
- The album detail metadata line is shared with the phone: `songs · duration ·
  year` when the duration is complete, with a disc count retained for multi-disc
  releases. The release year is no longer repeated in parentheses in the album
  title.
- The album header splits a composite album-artist credit into separate
  clickable acts when the track's semicolon-separated performer credits match the
  combined album credit. A normal compilation credit such as `Various Artists`
  stays as one label.
- Foreground contrast is handled with a hue-preserving scrim derived from the
  artwork palette, not a flat black overlay. The player scrim is local to the
  text and seek area; detail pages use a gentler vertical darkening. A
  conservative palette-derived envelope keeps it stable while the player
  centres drift, avoiding a light/dark flicker. The mini-player uses the same
  palette-derived scrim so light titles and secondary metadata stay readable
  over bright covers; artwork and transport controls sit above the scrim.
- The player header switches to dark ink when the artwork's bright peak would
  wash out light text. The former full-width top scrim is removed because it
  produced a flat olive band across the artwork.
- Settings > Library > Album titles controls whether album and player titles
  append the release year. The default is on; the underlying year metadata and
  the album count line are unchanged.

## Voice search

The search pill opens the system recognizer and asks for up to five hypotheses.
On Android 13 and newer the request also biases the recognizer toward the
library's artist names. That is only a hint; the returned transcripts are
resolved against the library before the search panel opens.

Resolution checks artist names first, then album titles, then song titles. The
match is normalised for case, accents, punctuation and separators, then scored
as a whole string and as a word bag. Extra candidate words are discounted so a
short word does not become a longer title by prefix alone. A single clear match
is used when the score is high enough; near-ties leave the transcript alone.
This maps recognizer spellings such as `Le Seraphim` to `Le Sserafim` and
`A spa` or `Espa` to `aespa` without hard-coded artist aliases. If no candidate
is close, the first transcript is searched exactly as before.

Unit coverage is in `VoiceSearchTest`. On-device microphone acceptance for both
names and for an unrelated phrase is still pending.

Choosing Home, Albums, Artists, Songs or Playlists while search is open leaves
search immediately, exactly as Back does; the chosen section is shown and the
first content item regains focus. Search results opened before the switch keep
their existing Back-to-search behaviour.

## Deferred

- Queue editing/reordering, genres and a TV-specific top navigation.
- A newest-releases shelf waits for a catalog `date_added` field so it can sort
  real import dates rather than guessed release years.
- Offline copies, downloads, phone gestures, and remote control of a
  phone or desktop.
- Production signing in CI and end-to-end signed-manifest update acceptance.
  The Settings update path now uses the shared public release-manifest reader;
  provisioning the production key and verifying an actual TV install and reboot
  retention still need hardware acceptance.
- TV-specific visual research or a TV Material dependency. The current shell uses
  standard Compose with explicit focus borders and large type.

## Lyrics panel

The TV Lyrics tab consumes the authenticated host lyrics reply rather than
showing a placeholder. It renders plain and timed documents, uses the same
line/word timing as the phone, highlights the active line and word, applies the
same performer colours when colour-coded lyrics are enabled, keeps the live line
inside a lower reading band so the page follows the song, and seeks to a line
when it is activated with the D-pad. Individual word activation is not exposed
on the TV; the line is the focus target. Performer chips sit in a scrollable
right-hand rail, leaving the wider lyric column for reading. The TV Settings
screen carries the same colour-coded-lyrics preference as the phone. Hardware
validation of focus order, long lines, the rail and seek behavior is pending.

## Hardware acceptance

### 2026-11-20 player-title check

- Installed `0.1.138` (versionCode 139) on the living-room TV.
- Opened a track from search. The full-player title rendered white against the
  artwork palette; artist, album and secondary metadata retained their existing
  palette-aware ink.

### 2026-11-20 targeted check

- Installed `0.1.136` (versionCode 137) on the living-room TV
  (`<TV-NAME>`, `<TV-IP>`) without clearing app data.
- Opened a multi-act album. The header exposed the performers as separate
  artist nodes instead of one combined credit.
- Opened the Lyrics tab for the same track. The performer rail appeared on the
  right with the act pills and member chips.
- This was a targeted regression check, not a full TV acceptance pass.

### 2026-11-16 pass

- Installed `0.1.100` in place on the living-room TV (`<TV-NAME>`,
  `<TV-IP>`) without clearing app data.
- The TV launched to Home, retained the paired catalog and showed its library
  counts; no startup crash appeared in logcat.
- The Lyrics tab now uses the safe-band follow model. Physical verification of
  lyric follow, focus order, long lines and seek behavior remains pending.

### 2026-11-15 pass

- Installed the current `0.1.83` APK in place on the living-room TV
  (`<TV-NAME>`, `<TV-IP>`) without clearing app data.
- The TV carried a pre-TLS session: HTTP routes, `allow_insecure_lan=true` and
  no pinned certificate. The latest app rejects that session rather than sending
  a token over HTTP; the saved session was corrected to the host's pinned HTTPS
  route for this pass.
- The TV then showed `1345 songs, 211 albums`, a green connection state, and
  started playback of `SWEAT` by Kiss Of Life from the desktop host.
- TV lyrics were not part of the 0.1.83 hardware pass. The source now has a
  lyrics panel that consumes the host reply, follows timed lines, renders
  word-synced tokens and seeks on D-pad activation; hardware acceptance was still
  pending at that pass and no TV build had been pushed.
- Still pending for a full pass: a product-level legacy-session migration
  prompt, the complete D-pad/overscan/reboot matrix, and TV-specific playback
  failure acceptance.

1. Install the current debug APK over the existing build with
   `adb install -r`.
2. Confirm the Eternal banner, leanback launcher entry and connection blip.
3. Exercise D-pad focus through the rail, album grid, artist grid, album/artist
   detail, settings, queue and full player; Select opens or plays; Back returns
   one level.
4. Verify overscan, readable type, portrait rendering, blurred backdrops, the
   square CD album frame, square missing-art fallback and the technical line.
5. Verify shuffle, repeat, queue selection, seek, remote transport controls, host
   outage messaging, app relaunch and phone-app regression.
6. Verify a signed release update installs in place with explicit confirmation
   and that pairing, font and display name survive the update and a full reboot.

Focus order, overscan, remote text entry and real TV codec behavior remain
unverified until that run.
