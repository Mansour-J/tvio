package app.tvio;

import android.app.Activity;
import android.app.AlertDialog;
import android.content.Intent;
import android.net.Uri;
import android.os.Bundle;
import android.util.Log;

import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.nio.charset.StandardCharsets;

/**
 * Receives a background picture or a backup from another app, such as a file manager. Any
 * app can send one, so nothing happens until the user agrees.
 */
public final class ImportActivity extends Activity {
    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        Intent i = getIntent();
        Uri sent = i.getParcelableExtra(Intent.EXTRA_STREAM);
        Uri from = sent != null ? sent : i.getData();
        String type = i.getType();
        if (from == null || type == null) {
            finish();
            return;
        }
        boolean picture = type.startsWith("image/");
        new AlertDialog.Builder(this)
                .setMessage(picture ? R.string.use_picture : R.string.use_backup)
                .setPositiveButton(android.R.string.ok, (d, which) -> accept(from, picture))
                .setNegativeButton(android.R.string.cancel, null)
                .setOnDismissListener(d -> finish())
                .show();
    }

    private void accept(Uri from, boolean picture) {
        byte[] data;
        // Read here, before this screen goes away and takes its permission with it.
        try (InputStream in = getContentResolver().openInputStream(from)) {
            data = Pictures.read(in);
        } catch (IOException | RuntimeException e) {
            Log.w(Content.TAG, "cannot read what was sent", e);
            Native.unreadable();
            return;
        }
        Content.later(() -> {
            if (!picture) {
                Native.restore(new String(data, StandardCharsets.UTF_8));
                return;
            }
            try (OutputStream out = new FileOutputStream(Pictures.ownWallpaper())) {
                out.write(data);
                Native.newPicture();
            } catch (IOException e) {
                Log.w(Content.TAG, "cannot keep the picture", e);
                Native.unreadable();
            }
        });
        startActivity(new Intent(this, HomeActivity.class).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
    }
}
