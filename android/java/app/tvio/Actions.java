package app.tvio;

import android.app.role.RoleManager;
import android.content.ComponentName;
import android.content.ContentResolver;
import android.content.ContentValues;
import android.content.Context;
import android.content.Intent;
import android.media.tv.TvContract;
import android.net.Uri;
import android.os.Build;
import android.os.Environment;
import android.provider.MediaStore;
import android.provider.Settings;
import android.util.Log;

import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.URISyntaxException;
import java.nio.charset.StandardCharsets;

/** Does what the native side asks of the system. Main thread only. */
final class Actions {
    /** Marks an input that is a tuner, with channels, and not a socket. */
    static final String TUNER = "tuner:";
    private static final String BACKUP = "tvio-backup.json";

    private Actions() {}

    static void run(int what, String text) {
        switch (what) {
            case Native.LAUNCH:
                launch(text);
                break;
            case Native.OPEN_INPUT:
                open(input(text));
                break;
            case Native.OPEN_PROGRAM:
                program(text);
                break;
            case Native.APP_INFO:
                open(new Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, packageOf(text)));
                break;
            case Native.UNINSTALL:
                open(new Intent(Intent.ACTION_DELETE, packageOf(text)));
                break;
            case Native.OPEN_SETTINGS:
                open(new Intent(Settings.ACTION_SETTINGS));
                break;
            case Native.OPEN_SEARCH:
                open(new Intent(Intent.ACTION_ASSIST),
                        new Intent("android.search.action.GLOBAL_SEARCH"),
                        new Intent(Intent.ACTION_WEB_SEARCH));
                break;
            case Native.OPEN_HOME:
                open(new Intent(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_HOME));
                break;
            case Native.OPEN_HOME_PICKER:
                pickHome();
                break;
            case Native.OPEN_ACCESSIBILITY:
                open(new Intent(Settings.ACTION_ACCESSIBILITY_SETTINGS));
                break;
            case Native.ASK_WATCH_ACCESS:
                askWatchAccess();
                break;
            case Native.BACKUP:
                Content.later(() -> Native.saved(backup(text)));
                break;
            case Native.RESTORE:
                Content.later(() -> Native.restore(savedBackup()));
                break;
            case Native.ANNOUNCE:
                if (HomeActivity.current != null) {
                    HomeActivity.current.announce(text);
                }
                break;
            case Native.PLUGINS:
                Plugins.enabled(text);
                break;
            case Native.PLUGIN_SETUP:
                Intent setup = Plugins.setup(text);
                if (setup != null) {
                    open(setup);
                }
                break;
            case Native.READY:
                if (HomeActivity.current != null) {
                    HomeActivity.current.reportFullyDrawn();
                }
                break;
            default:
                break;
        }
    }

    /** Opens the first of these that exists, or tells the user that none does. */
    private static void open(Intent... choices) {
        for (Intent i : choices) {
            try {
                App.app.startActivity(i.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
                return;
            } catch (RuntimeException e) {
                // Not found, not open to us, or a system app that fell over.
                Log.w(Content.TAG, "cannot open " + i + ": " + e);
            }
        }
        Native.failed();
    }

    private static Uri packageOf(String key) {
        return Uri.fromParts("package", key.substring(0, key.indexOf('/')), null);
    }

    static void launch(String key) {
        int slash = key.indexOf('/');
        open(new Intent(Intent.ACTION_MAIN)
                .addCategory(Intent.CATEGORY_LAUNCHER)
                .setComponent(new ComponentName(key.substring(0, slash), key.substring(slash + 1)))
                .addFlags(Intent.FLAG_ACTIVITY_RESET_TASK_IF_NEEDED));
    }

    private static Intent input(String id) {
        Uri address = id.startsWith(TUNER)
                ? TvContract.buildChannelsUriForInput(id.substring(TUNER.length()))
                : TvContract.buildChannelUriForPassthroughInput(id);
        return new Intent(Intent.ACTION_VIEW, address);
    }

    /**
     * Opens a part-watched programme. Another app wrote this address, so it must not be able
     * to use us to reach things it could not reach itself.
     */
    private static void program(String address) {
        Intent i;
        try {
            i = Intent.parseUri(address, Intent.URI_INTENT_SCHEME);
        } catch (URISyntaxException e) {
            Log.w(Content.TAG, "odd programme address", e);
            Native.failed();
            return;
        }
        i.setFlags(i.getFlags() & ~(Intent.FLAG_GRANT_READ_URI_PERMISSION
                | Intent.FLAG_GRANT_WRITE_URI_PERMISSION
                | Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION
                | Intent.FLAG_GRANT_PREFIX_URI_PERMISSION));
        i.setSelector(null);
        ComponentName to = i.resolveActivity(App.app.getPackageManager());
        if (to != null && to.getPackageName().equals(App.app.getPackageName())) {
            Native.failed();
            return;
        }
        open(i);
    }

    private static void pickHome() {
        if (Build.VERSION.SDK_INT >= 29 && HomeActivity.current != null) {
            RoleManager roles = (RoleManager) App.app.getSystemService(Context.ROLE_SERVICE);
            if (roles != null && roles.isRoleAvailable(RoleManager.ROLE_HOME)
                    && !roles.isRoleHeld(RoleManager.ROLE_HOME)) {
                try {
                    // For a result, because the system insists on knowing who is asking.
                    HomeActivity.current.startActivityForResult(
                            roles.createRequestRoleIntent(RoleManager.ROLE_HOME), 1);
                    return;
                } catch (RuntimeException e) {
                    Log.w(Content.TAG, "no role dialog", e);
                }
            }
        }
        open(new Intent(Settings.ACTION_HOME_SETTINGS));
    }

    private static void askWatchAccess() {
        HomeActivity a = HomeActivity.current;
        if (Build.VERSION.SDK_INT >= 26 && a != null) {
            a.requestPermissions(new String[] {Content.READ_LISTINGS}, 1);
        }
    }

    /** Returns where the backup went, for the user to read, or null. */
    private static String backup(String json) {
        byte[] data = json.getBytes(StandardCharsets.UTF_8);
        String where = null;
        File own = new File(App.app.getExternalFilesDir(null), BACKUP);
        try (OutputStream out = new FileOutputStream(own)) {
            out.write(data);
            where = own.getPath();
        } catch (IOException e) {
            Log.w(Content.TAG, "no backup", e);
        }
        // That one is deleted along with the app, so leave another where it will survive.
        if (Build.VERSION.SDK_INT >= 29) {
            try {
                ContentResolver r = App.app.getContentResolver();
                Uri downloads = MediaStore.Downloads.EXTERNAL_CONTENT_URI;
                r.delete(downloads, MediaStore.Downloads.DISPLAY_NAME + "=?", new String[] {BACKUP});
                ContentValues v = new ContentValues();
                v.put(MediaStore.Downloads.DISPLAY_NAME, BACKUP);
                v.put(MediaStore.Downloads.MIME_TYPE, "application/json");
                v.put(MediaStore.Downloads.RELATIVE_PATH, Environment.DIRECTORY_DOWNLOADS);
                try (OutputStream out = r.openOutputStream(r.insert(downloads, v))) {
                    out.write(data);
                }
                where = Environment.DIRECTORY_DOWNLOADS + "/" + BACKUP;
            } catch (IOException | RuntimeException e) {
                Log.w(Content.TAG, "no shared backup", e);
            }
        }
        return where;
    }

    private static String savedBackup() {
        File own = new File(App.app.getExternalFilesDir(null), BACKUP);
        try (InputStream in = new FileInputStream(own)) {
            return new String(Pictures.read(in), StandardCharsets.UTF_8);
        } catch (IOException e) {
            return null;
        }
    }
}
