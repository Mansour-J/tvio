package app.tvio;

import android.accessibilityservice.AccessibilityServiceInfo;
import android.content.BroadcastReceiver;
import android.content.ComponentName;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.content.pm.ActivityInfo;
import android.content.pm.ApplicationInfo;
import android.content.pm.PackageManager;
import android.content.pm.ResolveInfo;
import android.database.ContentObserver;
import android.database.Cursor;
import android.media.tv.TvContract;
import android.media.tv.TvInputInfo;
import android.media.tv.TvInputManager;
import android.net.ConnectivityManager;
import android.net.Network;
import android.net.NetworkCapabilities;
import android.net.NetworkRequest;
import android.os.Build;
import android.os.Handler;
import android.os.HandlerThread;
import android.os.Process;
import android.provider.Settings;
import android.text.format.DateFormat;
import android.util.Log;
import android.view.accessibility.AccessibilityManager;

import java.io.BufferedReader;
import java.io.File;
import java.io.FileInputStream;
import java.io.IOException;
import java.io.InputStreamReader;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.Collections;
import java.util.Date;
import java.util.HashMap;
import java.util.HashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;

/** Finds out what there is to show, and keeps it up to date. Works on a thread of its own. */
final class Content {
    static final String TAG = "tvio";
    /** Exists on devices since Android 8, but is missing from the public SDK. */
    static final String READ_LISTINGS = "android.permission.READ_TV_LISTINGS";
    /** Most part-watched programmes worth showing. */
    private static final int PROGRAMS = 20;

    /** What the native side is told about watch history; see WatchAccess in launcher.rs. */
    private static final int WATCH_MISSING = 0;
    private static final int WATCH_ASK = 1;
    private static final int WATCH_GRANTED = 2;

    private static Handler worker;
    /** Names we already know, by app, with the stamp they were read at. */
    private static Map<String, String[]> names;
    private static volatile ActivityInfo home;
    private static final Set<Network> networks = new HashSet<>();

    private static final Runnable apps = guarded(Content::appsNow);
    private static final Runnable inputs = guarded(Content::inputsNow);
    private static final Runnable programs = guarded(Content::programsNow);
    private static final Runnable device = guarded(Content::deviceNow);
    private static final Runnable reader = guarded(Content::screenReader);

    private Content() {}

    static void start() {
        HandlerThread thread = new HandlerThread("tvio-content", Process.THREAD_PRIORITY_BACKGROUND);
        thread.start();
        worker = new Handler(thread.getLooper());
        later(Content::watchPackages);
        later(Content::watchInputs);
        later(Content::watchNetwork);
        later(Content::watchAccessibility);
        soon(device, 0);
        Plugins.start();
    }

    /** Runs slow work off the main thread. */
    static void later(Runnable work) {
        worker.post(guarded(work));
    }

    /** One misbehaving system service must not take the home screen down with it. */
    private static Runnable guarded(Runnable work) {
        return () -> {
            try {
                work.run();
            } catch (RuntimeException e) {
                Log.e(TAG, "ignored", e);
            }
        };
    }

    /** Does some work soon, once, however many times it is asked for in the meantime. */
    private static void soon(Runnable work, long delay) {
        worker.removeCallbacks(work);
        worker.postDelayed(work, delay);
    }

    // ----- While the home screen is showing ------------------------------------------------

    private static final BroadcastReceiver ticks = new BroadcastReceiver() {
        @Override
        public void onReceive(Context context, Intent intent) {
            clock();
        }
    };

    private static final ContentObserver watching = new ContentObserver(App.main) {
        @Override
        public void onChange(boolean self) {
            soon(programs, 500);
        }
    };
    private static boolean observing;

    static void shown() {
        clock();
        IntentFilter f = new IntentFilter(Intent.ACTION_TIME_TICK);
        f.addAction(Intent.ACTION_TIME_CHANGED);
        f.addAction(Intent.ACTION_TIMEZONE_CHANGED);
        App.app.registerReceiver(ticks, f);
        // The first picture comes from what was saved last time; only now look for changes.
        soon(device, 0);
        soon(apps, 0);
        soon(inputs, 0);
        soon(programs, 0);
        soon(reader, 0);
        observe();
        Plugins.shown();
    }

    static void hidden() {
        App.app.unregisterReceiver(ticks);
        Plugins.hidden();
        if (observing) {
            App.app.getContentResolver().unregisterContentObserver(watching);
            observing = false;
        }
    }

    private static void observe() {
        if (!observing && Build.VERSION.SDK_INT >= 26 && watchAccess() == WATCH_GRANTED) {
            try {
                App.app.getContentResolver().registerContentObserver(
                        TvContract.WatchNextPrograms.CONTENT_URI, true, watching);
                observing = true;
            } catch (RuntimeException e) {
                Log.w(TAG, "cannot follow watch history", e);
            }
        }
    }

    private static void clock() {
        Date now = new Date();
        String day = DateFormat.getBestDateTimePattern(
                App.app.getResources().getConfiguration().locale, "EEEdMMMM");
        // The Halo layout has a date with the year, and its clock always has four figures.
        Native.clock(DateFormat.getTimeFormat(App.app).format(now),
                DateFormat.format(day, now) + "\t" + DateFormat.format("EEE, d MMM yyyy\tHH:mm", now));
    }

    /** A screen reader, or our Home button service, can be switched on while Tvio is showing. */
    private static void watchAccessibility() {
        ContentObserver changed = new ContentObserver(worker) {
            @Override
            public void onChange(boolean self) {
                // The system starts or stops the services a moment after the setting changes.
                soon(reader, 1000);
                soon(device, 1000);
            }
        };
        App.app.getContentResolver().registerContentObserver(
                Settings.Secure.getUriFor(Settings.Secure.ENABLED_ACCESSIBILITY_SERVICES), false, changed);
    }

    private static void screenReader() {
        AccessibilityManager m =
                (AccessibilityManager) App.app.getSystemService(Context.ACCESSIBILITY_SERVICE);
        // Only a service that speaks counts: our own Home button service is also "accessibility".
        Native.accessible(m != null && !m.getEnabledAccessibilityServiceList(
                AccessibilityServiceInfo.FEEDBACK_SPOKEN).isEmpty());
    }

    static void permissionsChanged() {
        soon(device, 0);
        soon(programs, 0);
        observe();
    }

    static void deviceChanged() {
        soon(device, 0);
    }

    static void languageChanged() {
        clock();
        later(() -> names = new HashMap<>());
        soon(apps, 0);
        soon(inputs, 0);
        soon(programs, 0);
    }

    // ----- Apps ---------------------------------------------------------------------------

    private static void watchPackages() {
        IntentFilter f = new IntentFilter();
        f.addAction(Intent.ACTION_PACKAGE_ADDED);
        f.addAction(Intent.ACTION_PACKAGE_REMOVED);
        f.addAction(Intent.ACTION_PACKAGE_REPLACED);
        f.addAction(Intent.ACTION_PACKAGE_CHANGED);
        f.addDataScheme("package");
        BroadcastReceiver changed = new BroadcastReceiver() {
            @Override
            public void onReceive(Context context, Intent intent) {
                // An update arrives as several messages in a row; wait for the last.
                soon(apps, 700);
                soon(device, 700);
                Plugins.packagesChanged();
            }
        };
        App.app.registerReceiver(changed, f);
        App.app.registerReceiver(changed,
                new IntentFilter(Intent.ACTION_EXTERNAL_APPLICATIONS_AVAILABLE));
    }

    private static void appsNow() {
        if (names == null) {
            names = savedNames();
        }
        PackageManager pm = App.app.getPackageManager();
        String locale = App.tag();
        StringBuilder out = new StringBuilder(8192);
        Set<String> done = new HashSet<>();
        done.add(App.app.getPackageName());
        // An app with a television interface is listed once, under that.
        String[][] kinds = {
            {Intent.CATEGORY_LEANBACK_LAUNCHER, "tv"},
            {Intent.CATEGORY_LAUNCHER, "phone"},
        };
        for (String[] kind : kinds) {
            Set<String> found = new HashSet<>();
            Intent i = new Intent(Intent.ACTION_MAIN).addCategory(kind[0]);
            for (ResolveInfo r : pm.queryIntentActivities(i, 0)) {
                ActivityInfo a = r.activityInfo;
                if (done.contains(a.packageName)) {
                    continue;
                }
                found.add(a.packageName);
                String key = a.packageName + "/" + a.name;
                // Every update installs to a new path, so this changes with each one, and
                // also with the system itself and with the language.
                String stamp = stamp(a.applicationInfo.sourceDir, Build.FINGERPRINT, locale);
                String[] known = names.get(key);
                if (known == null || !known[0].equals(stamp)) {
                    // Slow: opens the app's own resources.
                    known = new String[] {stamp, field(r.loadLabel(pm))};
                    names.put(key, known);
                }
                boolean builtin = (a.applicationInfo.flags & ApplicationInfo.FLAG_SYSTEM) != 0;
                line(out, key, known[1], kind[1], stamp, builtin ? "builtin" : "");
            }
            done.addAll(found);
        }
        Native.apps(out.toString());
    }

    /** The list as saved by the native side, so that start-up need not load every name. */
    private static Map<String, String[]> savedNames() {
        Map<String, String[]> out = new HashMap<>();
        File saved = new File(App.app.getFilesDir(), "apps.tsv");
        try (BufferedReader in = new BufferedReader(
                new InputStreamReader(new FileInputStream(saved), StandardCharsets.UTF_8))) {
            for (String l = in.readLine(); l != null; l = in.readLine()) {
                String[] f = l.split("\t", -1);
                if (f.length == 5) {
                    out.put(f[0], new String[] {f[3], f[1]});
                }
            }
        } catch (IOException e) {
            // First start.
        }
        return out;
    }

    private static String stamp(String... parts) {
        long h = 0xcbf29ce484222325L;
        for (String p : parts) {
            for (int i = 0; i < p.length(); i++) {
                h = (h ^ p.charAt(i)) * 0x100000001b3L;
            }
        }
        return Long.toString(h & Long.MAX_VALUE);
    }

    private static String field(CharSequence s) {
        return s == null ? "" : s.toString().replaceAll("[\\t\\n\\r]+", " ").trim();
    }

    static void line(StringBuilder out, String... fields) {
        for (int i = 0; i < fields.length; i++) {
            out.append(i == 0 ? "" : "\t").append(field(fields[i]));
        }
        out.append('\n');
    }

    // ----- Inputs -------------------------------------------------------------------------

    private static TvInputManager inputManager() {
        return (TvInputManager) App.app.getSystemService(Context.TV_INPUT_SERVICE);
    }

    private static void watchInputs() {
        TvInputManager m = inputManager();
        if (m == null) {
            return;
        }
        m.registerCallback(new TvInputManager.TvInputCallback() {
            @Override
            public void onInputAdded(String id) {
                soon(inputs, 500);
            }

            @Override
            public void onInputRemoved(String id) {
                soon(inputs, 500);
            }

            @Override
            public void onInputUpdated(String id) {
                soon(inputs, 500);
            }
        }, worker);
    }

    private static void inputsNow() {
        TvInputManager m = inputManager();
        if (m == null) {
            return;
        }
        List<TvInputInfo> all = m.getTvInputList();
        // A named device, such as a games console, stands in for the socket it is plugged into.
        Set<String> replaced = new HashSet<>();
        for (TvInputInfo i : all) {
            if (i.getParentId() != null) {
                replaced.add(i.getParentId());
            }
        }
        StringBuilder out = new StringBuilder();
        for (TvInputInfo i : all) {
            boolean hidden = Build.VERSION.SDK_INT >= 24 && i.isHidden(App.app);
            boolean shown = i.isPassthroughInput() || i.getType() == TvInputInfo.TYPE_TUNER;
            if (hidden || !shown || replaced.contains(i.getId())) {
                continue;
            }
            CharSequence name = Build.VERSION.SDK_INT >= 24 ? i.loadCustomLabel(App.app) : null;
            if (name == null || name.length() == 0) {
                name = i.loadLabel(App.app);
            }
            String kind = i.isPassthroughInput() ? "" : Actions.TUNER;
            line(out, kind + i.getId(), field(name));
        }
        Native.inputs(out.toString());
    }

    // ----- Part-watched programmes --------------------------------------------------------

    private static int watchAccess() {
        if (Build.VERSION.SDK_INT < 26) {
            return WATCH_MISSING;
        }
        boolean granted = App.app.checkSelfPermission(READ_LISTINGS)
                == PackageManager.PERMISSION_GRANTED;
        return granted ? WATCH_GRANTED : WATCH_ASK;
    }

    private static final class Program {
        long when;
        String line;
    }

    private static void programsNow() {
        if (Build.VERSION.SDK_INT < 26 || watchAccess() != WATCH_GRANTED) {
            Native.programs("");
            return;
        }
        String[] columns = {
            TvContract.WatchNextPrograms._ID,
            TvContract.WatchNextPrograms.COLUMN_PACKAGE_NAME,
            TvContract.WatchNextPrograms.COLUMN_TITLE,
            TvContract.WatchNextPrograms.COLUMN_SEASON_DISPLAY_NUMBER,
            TvContract.WatchNextPrograms.COLUMN_EPISODE_DISPLAY_NUMBER,
            TvContract.WatchNextPrograms.COLUMN_POSTER_ART_URI,
            TvContract.WatchNextPrograms.COLUMN_INTENT_URI,
            TvContract.WatchNextPrograms.COLUMN_LAST_PLAYBACK_POSITION_MILLIS,
            TvContract.WatchNextPrograms.COLUMN_DURATION_MILLIS,
            TvContract.WatchNextPrograms.COLUMN_LAST_ENGAGEMENT_TIME_UTC_MILLIS,
            TvContract.WatchNextPrograms.COLUMN_BROWSABLE,
        };
        List<Program> found = new ArrayList<>();
        // Filtering and sorting in the query are reserved for the system's own apps.
        try (Cursor c = App.app.getContentResolver().query(
                TvContract.WatchNextPrograms.CONTENT_URI, columns, null, null, null)) {
            while (c != null && c.moveToNext()) {
                boolean removed = !c.isNull(10) && c.getInt(10) == 0;
                if (removed || c.getString(6) == null) {
                    continue;
                }
                long position = c.getLong(7);
                long length = c.getLong(8);
                String watched =
                        length > 0 && position > 0 ? String.valueOf((float) position / length) : "";
                String app = c.getString(1);
                StringBuilder line = new StringBuilder();
                line(line, c.getString(0), app, c.getString(2),
                        detail(c.getString(3), c.getString(4), position, length, app),
                        watched, c.getString(5), c.getString(6));
                Program p = new Program();
                p.when = c.getLong(9);
                p.line = line.toString();
                found.add(p);
            }
        }
        Collections.sort(found, (a, b) -> Long.compare(b.when, a.when));
        StringBuilder out = new StringBuilder();
        for (Program p : found.subList(0, Math.min(found.size(), PROGRAMS))) {
            out.append(p.line);
        }
        Native.programs(out.toString());
    }

    private static String detail(String season, String episode, long position, long length, String app) {
        String what = "";
        if (season != null && episode != null) {
            what = App.app.getString(R.string.episode, season, episode);
        } else if (length > position && position > 0) {
            what = App.app.getString(R.string.minutes_left, (int) ((length - position) / 60_000) + 1);
        }
        String name = "";
        try {
            PackageManager pm = App.app.getPackageManager();
            name = field(pm.getApplicationLabel(pm.getApplicationInfo(app, 0)));
        } catch (PackageManager.NameNotFoundException e) {
            // Uninstalled since; its programmes will be tidied away by the system.
        }
        return what.isEmpty() || name.isEmpty() ? what + name : what + " \u00b7 " + name;
    }

    // ----- The device itself --------------------------------------------------------------

    /** The screen that the Home button opens, as far as the system is concerned. */
    static ActivityInfo homeActivity() {
        return home;
    }

    static boolean isHome() {
        ActivityInfo h = home;
        return h != null && h.packageName.equals(App.app.getPackageName());
    }

    private static void deviceNow() {
        ResolveInfo r = App.app.getPackageManager().resolveActivity(
                new Intent(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_HOME),
                PackageManager.MATCH_DEFAULT_ONLY);
        home = r == null ? null : r.activityInfo;
        File shared = App.app.getExternalFilesDir(null);
        String path = shared == null ? "" : shared.getPath() + "/wallpaper.jpg";
        Native.device(isHome(), HomeKeyService.running || catching(), watchAccess(), path);
    }

    /** Whether our Home button service is switched on, even if the system has yet to start it. */
    private static boolean catching() {
        String on = Settings.Secure.getString(
                App.app.getContentResolver(), Settings.Secure.ENABLED_ACCESSIBILITY_SERVICES);
        ComponentName us = new ComponentName(App.app, HomeKeyService.class);
        return on != null
                && (on.contains(us.flattenToString()) || on.contains(us.flattenToShortString()));
    }

    private static void watchNetwork() {
        ConnectivityManager m =
                (ConnectivityManager) App.app.getSystemService(Context.CONNECTIVITY_SERVICE);
        if (m == null) {
            return;
        }
        Runnable gone = () -> Native.online(false);
        ConnectivityManager.NetworkCallback follow = new ConnectivityManager.NetworkCallback() {
            @Override
            public void onAvailable(Network n) {
                worker.post(() -> {
                    networks.add(n);
                    worker.removeCallbacks(gone);
                    Native.online(true);
                });
            }

            @Override
            public void onLost(Network n) {
                worker.post(() -> {
                    networks.remove(n);
                    // Wireless often drops for a moment, for instance on waking up.
                    if (networks.isEmpty()) {
                        worker.postDelayed(gone, 8000);
                    }
                });
            }
        };
        m.registerNetworkCallback(new NetworkRequest.Builder()
                .addCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET).build(), follow);
        // If there is no network at all, nothing above is ever called.
        worker.postDelayed(gone, 15_000);
    }
}
