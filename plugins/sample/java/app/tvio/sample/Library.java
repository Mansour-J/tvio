package app.tvio.sample;

import android.content.ContentProvider;
import android.content.ContentValues;
import android.content.Intent;
import android.content.res.AssetFileDescriptor;
import android.database.Cursor;
import android.database.MatrixCursor;
import android.net.Uri;

import java.io.BufferedReader;
import java.io.FileNotFoundException;
import java.io.IOException;
import java.io.InputStreamReader;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.HashSet;
import java.util.List;
import java.util.Set;

/**
 * Everything a Tvio plugin has to do. Tvio asks:
 *
 * <ul>
 *   <li>{@code content://<authority>/rows}: columns id, title and style. A style of
 *       "spotlight" asks for the row to be shown large, if the user allows spotlights.
 *   <li>{@code content://<authority>/rows/<id>/items}: columns id, title, detail, progress (0
 *       to 1, or null), poster (an https or content address), intent (an intent: address,
 *       which is what OK opens) and summary.
 * </ul>
 *
 * <p>When something changes, call {@code notifyChange} on any address under the authority
 * and Tvio asks again. This one serves a fixed list from its assets.
 */
public final class Library extends ContentProvider {
    private static final String AUTHORITY = "app.tvio.sample";
    /** Tvio, and its development build. Nobody else is told anything. */
    private static final Set<String> TVIO = new HashSet<>(Arrays.asList("app.tvio", "app.tvio.dev"));

    private static final String[] ROW = {"id", "title", "style"};
    private static final String[] ITEM = {"id", "title", "detail", "progress", "poster", "intent", "summary"};

    private final List<String[]> rows = new ArrayList<>();
    private final List<String[]> items = new ArrayList<>();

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
        load();
        List<String> path = uri.getPathSegments();
        if (path.size() == 1 && path.get(0).equals("rows")) {
            MatrixCursor c = new MatrixCursor(ROW);
            for (String[] r : rows) {
                c.addRow(new Object[] {r[1], r[2], r.length > 3 ? r[3] : ""});
            }
            return c;
        }
        if (path.size() == 3 && path.get(0).equals("rows") && path.get(2).equals("items")) {
            MatrixCursor c = new MatrixCursor(ITEM);
            for (String[] i : items) {
                // item, row, id, title, detail, progress, summary
                if (i[1].equals(path.get(1))) {
                    Float progress = i[5].isEmpty() ? null : Float.valueOf(i[5]);
                    c.addRow(new Object[] {i[2], i[3], i[4], progress, poster(i[2]), play(i[3]), i[6]});
                }
            }
            return c;
        }
        return null;
    }

    private static String poster(String id) {
        return "content://" + AUTHORITY + "/posters/" + id + ".png";
    }

    private String play(String title) {
        Intent i = new Intent().setClassName(getContext(), Play.class.getName()).putExtra(Play.TITLE, title);
        return i.toUri(Intent.URI_INTENT_SCHEME);
    }

    @Override
    public AssetFileDescriptor openAssetFile(Uri uri, String mode) throws FileNotFoundException {
        List<String> path = uri.getPathSegments();
        boolean poster = path.size() == 2 && path.get(0).equals("posters")
                && path.get(1).matches("[a-z0-9-]+\\.png");
        if (!fromTvio() || !poster || !"r".equals(mode)) {
            throw new FileNotFoundException(uri.toString());
        }
        try {
            // Assets are stored uncompressed, so they can be handed over as they are.
            return getContext().getAssets().openFd("posters/" + path.get(1));
        } catch (IOException e) {
            throw new FileNotFoundException(uri.toString());
        }
    }

    /** Reads the list once: rows, and each row's titles after it. */
    private synchronized void load() {
        if (!rows.isEmpty()) {
            return;
        }
        String row = "";
        try (BufferedReader in = new BufferedReader(new InputStreamReader(
                getContext().getAssets().open("catalogue.tsv"), StandardCharsets.UTF_8))) {
            for (String line = in.readLine(); line != null; line = in.readLine()) {
                String[] f = line.split("\t", -1);
                if (f[0].equals("row") && f.length >= 3) {
                    rows.add(f);
                    row = f[1];
                } else if (f[0].equals("item") && f.length == 6) {
                    items.add(new String[] {"item", row, f[1], f[2], f[3], f[4], f[5]});
                }
            }
        } catch (IOException e) {
            rows.clear();
            items.clear();
        }
    }

    @Override
    public String getType(Uri uri) {
        return uri.getPathSegments().size() == 2 ? "image/png" : null;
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
