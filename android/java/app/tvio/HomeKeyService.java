package app.tvio;

import android.accessibilityservice.AccessibilityService;
import android.content.Intent;
import android.content.pm.ActivityInfo;
import android.os.SystemClock;
import android.view.KeyEvent;
import android.view.accessibility.AccessibilityEvent;

/**
 * Optional, and off until the user turns it on. Some televisions insist that the Home button
 * opens their own home screen; this opens Tvio instead. It looks at the Home button and at
 * the name of the screen being opened, and at nothing else.
 */
public final class HomeKeyService extends AccessibilityService {
    static boolean running;
    /** About when Home was last pressed, as far as this service could tell; 0 if never. */
    static long pressed;

    /** Added in Android 9; some remotes send it for a button that looks like Home. */
    private static final int KEYCODE_ALL_APPS = 284;

    private long opened;

    @Override
    protected void onServiceConnected() {
        running = true;
        Content.deviceChanged();
        // Just after power-on the television has only opened its own home screen so far.
        if (SystemClock.elapsedRealtime() < 180_000 && HomeActivity.current == null) {
            open();
        }
    }

    @Override
    public boolean onUnbind(Intent intent) {
        running = false;
        Content.deviceChanged();
        return super.onUnbind(intent);
    }

    @Override
    protected boolean onKeyEvent(KeyEvent e) {
        boolean ours = e.getKeyCode() == KeyEvent.KEYCODE_HOME || e.getKeyCode() == KEYCODE_ALL_APPS;
        // When Tvio is the home app the system does the right thing by itself.
        if (!ours || Content.isHome()) {
            return false;
        }
        if (e.getAction() == KeyEvent.ACTION_DOWN && e.getRepeatCount() == 0) {
            pressed = SystemClock.elapsedRealtime();
            open();
        }
        return true;
    }

    /** For televisions that never let the button through: replaces their home screen. */
    @Override
    public void onAccessibilityEvent(AccessibilityEvent e) {
        ActivityInfo home = Content.homeActivity();
        if (home == null || home.packageName.equals(getPackageName())) {
            return;
        }
        if (home.packageName.contentEquals(orEmpty(e.getPackageName()))
                && home.name.contentEquals(orEmpty(e.getClassName()))
                && SystemClock.elapsedRealtime() - opened > 1000) {
            // Their home screen takes a moment to appear after the button is pressed.
            pressed = SystemClock.elapsedRealtime() - 1000;
            open();
        }
    }

    private static CharSequence orEmpty(CharSequence s) {
        return s == null ? "" : s;
    }

    private void open() {
        opened = SystemClock.elapsedRealtime();
        startActivity(new Intent(this, HomeActivity.class)
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_NO_ANIMATION));
    }

    @Override
    public void onInterrupt() {}
}
