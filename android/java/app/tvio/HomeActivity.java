package app.tvio;

import android.annotation.SuppressLint;
import android.app.Activity;
import android.content.Intent;
import android.graphics.PixelFormat;
import android.os.Bundle;
import android.os.SystemClock;
import android.view.KeyEvent;
import android.view.SurfaceHolder;
import android.view.View;

/**
 * The home screen. Takes the window's surface away from Android's view system and hands it to
 * the native side, so nothing here is ever measured, laid out or drawn by a view.
 */
public final class HomeActivity extends Activity implements SurfaceHolder.Callback2 {
    /** The home screen that exists right now, if any. Main thread only. Cleared in onDestroy. */
    @SuppressLint("StaticFieldLeak")
    static HomeActivity current;

    /** Longest it takes from the Home button to here, through another home screen. */
    private static final long DETOUR = 2000;

    private View anchor;
    /** When something last covered this screen. */
    private long covered;

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(null);
        current = this;
        getWindow().takeSurface(this);
        getWindow().setFormat(PixelFormat.RGBX_8888);
        // Never drawn. It gives buttons and screen readers somewhere to land.
        anchor = new View(this);
        anchor.setFocusable(true);
        anchor.setFocusableInTouchMode(true);
        anchor.setSystemUiVisibility(View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY
                | View.SYSTEM_UI_FLAG_FULLSCREEN | View.SYSTEM_UI_FLAG_HIDE_NAVIGATION
                | View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN | View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION
                | View.SYSTEM_UI_FLAG_LAYOUT_STABLE);
        setContentView(anchor);
        anchor.requestFocus();
    }

    @Override
    protected void onStart() {
        super.onStart();
        Native.visible(true);
        Content.shown();
    }

    @Override
    protected void onStop() {
        super.onStop();
        Native.visible(false);
        Content.hidden();
    }

    @Override
    protected void onDestroy() {
        super.onDestroy();
        if (current == this) {
            current = null;
        }
    }

    /** Home was pressed. Coming back from an app, stay put; already here, go to the top. */
    @Override
    protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        // Some televisions put their own home screen in front of ours before HomeKeyService
        // brings us back. The button was still pressed here if we were in front at the time.
        long pressed = HomeKeyService.pressed;
        boolean detour = SystemClock.elapsedRealtime() - pressed < DETOUR && covered >= pressed;
        if (hasWindowFocus() || detour) {
            Native.key(KeyEvent.KEYCODE_HOME, false, 0);
        }
    }

    @Override
    public void onWindowFocusChanged(boolean focused) {
        if (!focused) {
            covered = SystemClock.elapsedRealtime();
        }
    }

    @Override
    public boolean dispatchKeyEvent(KeyEvent e) {
        // A cancelled release means the press ended up somewhere else.
        if (e.isCanceled()) {
            return true;
        }
        return Native.key(e.getKeyCode(), e.getAction() == KeyEvent.ACTION_UP, e.getRepeatCount())
                || super.dispatchKeyEvent(e);
    }

    @Override
    public void onRequestPermissionsResult(int code, String[] names, int[] results) {
        Content.permissionsChanged();
    }

    void announce(String text) {
        anchor.announceForAccessibility(text);
    }

    @Override
    public void surfaceCreated(SurfaceHolder holder) {}

    @Override
    public void surfaceChanged(SurfaceHolder holder, int format, int width, int height) {
        Native.window(holder.getSurface(), getWindowManager().getDefaultDisplay().getRefreshRate());
    }

    @Override
    public void surfaceRedrawNeeded(SurfaceHolder holder) {
        Native.redraw();
    }

    @Override
    public void surfaceDestroyed(SurfaceHolder holder) {
        Native.window(null, 0);
    }
}
