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

The sample plugin in [plugins/sample](../plugins/sample) offers two rows of made-up titles.

```sh
cargo xtask plugin                  # builds out/tvio-sample-plugin.apk
cargo xtask tv -s emulator-5554 plugin   # builds it and installs it on that device
```

CI builds it as well and keeps the APK with each run. In Tvio, open **Settings, Plugins**
and switch on **Sample library**.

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

When anything changes, call `getContext().getContentResolver().notifyChange(uri, null)` on
any address under your authority, and Tvio asks again while it is showing. Tvio also asks
each time it comes back to the front.

[Library.java](../plugins/sample/java/app/tvio/sample/Library.java) does all of this in
under 200 lines.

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

[BACKLOG.md](BACKLOG.md) lists plugins worth writing, such as Plex through
[Halo](https://github.com/Mansour-J/halo-launcher)'s feed, and Jellyfin.
