# Android Auto

Status: the legacy Media3 browse path is implemented and was observed in the
Android Auto Desktop Head Unit. The 2026-12-13 real-car run selected that path:
artists opened straight into their first song and no artwork appeared. Containers
are now browse-only with explicit play rows, and legacy artwork goes through the
read-only `CarArtworkProvider`. The Car App Library templated browse layer was
added on 2026-11-14; its real-car runtime acceptance is still pending. The
forced-CAL debug overlay was removed after the 2026-11-17 real-car observation:
the head unit showed a media session but no launchable Eternal app. Debug and
release builds now retain both the legacy Media3 browse services and the Car
App Library service for the next A/B comparison. The phone APK `0.1.105` is
prepared for the test handset without clearing data. Real-car and Bluetooth-switch
acceptance remains pending.

## Architecture

Android Auto uses the phone's existing playback service. There is no car-side
Eternal install and no second player:

- `PlaybackService` remains a Media3 `MediaLibraryService` and owns the
  `MediaLibrarySession`. It is the playback, voice and legacy browse fallback.
- `AndroidAutoService` is a Car App Library `CarAppService` with category
  `androidx.car.app.category.MEDIA`. It supplies `TabTemplate` and
  `SectionedItemTemplate` screens: Albums, Artists and Playlists grids, a More
  list for Songs and Recently played, track lists, and a
  `MediaPlaybackTemplate`.
- The templated car controller is bound to `PlaybackService`; a private
  `GET_PLATFORM_TOKEN` session command exposes the Media3 platform token to the
  car `MediaPlaybackManager`. Playback does not create a second player.
- The manifest declares `androidx.media3.session.MediaLibraryService`,
  `androidx.media3.session.MediaSessionService`, `android.media.browse.MediaBrowserService`
  and the Car App Library service, plus the
  automotive app metadata pointing at `res/xml/automotive_app_desc.xml`.
- `CarMediaLibrary` builds the browse tree from the same last-catalog cache and
  app-owned offline imports used by the phone UI. Songs, Albums, Artists and
  Playlists are exposed.
- **Containers are browsable only.** Albums, artists and playlists set
  `isPlayable(false)`. Tapping one opens its contents instead of starting the
  first song, which was the real-car 2026-12-13 defect. Each contents list
  begins with an explicit `play:` row ("Play album", "Play artist", "Play
  playlist", "Play all") that resolves to the container's ordered queue. Voice
  and a direct controller play request still resolve through `playableItems`.
- Recently played is projected from the same host-scoped `RecentPlayStore` used
  by the phone Home surface. It is profile-scoped, limited to the current host
  plus local imports, and opens as a browse list rather than starting playback
  on the folder itself.
- Selecting a container resolves it into ordered track items before playback.
  Items that already carry a URI, such as the phone's existing queue, pass
  through unchanged.
- Audio continues through the existing authenticated data source. Bearer
  credentials stay in request headers; they are never placed in media IDs or
  artwork URIs.
- **Legacy browse artwork uses `CarArtworkProvider`.** The car fetches artwork
  itself, so neither a host HTTP URL (needs the bearer token) nor an
  app-private file is readable to it. `CarMediaLibrary` now assigns a
  `content://<applicationId>.carartwork/<trackId>?w=<width>` URI. The
  read-only provider fetches through the authenticated client, clamps the width
  to 64..512, rejects bodies over 4 MiB, and unlinks its temporary file after
  opening the descriptor. Access is limited by caller uid to the Android Auto,
  the car projection host, automotive OS and system-UI packages; an unrelated
  package cannot read a guessed track id. There is no bearer token in the URI
  and no new writable surface.
- Car App Library templates carry artwork bitmaps loaded by `CarArtworkLoader`
  from the authenticated source. Grid covers load at 320 px and track-list
  thumbnails at 160 px so the host is not scaling a small bitmap up to a car
  tile. The host never needs the desktop bearer token, and no token is embedded
  in a car URI.
- The service accepts the Eternal package, Android Auto's projection package,
  Automotive OS media packages and Media3-trusted controllers. Other packages
  are refused before a session is returned.
- Android Auto's legacy browser uses the generic
  `android.media.browse.MediaBrowserService` binder and presents the synthetic
  package `android.media.session.MediaController` with uid -1. The binder is
  gated by the real caller UID in `onBind`; the authorized legacy browser is
  then allowed through the library callbacks. This avoids trusting the
  synthetic name while still supporting the legacy car path.

## Verification observed

Environment: physical test phone (Android 16, SDK 36), Android Auto
`18.0.664264-release` and Desktop Head Unit `2.0-windows`. Android Auto's
developer setting **Unknown sources** was enabled for this development APK.

- `:app:assembleDebug` succeeds with the Car App Library dependency.
- The merged manifest contains the automotive metadata, the legacy service
  actions, and `AndroidAutoService` with the MEDIA category.
- The Car App Library build was installed on the physical test phone. The DHU started
  its head-unit server and connected, but remained on **Waiting for phone**;
  template browse and playback have not yet been accepted at runtime.
- Real-car observation, 2026-11-17, test handset with Android `0.1.104` and the
  forced-CAL debug overlay: Android Auto showed Eternal in its media surface,
  but selecting it produced the system toast **"Eternal opened on phone"** and
  no Car App Library grid. The media session was present; the templated car UI
  was not. This is not acceptance. The next diagnostic is to restore the legacy
  MediaLibrary/MediaBrowser services alongside the Car App Library service and
  compare which surface the head unit chooses.
- The previous legacy Media3 checks below were observed before the templated
  service was added.
- A debug-only `MediaBrowser` probe previously observed the root ID
  `eternal-root`, four browsable categories, an album page, 13 playlists and an
  album resolving to 15 playable queue items. The probe was removed.
- In the connected Desktop Head Unit, Eternal appeared as the media source and
  opened to **Albums, Artists, Playlists and More**.
- Opening an album showed its ordered tracks. Playing an album produced the
  Android Auto now-playing screen with artwork, title, artist, seek position and
  transport, queue, shuffle and repeat controls.
- The observed playback was the album's first track; the DHU moved from
  `0:02` of `6:15` while the screen was open.
- **More -> Recently played** showed the current host's recent tracks in
  order, with title and artist, and opening the folder no longer started the
  first track automatically.
- Albums, Artists and Playlists remain the primary car tabs; Songs and
  Recently played stay under More instead of displacing the main categories.
- Real-car feedback on 2026-12-13: selecting an artist started its first song,
  no artwork appeared, and there was no album view. The code showed the legacy
  Media3 tree, not the Car App Library grid: artist/album/playlist nodes were
  marked playable, and `artworkUri` pointed at the bearer-protected host URL.
  Containers are now browse-only, contents carry explicit play rows, and the
  provider above supplies artwork.
- Local unit tests cover the artwork caller allowlist, width clamp and the
  `play:` container ids. Real-car re-acceptance is pending and needs a build
  installed on the test handset.
- Driving-state menu changes are a host restriction, not an app setting:
  Android Auto/`CarUxRestrictions` intentionally blocks some interaction while
  moving. Eternal must not try to defeat it; the browse tree is kept shallow
  and voice search stays available instead.

The repository's existing `androidTest` source set has unrelated stale call
signatures and does not compile, so no new instrumented test was left behind.
Bluetooth switching against a physical head unit remains unverified.

## Theme and accessibility

Android Auto owns the rendered UI. Its design system uses a black/grayscale
surface and the car accent, with the car's own day/night mode; it is independent
of the phone theme. The Eternal Light/Dark/Millennium palettes, fonts and lava
field do not carry into the car, and there is no template hook for an app-drawn
background image or a forced dark surface. Car App Library does expose
`CarColor` icon tinting, so the car tabs carry a day/night Eternal teal accent
where the host accepts it; host contrast rules can still override it. Do not add
a car theme picker that the host cannot honour.

A static lava backdrop cannot be projected into the Android Auto browse or Now
Playing canvas through the Car App Library template APIs. Other media apps are
vivid because the host renders their templates, artwork and transport, not
because they draw a custom car background. Eternal matches that structure with
tabs, cover-art grids, artwork-bearing track lists and the host's
artwork-derived Now Playing backdrop. A fully app-drawn lava surface
would require an Automotive OS activity, which is a separate car-side app
rather than phone-projected Android Auto.

What carries the user's identity and preferences is content: the same paired
library, album/artist identity, playlists, queue and artwork. The album artwork
also drives the car's now-playing backdrop. The next personalization pass should
project Recently Played/Continue Listening and any favourites state into the
browse tree.

For driver accessibility, keep the car surface deliberately shallow and
content-first:

- no destructive, editing, management or setup actions in the car;
- no Info, Lyrics or Credits panels; those remain phone/TV surfaces and would
  add reading depth that is unsuitable while driving;
- short titles and subtitles, with metadata that is legible at a glance;
- only system-rendered templates and transport controls, never custom gestures;
- voice search and the car's own large touch targets;
- a short path to the current queue and playlists;
- no extra confirmation dialogs for ordinary playback.

### Playback template layout

The car host decides the Now Playing composition: artwork side, text side,
seek/control positions and spacing. Eternal cannot move the artwork from right
to left, or reproduce the TV panel, through Media3 metadata or a media-session
extra. The DHU used for this pass (DHU 2.0-windows, Android Auto
18.0.664264-release) places the artwork on the right; newer Android Auto
layouts may differ. Do not pre-composite the TV layout into the artwork as a
workaround: it would shrink the real cover, mislead the host's accessibility
tree and look wrong on head units with a different template.

What we can align is the content and the artwork-derived treatment: square,
uncropped cover art, the same title/artist/album ordering, the same queue,
shuffle/repeat and artwork-tinted transport controls. The host supplies the
backdrop and the accent; Eternal supplies the media and metadata.

## Limits

- Eternal does not draw a free-form car UI. Car App Library renders the
  templated grids, lists and player from Eternal's templates and Media3
  metadata. The host still owns spacing, the artwork side, colours and the
  driving-state restrictions.
- Car App Library template media is still a beta host path. Older or
  non-template hosts fall back to the legacy Media3 browse tree.
- Offline browsing works from the cached catalog, but playback still needs the
  paired desktop or an app-owned local file.
- Voice-result ranking is not yet projected into the car tree.
- Album and artist identity remains the metadata-derived identity used by the
  phone, not a new durable car identity.
- The browse snapshot may be up to 30 seconds old while the service is warm.

## Next acceptance

1. Resolve the DHU **Waiting for phone** state and accept the templated
   Album/Artist/Playlist grids, track lists and MediaPlaybackTemplate.
2. Connect the real car over USB and repeat the browse/playback check there.
3. Record a real phone-to-car Bluetooth pairing and audio-switch result.
4. Confirm the release-signing and Play Store media-app path does not require
   the development-only Unknown sources setting.
5. Add instrumented browse/playback coverage once the existing Android test
   source set is repaired.
- **No phone activity as the session activity (2026-12-14).** `PlaybackService`
  used the phone `MainActivity` as the Media3 session activity. Android Auto
  uses that intent when the media tile is tapped: a non-car activity is refused
  with "Eternal not available while driving" (and earlier "Eternal opened on
  phone"), while the media session itself is driver-safe. The session activity
  remains omitted so the car opens its own media browse surface, matching
  the media app. Real-car verification is pending. If the tile is still
  blocked, the next suspect is the Car App Library `template` declaration,
  which can be removed to keep the app classified as a legacy media app.
- **Phone media panel tap restored (2026-12-15).** Omitting the session activity
  also cleared the notification content intent, so tapping the lock-screen or
  quick-settings media panel did nothing. `PhoneMediaNotificationProvider`
  wraps the default Media3 notification provider and sets the content intent
  back to the `MainActivity` open-player intent. System UI media controls read
  that notification intent to enter the app, while Android Auto keeps seeing
  no session activity.
