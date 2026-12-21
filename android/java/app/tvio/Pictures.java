package app.tvio;

import android.content.ComponentName;
import android.content.pm.ActivityInfo;
import android.content.pm.PackageManager;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.graphics.Canvas;
import android.graphics.Color;
import android.graphics.Paint;
import android.graphics.Path;
import android.graphics.RectF;
import android.graphics.Typeface;
import android.graphics.drawable.AdaptiveIconDrawable;
import android.graphics.drawable.BitmapDrawable;
import android.graphics.drawable.Drawable;
import android.net.Uri;
import android.os.Build;
import android.text.TextPaint;
import android.text.TextUtils;
import android.util.Log;

import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.FileInputStream;
import java.io.IOException;
import java.io.InputStream;
import java.net.HttpURLConnection;
import java.net.URL;

/**
 * Gets pictures out of Android as plain pixels. Resizing, cropping and rounding are done by
 * the native side, which does them better and only once.
 */
final class Pictures {
    /** Largest file worth reading, and largest side worth keeping. */
    private static final int MAX_BYTES = 24 << 20;
    private static final int MAX_SIDE = 2048;

    private static final String[] WALLPAPERS =
            {"wallpaper.jpg", "wallpaper.jpeg", "wallpaper.png", "wallpaper.webp"};

    private Pictures() {}

    /** Null when there is no such picture. */
    static Bitmap load(int what, String text, int a, int b) {
        try {
            switch (what) {
                case Native.BANNER:
                    return banner(text, a, b);
                case Native.ICON:
                    return icon(text, b);
                case Native.POSTER:
                    return poster(text, a, b);
                case Native.TEXT:
                case Native.BOLD_TEXT:
                    return text(text, a, b, what == Native.BOLD_TEXT);
                case Native.WALLPAPER:
                    return wallpaper(a, b);
                default:
                    return null;
            }
        } catch (Exception | OutOfMemoryError e) {
            // Other apps' resources and other people's servers: anything can go wrong.
            Log.w(Content.TAG, "no picture for " + text + ": " + e);
            return null;
        }
    }

    private static ActivityInfo activity(String key) throws PackageManager.NameNotFoundException {
        int slash = key.indexOf('/');
        ComponentName c = new ComponentName(key.substring(0, slash), key.substring(slash + 1));
        return App.app.getPackageManager().getActivityInfo(c, 0);
    }

    private static Bitmap banner(String key, int w, int h) throws PackageManager.NameNotFoundException {
        PackageManager pm = App.app.getPackageManager();
        ActivityInfo a = activity(key);
        Drawable d = a.loadBanner(pm);
        if (d == null) {
            d = a.loadLogo(pm);
            // Some apps put a banner-shaped picture here; anything squarer is an icon.
            if (d == null || d.getIntrinsicWidth() < d.getIntrinsicHeight() * 1.5f) {
                return null;
            }
        }
        return draw(d, w, h);
    }

    private static Bitmap draw(Drawable d, int w, int h) {
        int dw = d.getIntrinsicWidth();
        int dh = d.getIntrinsicHeight();
        if (dw <= 0 || dh <= 0) {
            dw = w;
            dh = h;
        }
        float k = Math.min(1, (float) MAX_SIDE / Math.max(dw, dh));
        if (!(d instanceof BitmapDrawable)) {
            // Drawn from shapes, so ask for the size we need instead of scaling pixels.
            k = Math.max((float) w / dw, (float) h / dh);
        }
        Bitmap out = blank(Math.round(dw * k), Math.round(dh * k));
        d.setBounds(0, 0, out.getWidth(), out.getHeight());
        d.draw(new Canvas(out));
        return out;
    }

    private static Bitmap blank(int w, int h) {
        return Bitmap.createBitmap(Math.max(w, 1), Math.max(h, 1), Bitmap.Config.ARGB_8888);
    }

    /** At about twice the size it will be shown, so the native side can smooth the edges. */
    private static Bitmap icon(String key, int cardHeight) throws PackageManager.NameNotFoundException {
        Drawable d = activity(key).loadIcon(App.app.getPackageManager());
        int size = Math.max(Math.round(cardHeight * 1.24f), 48);
        if (Build.VERSION.SDK_INT < 26 || !(d instanceof AdaptiveIconDrawable)) {
            return draw(d, size, size);
        }
        // The device's own mask may be a circle or a square. Ours is always the same shape.
        AdaptiveIconDrawable a = (AdaptiveIconDrawable) d;
        Bitmap out = blank(size, size);
        Canvas c = new Canvas(out);
        Path shape = new Path();
        shape.addRoundRect(new RectF(0, 0, size, size), size * 0.22f, size * 0.22f, Path.Direction.CW);
        c.clipPath(shape);
        // Layers extend a quarter of the visible size beyond it on every side.
        int over = size / 4;
        for (Drawable layer : new Drawable[] {a.getBackground(), a.getForeground()}) {
            if (layer != null) {
                layer.setBounds(-over, -over, size + over, size + over);
                layer.draw(c);
            }
        }
        return out;
    }

    private static Bitmap poster(String address, int w, int h) throws IOException {
        Uri uri = Uri.parse(address);
        String scheme = uri.getScheme();
        if ("http".equals(scheme) || "https".equals(scheme)) {
            HttpURLConnection c = (HttpURLConnection) new URL(address).openConnection();
            c.setConnectTimeout(8000);
            c.setReadTimeout(8000);
            try (InputStream in = c.getInputStream()) {
                return decode(read(in), w, h);
            } finally {
                c.disconnect();
            }
        }
        try (InputStream in = App.app.getContentResolver().openInputStream(uri)) {
            return in == null ? null : decode(read(in), w, h);
        }
    }

    static byte[] read(InputStream in) throws IOException {
        ByteArrayOutputStream out = new ByteArrayOutputStream(1 << 16);
        byte[] buffer = new byte[1 << 15];
        for (int n = in.read(buffer); n >= 0; n = in.read(buffer)) {
            out.write(buffer, 0, n);
            if (out.size() > MAX_BYTES) {
                throw new IOException("larger than " + MAX_BYTES + " bytes");
            }
        }
        return out.toByteArray();
    }

    /** Decodes a picture, skipping detail that would not survive at this size anyway. */
    private static Bitmap decode(byte[] data, int w, int h) {
        BitmapFactory.Options o = new BitmapFactory.Options();
        o.inJustDecodeBounds = true;
        BitmapFactory.decodeByteArray(data, 0, data.length, o);
        if (o.outWidth <= 0 || o.outHeight <= 0) {
            return null;
        }
        o.inJustDecodeBounds = false;
        o.inSampleSize = 1;
        while (o.outWidth / (o.inSampleSize * 2) >= w && o.outHeight / (o.inSampleSize * 2) >= h) {
            o.inSampleSize *= 2;
        }
        o.inPreferredConfig = Bitmap.Config.ARGB_8888;
        Bitmap b = BitmapFactory.decodeByteArray(data, 0, data.length, o);
        if (b == null || b.getConfig() == Bitmap.Config.ARGB_8888) {
            return b;
        }
        return b.copy(Bitmap.Config.ARGB_8888, false);
    }

    /** Text in scripts the native side has no letters for, with its line at 6/5 of the size. */
    private static Bitmap text(String text, int px, int max, boolean bold) {
        TextPaint p = new TextPaint(Paint.ANTI_ALIAS_FLAG | Paint.SUBPIXEL_TEXT_FLAG);
        p.setTextSize(px);
        p.setColor(Color.WHITE);
        p.setTypeface(bold ? Typeface.DEFAULT_BOLD : Typeface.DEFAULT);
        String s = TextUtils.ellipsize(text, p, max, TextUtils.TruncateAt.END).toString();
        int w = (int) Math.ceil(p.measureText(s));
        Bitmap out = blank(Math.min(w, max), px * 8 / 5);
        new Canvas(out).drawText(s, 0, px * 6 / 5, p);
        return out;
    }

    /** Where a picture sent to Tvio from another app is kept. */
    static File ownWallpaper() {
        return new File(App.app.getFilesDir(), "wallpaper");
    }

    /** Whichever arrived last: one sent from another app, or one copied over from a computer. */
    private static Bitmap wallpaper(int w, int h) throws IOException {
        File newest = ownWallpaper();
        File shared = App.app.getExternalFilesDir(null);
        for (String name : WALLPAPERS) {
            File f = new File(shared, name);
            if (f.isFile() && f.lastModified() > newest.lastModified()) {
                newest = f;
            }
        }
        if (!newest.isFile()) {
            return null;
        }
        try (InputStream in = new FileInputStream(newest)) {
            return decode(read(in), w, h);
        }
    }
}
