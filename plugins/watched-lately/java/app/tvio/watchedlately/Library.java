package app.tvio.watchedlately;

import android.content.ContentProvider;
import android.content.ContentValues;
import android.content.Intent;
import android.database.Cursor;
import android.database.MatrixCursor;
import android.net.Uri;
import android.os.ParcelFileDescriptor;

import app.tvio.watchedlately.core.Account;
import app.tvio.watchedlately.core.Json;

import java.io.FileNotFoundException;
import java.io.IOException;
import java.util.Arrays;
import java.util.HashSet;
import java.util.List;
import java.util.Set;

/**
 * What Tvio reads: "Watched Lately" (part way through, newest first, as a spotlight if the
 * user allows them), "Up next", and "Latest" (newly added) if switched on in the setup
 * screen. With nothing connected yet, the first row holds one card that opens the setup
 * screen. See docs/PLUGINS.md for the contract.
 */
public final class Library extends ContentProvider {
    /** Tvio, and its development build. Nobody else is told anything. */
    private static final Set<String> TVIO = new HashSet<>(Arrays.asList("app.tvio", "app.tvio.dev"));
    private static final String[] ROW = {"id", "title", "style"};
    private static final String[] ITEM = {"id", "title", "detail", "progress", "poster", "intent", "summary",
            "tall", "art", "code", "episode", "tags", "length", "position"};

    @Override
    public boolean onCreate() {
        return true;
    }

    private boolean fromTvio() {
        String caller = getCallingPackage();
        return caller != null && TVIO.contains(caller);
    }

    @Override
    public Cursor query(Uri uri, String[] projection, String selection, String[] args, String order) {
        if (!fromTvio()) {
            return null;
        }
        Store s = Store.get(getContext());
        s.refresh(false);
        Json.Obj shown = s.shown();
        List<String> path = uri.getPathSegments();
        boolean none = s.accounts.all().isEmpty();
        if (path.size() == 1 && path.get(0).equals("rows")) {
            MatrixCursor c = new MatrixCursor(ROW);
            boolean titles = !none && shown.arr("lately").size() > 0;
            if (titles || none || shown.obj("trouble").keys().size() > 0) {
                // Large only for real titles: a card asking to connect something is a small one.
                c.addRow(new Object[] {"lately", getContext().getString(R.string.row_lately), titles ? "spotlight" : ""});
            }
            if (!none && shown.arr("next").size() > 0) {
                c.addRow(new Object[] {"next", getContext().getString(R.string.row_next), ""});
            }
            if (!none && s.accounts.latest() && shown.arr("latest").size() > 0) {
                c.addRow(new Object[] {"latest", getContext().getString(R.string.row_latest), ""});
            }
            return c;
        }
        if (path.size() == 3 && path.get(0).equals("rows") && path.get(2).equals("items")) {
            MatrixCursor c = new MatrixCursor(ITEM);
            String row = path.get(1);
            if (none) {
                if (row.equals("lately")) {
                    c.addRow(card("connect", R.string.card_connect, getContext().getString(R.string.card_connect_detail)));
                }
                return c;
            }
            if (row.equals("latest") && !s.accounts.latest()) {
                return c;
            }
            Json.Arr items = shown.arr(row.equals("next") || row.equals("latest") ? row : "lately");
            for (Json.Obj i : items.objs()) {
                c.addRow(new Object[] {i.str("id"), i.str("title"), i.str("detail"), progress(i),
                        address(i.str("picture")), open(i), i.str("summary"), address(i.str("tall")),
                        address(i.str("picture")), i.str("code"), i.str("episode"), i.str("tags"),
                        i.num("length", 0), i.num("at", 0)});
            }
            if (row.equals("lately") && items.size() == 0) {
                // Nothing to show, and something wrong: say what, rather than show nothing.
                for (String id : shown.obj("trouble").keys()) {
                    Account a = s.accounts.find(id);
                    if (a != null) {
                        String what = a.describe() + ": " + shown.obj("trouble").str(id);
                        c.addRow(card("trouble-" + id, R.string.card_trouble, what));
                    }
                }
            }
            return c;
        }
        return null;
    }

    private Object[] card(String id, int title, String detail) {
        Intent i = new Intent().setClassName(getContext(), Setup.class.getName());
        return new Object[] {id, getContext().getString(title), detail, null, "", i.toUri(Intent.URI_INTENT_SCHEME), "",
                "", "", "", "", "", 0, 0};
    }

    private static Float progress(Json.Obj i) {
        return i.has("progress") ? (float) i.dbl("progress", 0) : null;
    }

    private static String address(String p) {
        return p.isEmpty() ? "" : "content://" + Store.AUTHORITY + "/pictures/" + p;
    }

    private String open(Json.Obj i) {
        Intent intent = new Intent().setClassName(getContext(), Open.class.getName())
                .putExtra(Open.LINK, i.str("link")).putExtra(Open.SIGNATURE, i.str("sig"));
        return intent.toUri(Intent.URI_INTENT_SCHEME);
    }

    @Override
    public ParcelFileDescriptor openFile(Uri uri, String mode) throws FileNotFoundException {
        List<String> path = uri.getPathSegments();
        if (!fromTvio() || !"r".equals(mode) || path.size() != 2 || !path.get(0).equals("pictures")) {
            throw new FileNotFoundException(uri.toString());
        }
        try {
            // Tvio asks from a thread of its own, so waiting here for a server is fine.
            return ParcelFileDescriptor.open(Store.get(getContext()).picture(path.get(1)),
                    ParcelFileDescriptor.MODE_READ_ONLY);
        } catch (IOException e) {
            throw new FileNotFoundException(uri + ": " + e.getMessage());
        }
    }

    @Override
    public String getType(Uri uri) {
        return uri.getPathSegments().size() == 2 ? "image/*" : null;
    }

    @Override
    public Uri insert(Uri uri, ContentValues values) {
        return null;
    }

    @Override
    public int delete(Uri uri, String selection, String[] args) {
        return 0;
    }

    @Override
    public int update(Uri uri, ContentValues values, String selection, String[] args) {
        return 0;
    }
}
