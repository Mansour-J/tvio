package app.tvio.watchedlately;

import android.app.Activity;
import android.content.ActivityNotFoundException;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.net.Uri;
import android.os.Bundle;
import android.util.Log;
import android.widget.Toast;

import app.tvio.watchedlately.core.Account;
import app.tvio.watchedlately.core.Http;
import app.tvio.watchedlately.core.Json;
import app.tvio.watchedlately.core.Kodi;
import app.tvio.watchedlately.core.Lately;
import app.tvio.watchedlately.core.Links;

import java.io.IOException;

/**
 * Opens a title in its service's own app, as near to the title as that app allows. Only
 * links the plugin made itself are followed: each carries a signature only this
 * installation can make, so other apps can't use this screen.
 */
public final class Open extends Activity {
    static final String LINK = "link";
    static final String SIGNATURE = "sig";

    static final String PLEX = "com.plexapp.android";
    static final String JELLYFIN_TV = "org.jellyfin.androidtv";
    static final String JELLYFIN = "org.jellyfin.mobile";
    static final String EMBY_TV = "tv.emby.embyatv";
    static final String EMBY = "com.mb.android";
    static final String KODI = "org.xbmc.kodi";
    static final String STREMIO = "com.stremio.one";

    @Override
    protected void onCreate(Bundle saved) {
        super.onCreate(saved);
        Store s = Store.get(this);
        Intent in = getIntent();
        Json.Obj link = Links.check(s.accounts.key(), in.getStringExtra(LINK), in.getStringExtra(SIGNATURE));
        Account a = link == null ? null : s.accounts.find(link.str("account"));
        if (a == null) {
            finish();
            return;
        }
        Json.Obj what = link.obj("open");
        switch (a.service) {
            case PLEX:
                plex(what);
                break;
            case JELLYFIN:
                jellyfin(what);
                break;
            case EMBY:
                emby(what);
                break;
            case KODI:
                kodi(s, a, what);
                return;
            case STREMIO:
                stremio(what);
                break;
        }
        finish();
    }

    /** Plex's app takes its own plex: addresses; failing that, it opens at its home screen. */
    private void plex(Json.Obj w) {
        String key = w.str("key");
        String server = w.str("server");
        if (key.matches("\\d+") && server.matches("[0-9a-fA-F]+")) {
            Uri title = Uri.parse("plex://server://" + server + "/com.plexapp.plugins.library/library/metadata/" + key);
            if (start(new Intent(Intent.ACTION_VIEW, title).setPackage(PLEX))) {
                return;
            }
        }
        launch("Plex", PLEX);
    }

    /** Jellyfin's TV app opens a title's page when started with its id. */
    private void jellyfin(Json.Obj w) {
        String item = w.str("item");
        if (item.matches("[0-9a-fA-F-]+")) {
            Intent i = new Intent(Intent.ACTION_MAIN).setClassName(JELLYFIN_TV, JELLYFIN_TV + ".ui.startup.StartupActivity")
                    .putExtra("ItemId", item).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_CLEAR_TASK);
            if (start(i)) {
                return;
            }
        }
        launch("Jellyfin", JELLYFIN_TV, JELLYFIN);
    }

    private void emby(Json.Obj w) {
        Intent tv = getPackageManager().getLeanbackLaunchIntentForPackage(EMBY_TV);
        String item = w.str("item");
        if (tv != null && item.matches("[0-9a-fA-F-]+") && start(tv.putExtra("ItemId", item))) {
            return;
        }
        launch("Emby", EMBY_TV, EMBY);
    }

    /** Kodi is asked to play it, wherever Kodi is; if Kodi is on this television, it comes up. */
    private void kodi(Store s, Account a, Json.Obj w) {
        String kind = w.str("kind");
        String id = w.str("id");
        if (!(kind.equals("movie") || kind.equals("episode")) || !id.matches("\\d{1,9}")) {
            finish();
            return;
        }
        Kodi kodi = (Kodi) s.lately.source(Account.Service.KODI);
        new Thread(() -> {
            String trouble = null;
            try {
                kodi.play(a, kind, Long.parseLong(id));
            } catch (IOException e) {
                trouble = Lately.words(e);
                Log.w(Store.TAG, "Kodi didn't play " + kind + " " + id + " at " + Http.safe(a.server), e);
            }
            String said = trouble;
            runOnUiThread(() -> {
                if (said != null) {
                    say(getString(R.string.kodi_failed, a.name, said));
                } else if (!launch(null, KODI)) {
                    say(getString(R.string.kodi_playing, a.name));
                }
                finish();
            });
        }, "kodi").start();
    }

    /** Stremio's app opens a title's page from a stremio: address. */
    private void stremio(Json.Obj w) {
        String type = w.str("type");
        String id = w.str("id");
        String video = w.str("video");
        if (type.matches("[a-z]+") && !id.isEmpty()) {
            String path = "stremio:///detail/" + type + "/" + Http.enc(id) + (video.isEmpty() ? "" : "/" + Http.enc(video));
            if (start(new Intent(Intent.ACTION_VIEW, Uri.parse(path)).setPackage(STREMIO))) {
                return;
            }
        }
        launch("Stremio", STREMIO);
    }

    /** Opens the first of these apps that is installed. Says so if none is. */
    private boolean launch(String name, String... packages) {
        PackageManager pm = getPackageManager();
        for (String p : packages) {
            Intent i = pm.getLeanbackLaunchIntentForPackage(p);
            if (i == null) {
                i = pm.getLaunchIntentForPackage(p);
            }
            if (i != null && start(i)) {
                return true;
            }
        }
        if (name != null) {
            say(getString(R.string.no_app, name));
        }
        return false;
    }

    /** Opens it if some app takes it. Intent.resolveActivity would trust a named class unseen. */
    private boolean start(Intent i) {
        if (getPackageManager().resolveActivity(i, 0) == null) {
            return false;
        }
        try {
            startActivity(i.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
            return true;
        } catch (ActivityNotFoundException | SecurityException e) {
            Log.w(Store.TAG, "couldn't open " + i + ": " + e);
            return false;
        }
    }

    private void say(String text) {
        Toast.makeText(getApplicationContext(), text, Toast.LENGTH_LONG).show();
    }
}
