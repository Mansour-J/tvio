# Watched Lately

A Tvio plugin that shows what you were part way through on your media servers and apps, in
one row at the top of the home screen, with what comes next in each series in a row beside
it. A third row, **Latest**, shows what's newly added to each library; it's off until you
switch it on in the set-up screen. OK on a title opens it in that service's own app, or
plays it on Kodi.

| Service | Signing in | Part way through | Next up | Latest | OK opens |
|---|---|---|---|---|---|
| Plex | A code at plex.tv/link, or its QR code | Continue Watching hub, or On Deck on older servers | The rest of Continue Watching | Recently Added, with new episodes of a season as the season | Plays it in the Plex app, from where you stopped |
| Jellyfin | Found on the network or by address; Quick Connect, or a password that isn't kept | Resume | Next Up | Latest, with new episodes of a series as the series | The Jellyfin app, at that title |
| Emby | Found on the network or by address; a password that isn't kept | Resume | Next Up | Latest, with new episodes of a series as the series | The Emby app, at that title |
| Kodi | Kodi's address, with the web server's name and password | Films and episodes in progress | The next unwatched episode of shows in progress | Recently added films and episodes | Plays it on that Kodi |
| Stremio | A link to open on the phone, or its QR code | Your library, by when you last watched | | | The Stremio app, at that title |

Stremio has no Latest: its library is only what you saved yourself, and what it streams
comes from its add-ons rather than a library of yours.

Netflix, Disney+, Prime Video and YouTube don't let other apps see what you watch, so they
aren't here. Infuse is only on Apple devices. Those that tell the TV appear in Tvio's own
Continue watching row.

## Using it

1. Install it next to Tvio.
2. In Tvio, open **Settings, Plugins** and switch on **Watched Lately**.
3. Choose **Set up Watched Lately** and connect a service.
4. For the Latest row, choose **Latest row: off** there to switch it on.

If Plex wasn't already running, it can say **Can't Reach Server**: it was asked for the title
before it had found the server. Press OK on **Retry** and it plays from the right place.

## Privacy

- Sign-ins stay on the TV, in the plugin's own files, left out of backups and device
  transfers. Passwords are sent once to sign in and not kept, except Kodi's, which has no
  sign-in of its own.
- It talks to the services you connect, and to nobody else.
- Only Tvio may read its rows. Each card carries a link signed with a key that never leaves
  the plugin, so no other app can make it open something.
- Pictures are fetched with your sign-in only from the server they belong to.

## Building and testing

```sh
cargo xtask plugin watched-lately       # out/tvio-watched-lately.apk
cargo xtask tv plugin watched-lately    # and install it on a TV or emulator
cargo xtask plugin test                 # its checks, on this computer
cargo xtask plugin stand                # stand-in Jellyfin and Kodi servers to try it with
```

`plugin test` runs the parts that talk to each service against stand-ins of them on this
computer: [Tests.java](test/app/tvio/watchedlately/core/Tests.java), and Plex scenario by
scenario in [PlexTests.java](test/app/tvio/watchedlately/core/PlexTests.java). `plugin stand` starts
a stand-in Jellyfin on port 8096 and Kodi on port 8080. From an emulator they're at
`10.0.2.2:8096` and `10.0.2.2:8080`. Jellyfin's Quick Connect approves itself after a few
seconds, or sign in as `demo` with password `demo`.

## How it's built

- [core/](java/app/tvio/watchedlately/core) is plain Java with no Android in it, so all of
  it can be tested on a computer: one class per service, a small JSON reader and HTTP
  client, and [Lately](java/app/tvio/watchedlately/core/Lately.java), which reads every
  account side by side and mixes the results.
- [Library](java/app/tvio/watchedlately/Library.java) is the content provider Tvio reads.
  It answers from what was last read and asks for a fresh read in the background, at most
  once a minute.
- [Setup](java/app/tvio/watchedlately/Setup.java) is the set-up screen, built in code and
  made for the remote.
- [Open](java/app/tvio/watchedlately/Open.java) checks a card's link and opens the title.

It runs on Android 5 and later, like Tvio.
