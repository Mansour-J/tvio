package app.tvio.watchedlately.core;

import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.util.Collections;
import java.util.HashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.TimeZone;

/**
 * Kodi, over its JSON-RPC web interface: Kodi's Settings, Services, Control, "Allow remote
 * control via HTTP". Kodi keeps no list of what comes next, so it is worked out: the first
 * episode not yet watched of each series that was being watched. Latest is Kodi's own
 * recently added films and episodes, mixed by when each was added.
 */
public final class Kodi implements Source {
    public static final int PORT = 8080;
    private final TimeZone zone;

    public Kodi(TimeZone zone) {
        this.zone = zone;
    }

    /** An account for a Kodi at this address; the password is kept, as Kodi has no tokens. */
    public static Account account(String id, String server, String user, String password) {
        Account a = new Account(id, Account.Service.KODI);
        a.server = server;
        a.name = "Kodi";
        if (!user.isEmpty()) {
            a.extra.put("user", user).put("password", password);
        }
        return a;
    }

    /** Checks that Kodi answers, and learns what it calls itself. */
    public void check(Account a) throws IOException {
        Object pong = call(a, "JSONRPC.Ping", new Json.Obj());
        if (!"pong".equals(pong)) {
            throw new IOException("that doesn't look like Kodi");
        }
        try {
            Object info = call(a, "XBMC.GetInfoLabels", new Json.Obj().put("labels", Json.Arr.of("System.FriendlyName")));
            String name = info instanceof Json.Obj ? ((Json.Obj) info).str("System.FriendlyName") : "";
            a.name = name.isEmpty() ? "Kodi" : name;
        } catch (IOException e) {
            a.name = "Kodi";
        }
    }

    @Override
    public Found read(Account a, int most, boolean latest) throws IOException {
        Found f = new Found();
        Json.Obj movies = result(call(a, "VideoLibrary.GetMovies", recent(most,
                "title", "year", "genre", "mpaa", "runtime", "plot", "art", "resume", "lastplayed")));
        Json.Obj episodes = result(call(a, "VideoLibrary.GetEpisodes", recent(most,
                "title", "showtitle", "season", "episode", "runtime", "plot", "art", "resume",
                "lastplayed", "tvshowid")));
        Set<Long> following = new HashSet<>();
        for (Json.Obj m : movies.arr("movies").objs()) {
            add(f.lately, movie(a, m));
        }
        for (Json.Obj e : episodes.arr("episodes").objs()) {
            if (add(f.lately, episode(a, e))) {
                following.add(e.num("tvshowid", -1));
            }
        }
        Collections.sort(f.lately, (x, y) -> Long.compare(y.when, x.when));
        while (f.lately.size() > most) {
            f.lately.remove(f.lately.size() - 1);
        }

        // Series watched lately, and the first episode of each not yet seen.
        Json.Obj shows = result(call(a, "VideoLibrary.GetTVShows", new Json.Obj()
                .put("properties", Json.Arr.of("title", "lastplayed"))
                .put("sort", new Json.Obj().put("method", "lastplayed").put("order", "descending"))
                .put("filter", new Json.Obj().put("field", "inprogress").put("operator", "true").put("value", ""))
                .put("limits", new Json.Obj().put("start", 0).put("end", most))));
        for (Json.Obj s : shows.arr("tvshows").objs()) {
            long show = s.num("tvshowid", -1);
            if (show < 0 || following.contains(show) || f.next.size() >= most) {
                continue;
            }
            Json.Obj unseen = new Json.Obj().put("and", Json.Arr.of(
                    new Json.Obj().put("field", "playcount").put("operator", "is").put("value", "0"),
                    new Json.Obj().put("field", "season").put("operator", "greaterthan").put("value", "0")));
            Json.Obj params = new Json.Obj().put("tvshowid", show)
                    .put("properties", Json.Arr.of("title", "showtitle", "season", "episode", "runtime", "plot", "art",
                            "lastplayed"))
                    .put("sort", new Json.Obj().put("method", "episode").put("order", "ascending"))
                    .put("filter", unseen)
                    .put("limits", new Json.Obj().put("start", 0).put("end", 1));
            for (Json.Obj e : result(call(a, "VideoLibrary.GetEpisodes", params)).arr("episodes").objs()) {
                Title t = episode(a, e);
                if (t != null) {
                    t.when = Time.local(s.str("lastplayed"), zone);
                    f.next.add(t);
                }
            }
        }
        if (latest) {
            latest(a, most, f);
        }
        return f;
    }

    /** Films and episodes Kodi added lately, newest first. */
    private void latest(Account a, int most, Found f) throws IOException {
        Json.Obj limits = new Json.Obj().put("start", 0).put("end", most);
        Json.Obj movies;
        Json.Obj episodes;
        try {
            movies = result(call(a, "VideoLibrary.GetRecentlyAddedMovies", new Json.Obj().put("limits", limits)
                    .put("properties", Json.Arr.of("title", "year", "genre", "mpaa", "runtime", "plot", "art", "resume", "dateadded"))));
            episodes = result(call(a, "VideoLibrary.GetRecentlyAddedEpisodes", new Json.Obj().put("limits", limits)
                    .put("properties", Json.Arr.of("title", "showtitle", "season", "episode", "runtime", "plot", "art", "resume",
                            "dateadded"))));
        } catch (Http.Refused e) {
            if (e.signedOut()) {
                throw e;
            }
            return;
        } catch (IOException e) {
            return;
        }
        for (Json.Obj m : movies.arr("movies").objs()) {
            added(f.latest, movie(a, m), m);
        }
        for (Json.Obj e : episodes.arr("episodes").objs()) {
            added(f.latest, episode(a, e), e);
        }
        Collections.sort(f.latest, (x, y) -> Long.compare(y.when, x.when));
        while (f.latest.size() > most) {
            f.latest.remove(f.latest.size() - 1);
        }
    }

    private void added(List<Title> to, Title t, Json.Obj o) {
        if (t != null) {
            t.when = Time.local(o.str("dateadded"), zone);
            to.add(t);
        }
    }

    private static boolean add(List<Title> to, Title t) {
        return t != null && to.add(t);
    }

    private static Json.Obj recent(int most, String... properties) {
        return new Json.Obj().put("properties", Json.Arr.of((Object[]) properties))
                .put("sort", new Json.Obj().put("method", "lastplayed").put("order", "descending"))
                .put("filter", new Json.Obj().put("field", "inprogress").put("operator", "true").put("value", ""))
                .put("limits", new Json.Obj().put("start", 0).put("end", most));
    }

    Title movie(Account a, Json.Obj m) {
        long id = m.num("movieid", -1);
        if (id < 0) {
            return null;
        }
        Title t = new Title(a, "m" + id, Title.Open.of("app", "kodi", "kind", "movie", "id", String.valueOf(id)));
        t.name = m.str("title");
        t.year = (int) m.num("year", 0);
        fill(a, t, m, "fanart", "thumb", "poster");
        return t;
    }

    Title episode(Account a, Json.Obj e) {
        long id = e.num("episodeid", -1);
        if (id < 0) {
            return null;
        }
        Title t = new Title(a, "e" + id, Title.Open.of("app", "kodi", "kind", "episode", "id", String.valueOf(id)));
        t.name = e.str("showtitle");
        t.episode = "S" + e.num("season", 0) + " E" + e.num("episode", 0);
        t.episodeName = e.str("title");
        fill(a, t, e, "tvshow.fanart", "thumb", "fanart", "tvshow.poster");
        return t;
    }

    private void fill(Account a, Title t, Json.Obj o, String... art) {
        Json.Obj resume = o.obj("resume");
        double position = resume.dbl("position", 0);
        double total = resume.dbl("total", 0);
        if (position > 0 && total > 0) {
            t.progress = Math.min(1, position / total);
            t.minutesLeft = Math.round((total - position) / 60);
        }
        t.when = Time.local(o.str("lastplayed"), zone);
        t.length = total > 0 ? Math.round(total) : o.num("runtime", 0);
        t.at = Math.round(position);
        for (String g : o.arr("genre").strs()) {
            t.genre(g);
        }
        t.rating = o.str("mpaa").replaceFirst("(?i)^rated ", "");
        t.summary = o.str("plot");
        t.picture = image(a, o, art);
        t.tall = image(a, o, "tvshow.poster", "season.poster", "poster");
    }

    /** The first of these the library has. */
    private static String image(Account a, Json.Obj o, String... art) {
        for (String k : art) {
            String image = o.obj("art").str(k);
            if (image.startsWith("image://")) {
                return a.server + "/image/" + Http.enc(image);
            }
        }
        return "";
    }

    /** Asks Kodi to play something, from where it was left. */
    public void play(Account a, String kind, long id) throws IOException {
        String key = kind.equals("movie") ? "movieid" : "episodeid";
        call(a, "Player.Open", new Json.Obj().put("item", new Json.Obj().put(key, id))
                .put("options", new Json.Obj().put("resume", true)));
    }

    Object call(Account a, String method, Json.Obj params) throws IOException {
        Json.Obj ask = new Json.Obj().put("jsonrpc", "2.0").put("id", 1).put("method", method).put("params", params);
        Json.Obj answer = Http.post(a.server + "/jsonrpc").headers(pictureHeaders(a)).json(ask).object();
        if (answer.has("error")) {
            throw new IOException("Kodi said no to " + method + ": " + answer.obj("error").str("message"));
        }
        return answer.get("result");
    }

    private static Json.Obj result(Object o) {
        return o instanceof Json.Obj ? (Json.Obj) o : new Json.Obj();
    }

    @Override
    public Map<String, String> pictureHeaders(Account a) {
        String user = a.extra.str("user");
        if (user.isEmpty()) {
            return Collections.emptyMap();
        }
        String pair = user + ":" + a.extra.str("password");
        return Collections.singletonMap("Authorization", "Basic " + base64(pair.getBytes(StandardCharsets.UTF_8)));
    }

    /** java.util.Base64 only arrived in Android 8. */
    static String base64(byte[] b) {
        String abc = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        StringBuilder s = new StringBuilder();
        for (int i = 0; i < b.length; i += 3) {
            int n = (b[i] & 0xff) << 16 | (i + 1 < b.length ? (b[i + 1] & 0xff) << 8 : 0)
                    | (i + 2 < b.length ? b[i + 2] & 0xff : 0);
            s.append(abc.charAt(n >> 18 & 63)).append(abc.charAt(n >> 12 & 63));
            s.append(i + 1 < b.length ? abc.charAt(n >> 6 & 63) : '=');
            s.append(i + 2 < b.length ? abc.charAt(n & 63) : '=');
        }
        return s.toString();
    }
}
