package app.tvio.watchedlately.core;

import java.io.IOException;
import java.util.ArrayList;
import java.util.Collections;
import java.util.List;
import java.util.Map;

/**
 * Stremio. Signing in is by code: Stremio's link service gives one, the user opens it on a
 * phone or computer where they are signed in, and the service then hands us a key. The
 * library comes from Stremio's own servers, as it does for Stremio's apps. It has no Latest:
 * Stremio's library is only what the user saved themselves, and the catalogues it streams
 * from belong to its add-ons, not to the user.
 */
public final class Stremio implements Source {
    private final String link;
    private final String api;
    private final String pictures;

    /** Where each part of Stremio is; tests point these elsewhere. */
    public Stremio(String link, String api, String pictures) {
        this.link = link;
        this.api = api;
        this.pictures = pictures;
    }

    /** A code for the user to open, and where. */
    public static final class Code {
        public final String code;
        /** The page the user opens to approve it. */
        public final String page;
        /** A picture of a QR code for that page. */
        public final String qr;

        Code(String code, String page, String qr) {
            this.code = code;
            this.page = page;
            this.qr = qr;
        }
    }

    public Code code() throws IOException {
        Json.Obj r = Http.get(link + "/api/v2/create?type=Create").object().obj("result");
        if (!r.bool("success") || r.str("code").isEmpty()) {
            throw new IOException("Stremio gave no code");
        }
        return new Code(r.str("code"), r.str("link"), r.str("qrcode"));
    }

    /** The account once the code has been approved; null until then. */
    public Account done(String id, Code c) throws IOException {
        Json.Obj r = Http.get(link + "/api/v2/read?type=Read&code=" + Http.enc(c.code)).object();
        String key = r.obj("result").str("authKey");
        if (key.isEmpty()) {
            return null;
        }
        Account a = new Account(id, Account.Service.STREMIO);
        a.name = "Stremio";
        a.token = key;
        return a;
    }

    @Override
    public Found read(Account a, int most, boolean latest) throws IOException {
        // Each item's last change, then the most recent ones in full.
        Json.Obj ask = new Json.Obj().put("authKey", a.token).put("collection", "libraryItem");
        List<Object[]> changed = new ArrayList<>();
        Json.Arr meta = result(Http.post(api + "/api/datastoreMeta").json(ask).object());
        for (int j = 0; j < meta.size(); j++) {
            Object m = meta.get(j);
            if (m instanceof Json.Arr && ((Json.Arr) m).size() >= 2 && ((Json.Arr) m).get(0) instanceof String) {
                Json.Arr p = (Json.Arr) m;
                changed.add(new Object[] {p.get(0), when(p.get(1))});
            }
        }
        Collections.sort(changed, (x, y) -> Long.compare((Long) y[1], (Long) x[1]));
        Json.Arr ids = new Json.Arr();
        for (int i = 0; i < changed.size() && i < Math.max(most * 5, 50); i++) {
            ids.add(changed.get(i)[0]);
        }
        Found f = new Found();
        if (ids.size() == 0) {
            return f;
        }
        Json.Obj get = new Json.Obj().put("authKey", a.token).put("collection", "libraryItem").put("ids", ids)
                .put("all", false);
        List<Title> all = new ArrayList<>();
        for (Json.Obj item : result(Http.post(api + "/api/datastoreGet").json(get).object()).objs()) {
            Title t = title(a, item);
            if (t != null) {
                all.add(t);
            }
        }
        Collections.sort(all, (x, y) -> Long.compare(y.when, x.when));
        for (Title t : all) {
            if (f.lately.size() < most) {
                f.lately.add(t);
            }
        }
        return f;
    }

    /** Stremio's answers are wrapped: a result, or an error that is usually a lost session. */
    private static Json.Arr result(Json.Obj answer) throws IOException {
        if (answer.has("error")) {
            Json.Obj e = answer.obj("error");
            // Code 1 is "Session not found": the key was signed out elsewhere.
            if (e.num("code", 0) == 1) {
                throw new SignedOut(e.str("message"));
            }
            throw new IOException("Stremio said: " + e.str("message"));
        }
        return answer.arr("result");
    }

    /** As Stremio's apps decide what goes in Continue Watching. */
    Title title(Account a, Json.Obj item) {
        String id = item.str("_id");
        String type = item.str("type");
        Json.Obj s = item.obj("state");
        boolean kept = !item.bool("removed") || item.bool("temp");
        long offset = s.num("timeOffset", 0);
        if (id.isEmpty() || type.isEmpty() || type.equals("other") || !kept || offset <= 0) {
            return null;
        }
        String video = s.str("video_id");
        Title t = new Title(a, id, Title.Open.of("app", "stremio", "type", type, "id", id, "video", video));
        t.name = item.str("name");
        // An episode's id is the series' and then season:episode; ids can have colons themselves.
        String[] parts = video.startsWith(id + ":") ? video.substring(id.length() + 1).split(":") : new String[0];
        if (type.equals("series") && parts.length == 2 && parts[0].matches("\\d+") && parts[1].matches("\\d+")) {
            t.episode = "S" + parts[0] + " E" + parts[1];
        }
        long duration = s.num("duration", 0);
        if (duration > 0) {
            t.progress = Math.min(1, (double) offset / duration);
            t.minutesLeft = (duration - offset) / 60_000;
            t.length = duration / 1000;
        } else {
            t.progress = 0.01;
        }
        t.when = Math.max(Time.iso(s.str("lastWatched")), when(item.get("_mtime")));
        t.at = offset / 1000;
        t.tall = item.str("poster").startsWith("https://") ? item.str("poster") : "";
        // Cinemeta's titles have wide backgrounds; anything else has its poster.
        t.picture = id.matches("tt\\d+") ? pictures + "/background/medium/" + id + "/img" : item.str("poster");
        if (!t.picture.startsWith("https://")) {
            t.picture = "";
        }
        return t;
    }

    private static long when(Object o) {
        if (o instanceof Number) {
            return ((Number) o).longValue();
        }
        return o instanceof String ? Time.iso((String) o) : 0;
    }

    @Override
    public Map<String, String> pictureHeaders(Account a) {
        // Its pictures are public: nothing of the user's goes with them.
        return Collections.emptyMap();
    }

    /** The key no longer works: sign in again. */
    public static final class SignedOut extends IOException {
        private static final long serialVersionUID = 1L;

        SignedOut(String why) {
            super(why);
        }
    }
}
