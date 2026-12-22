package app.tvio;

import android.accessibilityservice.AccessibilityService;
import android.accessibilityservice.AccessibilityServiceInfo;
import android.content.BroadcastReceiver;
import android.content.ComponentName;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.content.pm.ActivityInfo;
import android.content.pm.PackageManager;
import android.content.pm.ResolveInfo;
import android.os.Handler;
import android.os.Looper;
import android.os.PowerManager;
import android.os.SystemClock;
import android.view.KeyEvent;
import android.view.accessibility.AccessibilityEvent;

import org.json.JSONException;
import org.json.JSONObject;

import java.io.File;
import java.io.FileInputStream;
import java.io.IOException;
import java.io.InputStream;
import java.nio.charset.StandardCharsets;
import java.util.HashSet;
import java.util.Set;

/**
 * Optional, and off until the user turns it on. Some televisions insist that the Home button
 * opens their own home screen; this opens Tvio instead, and gives the remote's app buttons
 * the apps chosen for them in Tvio. It looks at those buttons and at the name of the screen
 * being opened, and at nothing else.
 */
public final class HomeKeyService extends AccessibilityService {
    static boolean running;
    /** About when Home was last pressed, as far as this service could tell; 0 if never. */
    static long pressed;

    /** Added in Android 9; some remotes send it for a button that looks like Home. */
    private static final int KEYCODE_ALL_APPS = 284;
    /** Google's voice search. What it finds opens on the television's own home screen. */
    private static final String ASSISTANT = "com.google.android.katniss";
    /** How long after voice search their home screen is there on purpose. */
    private static final long SPOKEN = 5000;
    private static final long SPOKEN_BURST = 1500;
    /** How long after waking their home screen may still be starting, twice over. */
    private static final long WAKING = 10_000;
    /** Voice search can bring up their home screen just before the app it opens. */
    private static final long BEAT = 150;
    private static final long AGAIN = 1200;
    /** Android changes the volume once a press while buttons are watched, however long held. */
    private static final long VOLUME = 4000;

    private final Handler handler = new Handler(Looper.getMainLooper());
    private final Set<String> theirs = new HashSet<>();
    private final Runnable watch = () -> filter(true);
    private final Runnable back = this::back;
    private final Runnable again = this::again;
    private BroadcastReceiver changes;
    private PowerManager power;
    private long spokenUntil;
    private long wakingUntil;
    private boolean slept;
    /** Something other than the two home screens has been opened since we last stepped in. */
    private boolean elsewhere;
    private int tries;

    @Override
    protected void onServiceConnected() {
        running = true;
        power = (PowerManager) getSystemService(POWER_SERVICE);
        slept = !power.isInteractive();
        if (changes == null) {
            changes = new BroadcastReceiver() {
                @Override
                public void onReceive(Context c, Intent i) {
                    if (Intent.ACTION_SCREEN_OFF.equals(i.getAction())) {
                        asleep();
                    } else if (Intent.ACTION_SCREEN_ON.equals(i.getAction())) {
                        waking(SystemClock.elapsedRealtime());
                    } else {
                        filter(false);
                        handler.removeCallbacks(watch);
                        handler.postDelayed(watch, VOLUME);
                    }
                }
            };
            IntentFilter f = new IntentFilter("android.media.VOLUME_CHANGED_ACTION");
            f.addAction(Intent.ACTION_SCREEN_OFF);
            f.addAction(Intent.ACTION_SCREEN_ON);
            // Only the system can send these.
            registerReceiver(changes, f);
        }
        Content.deviceChanged();
        // Just after power-on the television has only opened its own home screen so far.
        if (SystemClock.elapsedRealtime() < 180_000 && HomeActivity.current == null) {
            open();
        }
    }

    @Override
    public boolean onUnbind(Intent intent) {
        running = false;
        handler.removeCallbacksAndMessages(null);
        if (changes != null) {
            unregisterReceiver(changes);
            changes = null;
        }
        Content.deviceChanged();
        return super.onUnbind(intent);
    }

    // ----- Buttons ---------------------------------------------------------------------------

    @Override
    protected boolean onKeyEvent(KeyEvent e) {
        int code = e.getKeyCode();
        boolean down = e.getAction() == KeyEvent.ACTION_DOWN;
        int button = appButton(code);
        if (button > 0) {
            HomeActivity home = HomeActivity.current;
            if (home != null && home.hasWindowFocus()) {
                // Straight to Tvio: the system would keep it, and Tvio may be asking for a button.
                Native.key(code, !down, e.getRepeatCount());
                return true;
            }
            String app = app(button);
            if (app == null) {
                return false;
            }
            if (down && e.getRepeatCount() == 0) {
                Actions.launch(app);
            }
            return true;
        }
        boolean ours = code == KeyEvent.KEYCODE_HOME || code == KEYCODE_ALL_APPS;
        // When Tvio is the home app the system does the right thing by itself.
        if (!ours || Content.isHome()) {
            return false;
        }
        if (down && e.getRepeatCount() == 0) {
            pressed = SystemClock.elapsedRealtime();
            open();
        }
        return true;
    }

    /** Which of the remote's buttons for one app each this is, counted as in keys.rs; 0 if none. */
    private static int appButton(int code) {
        if (code >= 188 && code <= 203) {
            return code - 187;
        }
        if (code >= 289 && code <= 304) {
            return code - 272;
        }
        return code >= 313 && code <= 316 ? code - 280 : 0;
    }

    /** The app the user gave a button, from Tvio's settings; null if none. */
    private String app(int button) {
        File settings = new File(getFilesDir(), "config.json");
        try (InputStream in = new FileInputStream(settings)) {
            JSONObject all = new JSONObject(new String(Pictures.read(in), StandardCharsets.UTF_8));
            JSONObject buttons = all.optJSONObject("shortcuts");
            String app = buttons == null ? "" : buttons.optString("app" + button);
            return app.indexOf('/') > 0 ? app : null;
        } catch (IOException | JSONException e) {
            return null;
        }
    }

    private void filter(boolean on) {
        AccessibilityServiceInfo info = getServiceInfo();
        int flag = AccessibilityServiceInfo.FLAG_REQUEST_FILTER_KEY_EVENTS;
        if (info != null && (info.flags & flag) != 0 != on) {
            info.flags ^= flag;
            setServiceInfo(info);
        }
    }

    // ----- Their home screen -----------------------------------------------------------------

    /**
     * Their home screen comes up without being asked for: after waking, on leaving an app, or
     * because the button never got through. Then ours replaces it, unless voice search
     * brought it up to show what it found.
     */
    @Override
    public void onAccessibilityEvent(AccessibilityEvent e) {
        ActivityInfo home = Content.homeActivity();
        CharSequence app = e.getPackageName();
        CharSequence screen = e.getClassName();
        if (home == null || home.packageName.equals(getPackageName()) || app == null || screen == null
                || !power.isInteractive()) {
            return;
        }
        long now = SystemClock.elapsedRealtime();
        boolean waking = waking(now);
        boolean spoken = ASSISTANT.contentEquals(app);
        boolean same = home.packageName.contentEquals(app);
        if (same && theirs(home).contains(screen.toString())) {
            handler.removeCallbacks(back);
            if (now < spokenUntil) {
                spokenUntil = Math.min(spokenUntil, now + SPOKEN_BURST);
                elsewhere = true;
            } else {
                handler.postDelayed(back, BEAT);
            }
        } else if (same && waking) {
            // The first screens it shows on waking; its home screen follows.
            return;
        } else if (spoken || same && isScreen(app, screen)) {
            spokenUntil = now + SPOKEN;
            elsewhere = true;
            handler.removeCallbacks(back);
        } else if (!same && !getPackageName().contentEquals(app)) {
            elsewhere = true;
            if (isScreen(app, screen)) {
                handler.removeCallbacks(back);
            }
        }
    }

    /** Every home screen their launcher has: which one opens can depend on the profile. */
    private Set<String> theirs(ActivityInfo home) {
        if (theirs.isEmpty()) {
            theirs.add(home.name);
            Intent i = new Intent(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_HOME)
                    .setPackage(home.packageName);
            for (ResolveInfo r : getPackageManager().queryIntentActivities(i, 0)) {
                theirs.add(r.activityInfo.name);
            }
        }
        return theirs;
    }

    /** Whether a window is an app's screen, rather than a panel or a message over another. */
    private boolean isScreen(CharSequence app, CharSequence name) {
        try {
            getPackageManager().getActivityInfo(new ComponentName(app.toString(), name.toString()), 0);
            return true;
        } catch (PackageManager.NameNotFoundException e) {
            return false;
        }
    }

    private void asleep() {
        slept = true;
        wakingUntil = 0;
        spokenUntil = 0;
        handler.removeCallbacks(back);
        handler.removeCallbacks(again);
    }

    /** Whether the screen came on a moment ago. Its first window can beat the broadcast here. */
    private boolean waking(long now) {
        if (slept && power.isInteractive()) {
            slept = false;
            wakingUntil = now + WAKING;
        }
        return now < wakingUntil;
    }

    private void back() {
        elsewhere = false;
        tries = 2;
        // Their home screen takes a moment to appear after the button is pressed.
        pressed = SystemClock.elapsedRealtime() - 1000;
        open();
        handler.removeCallbacks(again);
        handler.postDelayed(again, AGAIN);
    }

    /** Theirs can start itself once more just after ours has replaced it. */
    private void again() {
        HomeActivity home = HomeActivity.current;
        if (elsewhere || tries-- <= 0 || home != null && home.hasWindowFocus()) {
            return;
        }
        open();
        handler.postDelayed(again, AGAIN);
    }

    private void open() {
        startActivity(new Intent(this, HomeActivity.class)
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_NO_ANIMATION));
    }

    @Override
    public void onInterrupt() {}
}
