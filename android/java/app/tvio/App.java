package app.tvio;

import android.app.ActivityManager;
import android.app.Application;
import android.app.ApplicationExitInfo;
import android.content.Context;
import android.content.pm.PackageManager;
import android.content.res.Configuration;
import android.os.Build;
import android.os.Handler;
import android.os.Looper;
import android.os.SystemClock;
import android.provider.Settings;
import android.util.DisplayMetrics;
import java.io.File;
import java.io.FileOutputStream;
import java.io.IOException;
import java.util.List;

/** Starts the native side as early as possible: before there is a window to draw in. */
public final class App extends Application {
    static App app;
    static final Handler main = new Handler(Looper.getMainLooper());

    private String locale;

    @Override
    public void onCreate() {
        super.onCreate();
        app = this;
        boolean crashed = crashed();
        noteCrashes();
        locale = tag();
        DisplayMetrics m = getResources().getDisplayMetrics();
        Native.start(getFilesDir().getPath(), getCacheDir().getPath(), locale, version(), device(),
                boot(), crashed, artwork(), Math.max(m.widthPixels, m.heightPixels),
                Math.min(m.widthPixels, m.heightPixels));
        Content.start();
    }

    @Override
    public void onConfigurationChanged(Configuration c) {
        super.onConfigurationChanged(c);
        if (!tag().equals(locale)) {
            locale = tag();
            Native.locale(locale);
            Content.languageChanged();
        }
    }

    @Override
    public void onTrimMemory(int level) {
        super.onTrimMemory(level);
        // Everything dropped here comes back from our own cache in a few milliseconds.
        if (level >= TRIM_MEMORY_RUNNING_LOW && level != TRIM_MEMORY_UI_HIDDEN) {
            Native.trim();
        }
    }

    static String tag() {
        return app.getResources().getConfiguration().locale.toLanguageTag();
    }

    private String version() {
        try {
            return "Tvio " + getPackageManager().getPackageInfo(getPackageName(), 0).versionName;
        } catch (PackageManager.NameNotFoundException e) {
            return "Tvio";
        }
    }

    private static String device() {
        return Build.MANUFACTURER + " " + Build.MODEL + ", Android " + Build.VERSION.RELEASE;
    }

    /** A number that changes each time the device is switched on. */
    private long boot() {
        if (Build.VERSION.SDK_INT >= 24) {
            int count = Settings.Global.getInt(getContentResolver(), Settings.Global.BOOT_COUNT, 0);
            if (count > 0) {
                return count;
            }
        }
        // The moment it was switched on, rounded so that small clock corrections do not count.
        return (System.currentTimeMillis() - SystemClock.elapsedRealtime()) / 600_000;
    }

    /** Left by a crash. The native side writes the same file when it panics. */
    private File crashNote() {
        return new File(getFilesDir(), "crashed");
    }

    /** Before Android 11 nobody else can tell the next start that this one crashed. */
    private void noteCrashes() {
        Thread.UncaughtExceptionHandler next = Thread.getDefaultUncaughtExceptionHandler();
        Thread.setDefaultUncaughtExceptionHandler((thread, e) -> {
            try {
                new FileOutputStream(crashNote()).close();
            } catch (IOException ignored) {
                // Nothing more can be done on the way down.
            }
            if (next != null) {
                next.uncaughtException(thread, e);
            }
        });
    }

    /**
     * Whether Tvio last ended in a crash, rather than being closed to free up memory or by
     * hand. Android 11 and later say so themselves, and also know of crashes in native code.
     */
    private boolean crashed() {
        boolean noted = crashNote().delete();
        if (Build.VERSION.SDK_INT < 30) {
            return noted;
        }
        List<ApplicationExitInfo> last = manager().getHistoricalProcessExitReasons(null, 0, 1);
        int reason = last.isEmpty() ? 0 : last.get(0).getReason();
        return reason == ApplicationExitInfo.REASON_CRASH
                || reason == ApplicationExitInfo.REASON_CRASH_NATIVE
                || reason == ApplicationExitInfo.REASON_ANR
                || reason == ApplicationExitInfo.REASON_INITIALIZATION_FAILURE;
    }

    /** How much graphics memory to spend on artwork, in bytes. */
    private int artwork() {
        ActivityManager.MemoryInfo info = new ActivityManager.MemoryInfo();
        manager().getMemoryInfo(info);
        long mb = info.totalMem >> 20;
        return (mb < 1200 ? 10 : mb < 2200 ? 16 : 24) << 20;
    }

    private ActivityManager manager() {
        return (ActivityManager) getSystemService(Context.ACTIVITY_SERVICE);
    }
}
