package app.tvio;

import android.graphics.Bitmap;
import android.view.Surface;

/** The boundary with the native library, which does all the drawing and deciding. */
final class Native {
    static {
        System.loadLibrary("tvio");
    }

    private Native() {}

    // Called by the native side as numbers; the same list is in java.rs.
    static final int LAUNCH = 1;
    static final int OPEN_INPUT = 2;
    static final int OPEN_PROGRAM = 3;
    static final int APP_INFO = 4;
    static final int UNINSTALL = 5;
    static final int OPEN_SETTINGS = 6;
    static final int OPEN_SEARCH = 7;
    static final int OPEN_HOME_PICKER = 8;
    static final int OPEN_ACCESSIBILITY = 9;
    static final int ASK_WATCH_ACCESS = 10;
    static final int BACKUP = 11;
    static final int RESTORE = 12;
    static final int ANNOUNCE = 13;
    static final int READY = 14;
    static final int PLUGINS = 15;
    static final int PLUGIN_SETUP = 16;
    static final int OPEN_HOME = 17;

    static final int BANNER = 1;
    static final int ICON = 2;
    static final int POSTER = 3;
    static final int TEXT = 4;
    static final int BOLD_TEXT = 5;
    static final int WALLPAPER = 6;

    static native void start(String files, String cache, String locale, String version,
            String device, long boot, boolean crashed, int artBytes, int width,
            int height);

    /** Null takes the window back. Returns once the old one is no longer in use. */
    static native void window(Surface surface, float hz);

    /** Returns once a picture is on its way to the screen. */
    static native void redraw();

    /** Returns whether Tvio uses this button. */
    static native boolean key(int code, boolean up, int repeat);

    // Lists are lines of tab-separated fields, as described in model.rs.
    static native void apps(String tsv);
    static native void inputs(String tsv);
    static native void programs(String tsv);
    static native void plugins(String tsv);
    static native void pluginRows(String tsv);

    static native void clock(String time, String date);
    static native void locale(String tag);
    static native void visible(boolean on);
    static native void online(boolean on);
    static native void accessible(boolean on);
    static native void device(boolean home, boolean caught, int watch, String picturePath);
    static native void newPicture();
    static native void trim();
    static native void failed();
    /** A picture or backup sent from another app could not be used. */
    static native void unreadable();
    static native void saved(String path);
    static native void restore(String json);

    /** Called on the drawing thread, so it must not do any work there. */
    @SuppressWarnings("unused")
    private static void tell(int what, String text) {
        App.main.post(() -> Actions.run(what, text));
    }

    /** Called on a native worker thread, which waits for the picture. */
    @SuppressWarnings("unused")
    private static Bitmap load(int what, String text, int a, int b) {
        return Pictures.load(what, text, a, b);
    }
}
