# Plugins

A plugin is an Android app that gives Tvio rows of titles: what someone is part way through
on a media server, what's new in a library, a playlist. Tvio draws the rows like its own,
and pressing OK on a title opens whatever the plugin says.

Nothing from a plugin appears until the user switches it on in **Settings, Plugins**.
Switching it off takes its rows away again.

## Without a plugin

Many streaming apps already publish what you're watching to Android's **Watch Next** list.
Tvio shows that in its **Continue watching** row, with no plugin needed. Plugins are for
everything else: services without an Android TV app that publishes there, media servers on
your own network, and rows that aren't about resuming.

## Trying one

There are two plugins in [plugins/](../plugins):

- [Watched Lately](../plugins/watched-lately) shows what you were part way through on Plex,
  Jellyfin, Emby, Kodi and Stremio, with what comes next and, if switched on, what's newly
  added. It's a full plugin, with its own set-up screen, and the one to read for signing in
  to a service and opening its app.
- [Sample library](../plugins/sample) offers two rows of made-up titles. It's the one to
  copy from.

```sh
cargo xtask plugin                       # builds both into out/
cargo xtask plugin sample                # or just one
cargo xtask tv -s emulator-5554 plugin   # builds them and installs them on that device
```

CI builds them as well and keeps the APKs with each run. In Tvio, open **Settings, Plugins**
and switch one on.

## What a plugin provides

One content provider, exported, that answers to the action `app.tvio.action.PLUGIN`:

```xml
<provider
    android:name=".Library"
    android:authorities="com.example.myplugin"
    android:exported="true">
    <intent-filter>
        <action android:name="app.tvio.action.PLUGIN" />
    </intent-filter>
    <!-- One line about the plugin: text, or a string resource. -->
    <meta-data android:name="app.tvio.plugin.about" android:resource="@string/about" />
    <!-- Optional: a screen of the plugin's own, such as for signing in. -->
    <meta-data android:name="app.tvio.plugin.setup" android:value=".Setup" />
</provider>
```

Tvio lists the plugin under the app's own name. It asks the provider for two things:

**`content://<authority>/rows`**, one line per row, in the order to show them:

| Column | |
|---|---|
| `id` | Stays the same for the same row, so the user's placement of it is kept. |
| `title` | Shown above the row. |
| `style` | `spotlight` asks for the row to be shown large; anything else, or nothing, for an ordinary row. |

**`content://<authority>/rows/<id>/items`**, one line per title:

| Column | |
|---|---|
| `id` | Stays the same for the same title, so focus stays on it when the row changes. |
| `title` | The title's name. |
| `detail` | A short line under it, such as `S2 E4 · Drama` or `42 min left`. |
| `progress` | How much has been watched, from 0 to 1, or null. |
| `poster` | A 16:9 picture: an `https` address, or a `content` address from the plugin's own provider. |
| `intent` | What OK opens: an address made with `Intent.toUri(Intent.URI_INTENT_SCHEME)`. |
| `summary` | A few sentences, shown beside a spotlight. |

The Halo layout shows more about each title. These columns are for it, and all of them can
be left out, or left empty where there is nothing to say:

| Column | |
|---|---|
| `tall` | An upright poster, 2:3, from the same places as `poster`. Without it, `poster` is cropped. |
| `art` | A wide picture without writing on it, whose colours light the room. |
| `code` | Which episode, such as `S02·E15`. |
| `episode` | The episode's own name. |
| `tags` | A few words with `|` between them, such as `2024|Drama|PG`. |
| `length` | How long it runs, in seconds. |
| `position` | How far in it was left, in seconds. |

When anything changes, call `getContext().getContentResolver().notifyChange(uri, null)` on
any address under your authority, and Tvio asks again while it is showing. Tvio also asks
each time it comes back to the front.

[Library.java](../plugins/sample/java/app/tvio/sample/Library.java) does all of this in
under 200 lines.

## A set-up screen

A plugin that needs something from the user first, such as a sign-in, names one of its
activities in `app.tvio.plugin.setup`. Tvio then shows **Set up** and the plugin's name
under its switch, and opens that activity. A name starting with a dot is in the plugin's
own package. The activity must be exported and belong to the plugin, or Tvio leaves the
line out.

Until there's anything to show, a good plugin offers one small card that opens the same
screen, as Watched Lately's **Connect a service** does, so the row explains itself.

## Spotlight

A row that asks for a spotlight shows one title large, with the next ones fanned out behind
it and its name, details, summary and progress beside it. It gets one only if the user has
turned on **Spotlight** in Settings, Plugins or Appearance; otherwise it's an ordinary row.
The user can also choose the layout of any one row in **Settings, Rows**.

A spotlight moves only while the user moves through it. Once it comes to rest, Tvio draws
nothing until the next button press, like everywhere else.

## Limits

- Six rows from each plugin, and forty titles in each row.
- Any one value longer than 600 characters is cut short.
- Posters are fetched once and cached; change a poster's address to change the picture.

## Security

- **Answer only Tvio.** The provider has to be exported for Tvio to reach it, so check who
  is asking. `getCallingPackage()` is `app.tvio` for Tvio, or `app.tvio.dev` for its
  development build. The sample returns nothing to anyone else.
- **A plugin can't speak for another.** Tvio writes the plugin's package name into each
  row itself; nothing a plugin returns can change it.
- **Posters** must be `https`/`http` addresses or come from the plugin's own provider. Tvio
  ignores any other address, so a plugin can't point it at other apps' files, or its own.
- **Intents** have any permission grants and selectors removed before Tvio opens them, and
  Tvio won't open its own screens for a plugin.
- **A broken plugin only loses its own rows.** Tvio reads plugins on a thread of their own,
  so a slow one holds up nothing else. It reads them through unstable connections, so one
  that crashes can't take Tvio with it.

## Ideas

[BACKLOG.md](BACKLOG.md) lists what's planned for plugins.
