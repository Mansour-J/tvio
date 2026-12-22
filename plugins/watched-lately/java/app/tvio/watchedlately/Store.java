package app.tvio.watchedlately;

import android.annotation.SuppressLint;
import android.content.Context;
import android.content.pm.PackageManager;
import android.net.Uri;
import android.os.Build;
import android.provider.Settings;
import android.util.Log;

import app.tvio.watchedlately.core.Account;
import app.tvio.watchedlately.core.Accounts;
import app.tvio.watchedlately.core.Http;
import app.tvio.watchedlately.core.Json;
import app.tvio.watchedlately.core.Lately;
import app.tvio.watchedlately.core.Links;
import app.tvio.watchedlately.core.Source;
import app.tvio.watchedlately.core.Title;
import app.tvio.watchedlately.core.Turns;

import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.nio.charset.StandardCharsets;
import java.security.MessageDigest;
import java.security.NoSuchAlgorithmException;
import java.util.List;
import java.util.Map;
import java.util.TimeZone;
import java.util.concurrent.CopyOnWriteArrayList;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

/**
 * Everything the plugin knows, for its provider and its screens: the accounts, and the rows
 * as last read. The rows are kept on disk too, so Tvio has them at once after a restart,
 * and read again in the background when Tvio asks and they are more than a minute old.
 */
final class Store {
    static final String TAG = "WatchedLately";
    static final String AUTHORITY = "app.tvio.watchedlately";
    static final Uri ROWS = Uri.parse("content://" + AUTHORITY + "/rows");
    /** Rows this old are read again when Tvio next asks. */
    private static final long FRESH_MS = 60_000;
    private static final int PICTURE_BYTES = 4 << 20;

    /** Holds only the application's context, which lasts as long as the process anyway. */
    @SuppressLint("StaticFieldLeak")
    private static Store store;

    final Context app;
    final Accounts accounts;
    final Lately lately;
    private final File shownFile;
    private final File pictures;
    private final ExecutorService worker = Executors.newSingleThreadExecutor();
    /** Told after each read, as the setup screen likes to be. */
    private final List<Runnable> listeners = new CopyOnWriteArrayList<>();

    /** What Tvio is shown: the rows, ready to hand over, and where each picture comes from. */
    private Json.Obj shown;
    private final Turns turns = new Turns(FRESH_MS);

    static synchronized Store get(Context c) {
        if (store == null) {
            store = new Store(c.getApplicationContext());
        }
        return store;
    }

    private Store(Context app) {
        this.app = app;
        accounts = new Accounts(new File(app.getFilesDir(), "accounts.json"));
        lately = new Lately(client(app, accounts.install()), new Lately.Places(), TimeZone.getDefault());
        shownFile = new File(app.getFilesDir(), "shown.json");
        pictures = new File(app.getCacheDir(), "pictures");
        shown = load(shownFile);
    }

    private static Source.Client client(Context app, String install) {
        String version = "1";
        try {
            version = app.getPackageManager().getPackageInfo(app.getPackageName(), 0).versionName;
        } catch (PackageManager.NameNotFoundException e) {
            // Our own package is always there.
        }
        // The name the user gave the television, so it is recognisable in a server's list of
        // devices. Read by its key: the constant only arrived in Android 7.1.
        String name = Settings.Global.getString(app.getContentResolver(), "device_name");
        if (name == null || name.trim().isEmpty()) {
            name = Build.MODEL;
        }
        return new Source.Client("Watched Lately", version, name, install);
    }

    synchronized Json.Obj shown() {
        return shown;
    }

    /**
     * Reads every account again, unless that was done a moment ago. {@code changed}: the
     * accounts are not what they were, so a read under way is followed by another.
     */
    void refresh(boolean changed) {
        if (turns.start(System.currentTimeMillis(), changed)) {
            worker.execute(this::read);
        }
    }

    private void read() {
        Json.Obj next;
        try {
            List<Account> all = accounts.all();
            Lately.Rows rows = lately.read(all, accounts.latest());
            Json.Arr read = new Json.Arr();
            for (Account a : all) {
                accounts.addresses(a);
                read.add(a.id);
            }
            next = shape(rows).put("read", read);
        } catch (RuntimeException e) {
            Log.w(TAG, "couldn't read the accounts", e);
            next = null;
        }
        boolean changed;
        synchronized (this) {
            changed = next != null && !rowsOf(next).equals(rowsOf(shown));
            if (next != null) {
                shown = next;
            }
        }
        if (next != null) {
            save(shownFile, next);
        }
        if (changed) {
            app.getContentResolver().notifyChange(ROWS, null);
        }
        for (Runnable r : listeners) {
            r.run();
        }
        tidyPictures();
        if (turns.finish(System.currentTimeMillis())) {
            worker.execute(this::read);
        }
    }

    void listen(Runnable r) {
        listeners.add(r);
    }

    void unlisten(Runnable r) {
        listeners.remove(r);
    }

    /** Forgets the rows, as after an account is added or removed, and reads them again. */
    void changed() {
        refresh(true);
    }

    /** Switches the Latest row on or off. Tvio is told at once, and the rows are read again. */
    void latest(boolean on) {
        accounts.latest(on);
        app.getContentResolver().notifyChange(ROWS, null);
        changed();
    }

    private static String rowsOf(Json.Obj o) {
        return o == null ? "" : o.arr("lately").toString() + o.arr("next") + o.arr("latest");
    }

    private Json.Obj shape(Lately.Rows rows) {
        String key = accounts.key();
        Json.Obj pics = new Json.Obj();
        Json.Obj out = new Json.Obj().put("lately", items(rows.lately, key, pics)).put("next", items(rows.next, key, pics))
                .put("latest", items(rows.latest, key, pics));
        Json.Obj trouble = new Json.Obj();
        for (Map.Entry<String, String> e : rows.trouble.entrySet()) {
            trouble.put(e.getKey(), e.getValue());
        }
        return out.put("pictures", pics).put("trouble", trouble).put("at", System.currentTimeMillis());
    }

    private static Json.Arr items(List<Title> titles, String key, Json.Obj pics) {
        Json.Arr out = new Json.Arr();
        for (Title t : titles) {
            String link = Links.make(t.account.id, t.open);
            out.add(new Json.Obj().put("id", t.id()).put("title", t.name).put("detail", t.detail())
                    .put("progress", t.started() ? t.progress : null).put("picture", picture(t, t.picture, pics))
                    .put("tall", picture(t, t.tall, pics)).put("code", t.code()).put("episode", t.episodeName)
                    .put("tags", t.tags()).put("length", t.length).put("at", t.at)
                    .put("link", link).put("sig", Links.sign(key, link)).put("summary", t.about()));
        }
        return out;
    }

    /** Notes where a picture comes from, and returns the name it is asked for by. */
    private static String picture(Title t, String url, Json.Obj pics) {
        if (url.isEmpty()) {
            return "";
        }
        String name = hash(t.account.id + "\n" + url);
        pics.put(name, new Json.Obj().put("account", t.account.id).put("url", url));
        return name;
    }

    /**
     * A picture, fetched once and kept in the cache. Only a picture on the account's own
     * server is fetched with the account's sign-in; anything else is fetched as anybody.
     */
    File picture(String id) throws IOException {
        if (!id.matches("[0-9a-f]{40}")) {
            throw new IOException("no such picture");
        }
        File f = new File(pictures, id);
        if (f.isFile() && f.length() > 0) {
            return f;
        }
        Json.Obj p = shown().obj("pictures").obj(id);
        String url = p.str("url");
        Account a = accounts.find(p.str("account"));
        if (url.isEmpty() || a == null || !(url.startsWith("https://") || url.startsWith("http://"))) {
            throw new IOException("no such picture");
        }
        Http.Ask ask = Http.get(url).header("Accept", "image/*");
        if (a.owns(url)) {
            ask.headers(lately.source(a.service).pictureHeaders(a));
        }
        byte[] b = ask.bytes();
        if (b.length == 0 || b.length > PICTURE_BYTES) {
            throw new IOException("not a picture");
        }
        if (!pictures.isDirectory() && !pictures.mkdirs()) {
            throw new IOException("no room for pictures");
        }
        File temp = new File(pictures, id + ".new");
        try (OutputStream out = new FileOutputStream(temp)) {
            out.write(b);
        }
        if (!temp.renameTo(f)) {
            throw new IOException("couldn't keep the picture");
        }
        return f;
    }

    /** Pictures no longer shown, and anything older than a week, go. */
    void tidyPictures() {
        File[] all = pictures.listFiles();
        if (all == null) {
            return;
        }
        Json.Obj now = shown().obj("pictures");
        long old = System.currentTimeMillis() - 7L * 24 * 3600 * 1000;
        for (File f : all) {
            if (!now.has(f.getName()) || f.lastModified() < old) {
                if (!f.delete()) {
                    Log.w(TAG, "couldn't remove " + f.getName());
                }
            }
        }
    }

    void forget(String accountId) {
        accounts.remove(accountId);
        changed();
    }

    static String hash(String s) {
        try {
            byte[] d = MessageDigest.getInstance("SHA-1").digest(s.getBytes(StandardCharsets.UTF_8));
            StringBuilder b = new StringBuilder();
            for (byte x : d) {
                b.append(String.format("%02x", x & 0xff));
            }
            return b.toString();
        } catch (NoSuchAlgorithmException e) {
            throw new IllegalStateException(e);
        }
    }

    private static Json.Obj load(File f) {
        if (!f.isFile()) {
            return new Json.Obj();
        }
        try (InputStream in = new FileInputStream(f)) {
            return Json.object(new String(Http.read(in, Http.MOST), StandardCharsets.UTF_8));
        } catch (IOException | Json.Bad e) {
            return new Json.Obj();
        }
    }

    private static void save(File f, Json.Obj o) {
        File temp = new File(f.getPath() + ".new");
        try (OutputStream out = new FileOutputStream(temp)) {
            out.write(Json.write(o).getBytes(StandardCharsets.UTF_8));
        } catch (IOException e) {
            Log.w(TAG, "couldn't keep the rows", e);
            return;
        }
        if (!temp.renameTo(f)) {
            Log.w(TAG, "couldn't keep the rows");
        }
    }
}
