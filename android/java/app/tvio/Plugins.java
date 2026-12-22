package app.tvio;

import android.content.ComponentName;
import android.content.ContentProviderClient;
import android.content.Intent;
import android.content.pm.ActivityInfo;
import android.content.pm.PackageManager;
import android.content.pm.ProviderInfo;
import android.content.pm.ResolveInfo;
import android.database.ContentObserver;
import android.database.Cursor;
import android.net.Uri;
import android.os.Bundle;
import android.os.Handler;
import android.os.HandlerThread;
import android.os.Process;
import android.util.Log;

import java.util.ArrayList;
import java.util.Collections;
import java.util.HashMap;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;

/**
 * Other apps that offer rows of titles. See docs/PLUGINS.md for what a plugin provides.
 *
 * <p>Nothing is asked of a plugin until the user switches it on. Plugins are read on a thread
 * of their own, so a slow one cannot hold up apps or Watch Next, and through unstable
 * clients, so one that crashes cannot take Tvio with it.
 */
final class Plugins {
    /** What a plugin's provider answers to. */
    static final String ACTION = "app.tvio.action.PLUGIN";
    /** Meta-data on the provider: one line about the plugin, as text or a string resource. */
    static final String ABOUT = "app.tvio.plugin.about";
    /**
     * Meta-data on the provider: the plugin's own screen for setting it up, as an activity
     * class name in the plugin's package (".Setup" is short for "package.Setup").
     */
    static final String SETUP = "app.tvio.plugin.setup";

    private static final int ROWS = 6;
    private static final int ITEMS = 40;
    private static final int LONGEST = 600;
    private static final String[] ROW_COLUMNS = {"id", "title", "style"};
    private static final String[] ITEM_COLUMNS =
            {"id", "title", "detail", "progress", "poster", "intent", "summary",
                "tall", "art", "code", "episode", "tags", "length", "position"};

    private static Handler worker;
    /** Installed plugins: package to authority. Only touched on the worker. */
    private static Map<String, String> installed = Collections.emptyMap();
    /** Packages the user has switched on. Only touched on the worker. */
    private static Set<String> enabled = Collections.emptySet();
    /** Each plugin's set-up screen, for those that have one. Replaced whole, never changed. */
    private static volatile Map<String, ComponentName> setups = Collections.emptyMap();
    private static final List<ContentObserver> observers = new ArrayList<>();
    private static boolean showing;

    private static final Runnable find = guarded(Plugins::findNow);
    private static final Runnable rows = guarded(Plugins::rowsNow);

    private Plugins() {}

    static void start() {
        HandlerThread thread = new HandlerThread("tvio-plugins", Process.THREAD_PRIORITY_BACKGROUND);
        thread.start();
        worker = new Handler(thread.getLooper());
        soon(find, 0);
    }

    private static Runnable guarded(Runnable work) {
        return () -> {
            try {
                work.run();
            } catch (RuntimeException e) {
                Log.e(Content.TAG, "plugin trouble, ignored", e);
            }
        };
    }

    private static void soon(Runnable work, long delay) {
        if (worker != null) {
            worker.removeCallbacks(work);
            worker.postDelayed(work, delay);
        }
    }

    /** Apps were installed, updated or removed. */
    static void packagesChanged() {
        soon(find, 700);
    }

    static void shown() {
        worker.post(guarded(() -> {
            showing = true;
            observe();
        }));
        soon(find, 0);
    }

    static void hidden() {
        worker.post(guarded(() -> {
            showing = false;
            observe();
        }));
    }

    /** The plugins the user switched on, one package a line. */
    static void enabled(String packages) {
        Set<String> on = new LinkedHashSet<>();
        for (String p : packages.split("\n")) {
            if (!p.isEmpty()) {
                on.add(p);
            }
        }
        worker.post(guarded(() -> {
            enabled = on;
            observe();
            soon(rows, 0);
        }));
    }

    private static void findNow() {
        PackageManager pm = App.app.getPackageManager();
        List<ResolveInfo> found =
                pm.queryIntentContentProviders(new Intent(ACTION), PackageManager.GET_META_DATA);
        Map<String, String> now = new HashMap<>();
        Map<String, ComponentName> screens = new HashMap<>();
        StringBuilder out = new StringBuilder();
        for (ResolveInfo r : found) {
            ProviderInfo p = r.providerInfo;
            if (p == null || !p.exported || p.authority == null || now.containsKey(p.packageName)
                    || p.packageName.equals(App.app.getPackageName())) {
                continue;
            }
            now.put(p.packageName, p.authority.split(";")[0]);
            ComponentName setup = setup(pm, p);
            if (setup != null) {
                screens.put(p.packageName, setup);
            }
            Content.line(out, p.packageName, p.applicationInfo.loadLabel(pm).toString(), about(pm, p),
                    setup == null ? "" : "setup");
        }
        boolean changed = !now.equals(installed);
        installed = now;
        setups = screens;
        Native.plugins(out.toString());
        if (changed) {
            observe();
        }
        // Whether or not anything was installed, what the plugins have may be new: the user
        // has probably just been watching something. PLUGINS.md promises this.
        soon(rows, 0);
    }

    private static String about(PackageManager pm, ProviderInfo p) {
        Bundle meta = p.metaData;
        if (meta == null) {
            return "";
        }
        Object about = meta.get(ABOUT);
        if (about instanceof Integer) {
            try {
                return pm.getResourcesForApplication(p.applicationInfo).getString((Integer) about);
            } catch (PackageManager.NameNotFoundException | RuntimeException e) {
                return "";
            }
        }
        return about == null ? "" : about.toString();
    }

    /**
     * The plugin's set-up screen, if it names one that is really there: an activity in its own
     * package that other apps may open. A plugin can't use this to send Tvio anywhere else.
     */
    private static ComponentName setup(PackageManager pm, ProviderInfo p) {
        Bundle meta = p.metaData;
        Object name = meta == null ? null : meta.get(SETUP);
        if (!(name instanceof String) || ((String) name).isEmpty()) {
            return null;
        }
        String cls = (String) name;
        if (cls.startsWith(".")) {
            cls = p.packageName + cls;
        }
        ComponentName c = new ComponentName(p.packageName, cls);
        try {
            ActivityInfo a = pm.getActivityInfo(c, 0);
            return a.exported && a.packageName.equals(p.packageName) ? c : null;
        } catch (PackageManager.NameNotFoundException | RuntimeException e) {
            Log.w(Content.TAG, "plugin " + p.packageName + " names a set-up screen it doesn't have");
            return null;
        }
    }

    /** What opens the plugin's set-up screen, or null if it has none. */
    static Intent setup(String pkg) {
        ComponentName c = setups.get(pkg);
        return c == null ? null : new Intent(Intent.ACTION_MAIN).setComponent(c);
    }

    /** Follows changes from the plugins that are switched on, while Tvio is showing. */
    private static void observe() {
        for (ContentObserver o : observers) {
            App.app.getContentResolver().unregisterContentObserver(o);
        }
        observers.clear();
        if (!showing) {
            return;
        }
        for (String p : enabled) {
            String authority = installed.get(p);
            if (authority == null) {
                continue;
            }
            ContentObserver o = new ContentObserver(worker) {
                @Override
                public void onChange(boolean self) {
                    soon(rows, 500);
                }
            };
            try {
                App.app.getContentResolver().registerContentObserver(base(authority), true, o);
                observers.add(o);
            } catch (RuntimeException e) {
                Log.w(Content.TAG, "cannot follow plugin " + p, e);
            }
        }
    }

    private static Uri base(String authority) {
        return new Uri.Builder().scheme("content").authority(authority).build();
    }

    private static void rowsNow() {
        StringBuilder out = new StringBuilder();
        for (String p : enabled) {
            String authority = installed.get(p);
            if (authority == null) {
                continue;
            }
            StringBuilder one = new StringBuilder();
            try {
                read(one, p, authority);
                out.append(one);
            } catch (RuntimeException e) {
                // One broken plugin loses its own rows, nobody else's.
                Log.w(Content.TAG, "plugin " + p + " failed", e);
            }
        }
        Native.pluginRows(out.toString());
    }

    @SuppressWarnings("deprecation") // ContentProviderClient.close() is Android 7 and later.
    private static void read(StringBuilder out, String plugin, String authority) {
        ContentProviderClient client =
                App.app.getContentResolver().acquireUnstableContentProviderClient(authority);
        if (client == null) {
            return;
        }
        try {
            Uri list = base(authority).buildUpon().appendPath("rows").build();
            try (Cursor r = client.query(list, ROW_COLUMNS, null, null, null)) {
                for (int n = 0; r != null && n < ROWS && r.moveToNext(); n++) {
                    String id = text(r, "id");
                    if (id.isEmpty()) {
                        continue;
                    }
                    // The package is ours to write, never the plugin's, so none can pose as another.
                    Content.line(out, "row", plugin + "/" + id, text(r, "title"), text(r, "style"));
                    Uri items = list.buildUpon().appendPath(id).appendPath("items").build();
                    try (Cursor i = client.query(items, ITEM_COLUMNS, null, null, null)) {
                        for (int k = 0; i != null && k < ITEMS && i.moveToNext(); k++) {
                            String intent = text(i, "intent");
                            if (intent.isEmpty()) {
                                continue;
                            }
                            Content.line(out, "item", text(i, "id"), plugin, text(i, "title"),
                                    text(i, "detail"), progress(i), poster(text(i, "poster"), plugin),
                                    intent, text(i, "summary"), poster(text(i, "tall"), plugin),
                                    poster(text(i, "art"), plugin), text(i, "code"), text(i, "episode"),
                                    text(i, "tags"), text(i, "length"), text(i, "position"));
                        }
                    }
                }
            }
        } catch (android.os.RemoteException e) {
            Log.w(Content.TAG, "plugin " + plugin + " went away", e);
        } finally {
            client.release();
        }
    }

    private static String text(Cursor c, String column) {
        int at = c.getColumnIndex(column);
        if (at < 0 || c.isNull(at)) {
            return "";
        }
        String s = c.getString(at);
        return s.length() > LONGEST ? s.substring(0, LONGEST) : s;
    }

    /** A picture from the web, or from the plugin's own provider; nothing else of ours to read. */
    private static String poster(String address, String plugin) {
        Uri u = Uri.parse(address);
        String scheme = u.getScheme();
        if ("https".equals(scheme) || "http".equals(scheme)) {
            return address;
        }
        if ("content".equals(scheme) && u.getAuthority() != null) {
            ProviderInfo p = App.app.getPackageManager().resolveContentProvider(u.getAuthority(), 0);
            if (p != null && plugin.equals(p.packageName)) {
                return address;
            }
        }
        return "";
    }

    private static String progress(Cursor c) {
        int at = c.getColumnIndex("progress");
        if (at < 0 || c.isNull(at)) {
            return "";
        }
        float p = c.getFloat(at);
        return p >= 0 && p <= 1 ? String.valueOf(p) : "";
    }
}
