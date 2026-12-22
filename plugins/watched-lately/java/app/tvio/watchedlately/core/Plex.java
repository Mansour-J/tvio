package app.tvio.watchedlately.core;

import java.io.IOException;
import java.util.ArrayList;
import java.util.Collections;
import java.util.List;
import java.util.Map;

/**
 * Plex. Signing in is by code: we ask plex.tv for one, the user enters it at plex.tv/link,
 * and plex.tv then gives us a token. With it we list the user's servers and read the chosen
 * one's Continue Watching, which holds both what is part way through and what is next.
 * Latest is the server's Recently Added, where new episodes of one season come as the season.
 */
public final class Plex implements Source {
    /** Where plex.tv is; tests point this elsewhere. */
    private final String web;
    private final Client client;

    public Plex(Client client, String web) {
        this.client = client;
        this.web = web;
    }

    // ----- Signing in ------------------------------------------------------------------------

    /** A code for the user to enter at plex.tv/link. */
    public static final class Pin {
        public final long id;
        public final String code;
        /** A picture of a QR code that leads to the same place. */
        public final String qr;

        Pin(long id, String code, String qr) {
            this.id = id;
            this.code = code;
            this.qr = qr;
        }
    }

    public Pin pin() throws IOException {
        Json.Obj p = Http.post(web + "/api/v2/pins").headers(who(null)).object();
        if (p.num("id", 0) == 0 || p.str("code").isEmpty()) {
            throw new IOException("plex.tv gave no code");
        }
        return new Pin(p.num("id", 0), p.str("code"), p.str("qr"));
    }

    /** The user's token once they have entered the code; null until then. */
    public String token(Pin pin) throws IOException {
        Json.Obj p = Http.get(web + "/api/v2/pins/" + pin.id).headers(who(null)).object();
        String t = p.str("authToken");
        return t.isEmpty() ? null : t;
    }

    /** A Plex Media Server the user can watch from. */
    public static final class Server {
        public final String name;
        public final String id;
        public final String token;
        public final boolean owned;
        /** Ways to reach it, best first: the home network, then the internet, then Plex's relay. */
        public final List<String> addresses;

        Server(String name, String id, String token, boolean owned, List<String> addresses) {
            this.name = name;
            this.id = id;
            this.token = token;
            this.owned = owned;
            this.addresses = addresses;
        }
    }

    public List<Server> servers(String token) throws IOException {
        Json.Arr all = Http.get(web + "/api/v2/resources?includeHttps=1&includeRelay=1").headers(who(token)).array();
        List<Server> out = new ArrayList<>();
        for (Json.Obj r : all.objs()) {
            if (!(',' + r.str("provides") + ',').contains(",server,")) {
                continue;
            }
            List<String> home = new ArrayList<>();
            List<String> away = new ArrayList<>();
            List<String> relay = new ArrayList<>();
            for (Json.Obj c : r.arr("connections").objs()) {
                String uri = c.str("uri");
                if (uri.isEmpty()) {
                    continue;
                }
                if (c.bool("relay")) {
                    relay.add(uri);
                } else if (c.bool("local")) {
                    home.add(uri);
                    // Some home networks won't look up plex.direct names; the plain address
                    // works wherever the server allows it.
                    String plain = "http://" + c.str("address") + ":" + c.num("port", 32400);
                    if (!c.str("address").isEmpty() && !home.contains(plain)) {
                        home.add(plain);
                    }
                } else {
                    away.add(uri);
                }
            }
            List<String> addresses = new ArrayList<>(home);
            addresses.addAll(away);
            addresses.addAll(relay);
            String serverToken = r.str("accessToken").isEmpty() ? token : r.str("accessToken");
            if (!addresses.isEmpty()) {
                out.add(new Server(r.str("name"), r.str("clientIdentifier"), serverToken, r.bool("owned"), addresses));
            }
        }
        // The user's own servers first.
        List<Server> owned = new ArrayList<>();
        List<Server> shared = new ArrayList<>();
        for (Server s : out) {
            (s.owned ? owned : shared).add(s);
        }
        owned.addAll(shared);
        return owned;
    }

    /** An account for one of the user's servers. */
    public static Account account(String id, Server s) {
        Account a = new Account(id, Account.Service.PLEX);
        a.name = s.name;
        a.server = s.addresses.get(0);
        for (int i = 1; i < s.addresses.size(); i++) {
            a.others.add(s.addresses.get(i));
        }
        a.token = s.token;
        a.extra.put("machine", s.id);
        return a;
    }

    // ----- Opening ---------------------------------------------------------------------------

    /**
     * The address that plays a title in Plex's own app, from where it was left if the title
     * says where. Empty if it isn't a title on a Plex server. This is the only kind that works:
     * on a Google TV Streamer, Plex 2026.24 ignored plex://server:// addresses, and failed on
     * the plex://movie/ and plex://season/ ones plex.tv knows titles by.
     */
    public static String link(Json.Obj w) {
        String key = w.str("key");
        String server = w.str("server");
        String at = w.str("at");
        if (!key.matches("\\d+") || !server.matches("[0-9a-zA-Z]+")) {
            return "";
        }
        String title = "server://" + server + "/com.plexapp.plugins.library/library/metadata/" + key;
        return "plex://watch/video?uri=" + Http.enc(title) + "&offset=" + (at.matches("\\d+") ? at : "0");
    }

    // ----- Reading ---------------------------------------------------------------------------

    @Override
    public Found read(Account a, int most, boolean latest) throws IOException {
        Json.Obj answer = Servers.first(a, base -> continueWatching(a, base, most));
        Found f = new Found();
        for (Json.Obj m : answer.obj("MediaContainer").arr("Metadata").objs()) {
            Title t = title(a, m);
            if (t != null) {
                // OK carries on from here, or from the start for the next episode.
                t.open.what.put("at", Long.toString(Math.max(0, m.num("viewOffset", 0) / 1000)));
                (t.started() ? f.lately : f.next).add(t);
            }
        }
        if (latest) {
            latest(a, most, f);
        }
        return f;
    }

    /** What the server added lately, at the address that just answered. */
    private void latest(Account a, int most, Found f) throws IOException {
        String size = "X-Plex-Container-Start=0&X-Plex-Container-Size=" + most;
        Json.Obj added;
        try {
            added = Http.get(a.server + "/library/recentlyAdded?" + size).headers(who(a.token)).object();
        } catch (Http.Refused e) {
            if (e.signedOut()) {
                throw e;
            }
            return;
        } catch (IOException e) {
            return;
        }
        for (Json.Obj m : added.obj("MediaContainer").arr("Metadata").objs()) {
            Title t = m.str("type").equals("season") ? season(a, m) : title(a, m);
            if (t != null) {
                t.when = m.num("addedAt", 0) * 1000;
                f.latest.add(t);
            }
        }
        Lately.inOrder(f.latest);
    }

    /** Several new episodes of one season, shown as the season. */
    private Title season(Account a, Json.Obj m) {
        String key = m.str("ratingKey");
        if (key.isEmpty()) {
            return null;
        }
        Title t = new Title(a, key, Title.Open.of("app", "plex", "server", a.extra.str("machine"), "key", key));
        t.name = m.str("parentTitle");
        t.episode = m.str("title");
        t.summary = m.str("summary").isEmpty() ? m.str("parentSummary") : m.str("summary");
        t.picture = picture(a, first(m, new String[] {"art", "parentArt", "thumb", "parentThumb"}));
        t.tall = poster(a, first(m, new String[] {"thumb", "parentThumb"}));
        return t;
    }

    private Json.Obj continueWatching(Account a, String base, int most) throws IOException {
        String size = "X-Plex-Container-Start=0&X-Plex-Container-Size=" + most * 2;
        try {
            return Http.get(base + "/hubs/continueWatching/items?" + size).headers(who(a.token)).object();
        } catch (Http.Refused e) {
            if (e.code != 404) {
                throw e;
            }
            // Servers from before Continue Watching have On Deck instead.
            return Http.get(base + "/library/onDeck?" + size).headers(who(a.token)).object();
        }
    }

    Title title(Account a, Json.Obj m) {
        String type = m.str("type");
        String key = m.str("ratingKey");
        if (key.isEmpty() || !(type.equals("movie") || type.equals("episode"))) {
            return null;
        }
        Title t = new Title(a, key, Title.Open.of("app", "plex", "server", a.extra.str("machine"), "key", key));
        if (type.equals("episode")) {
            t.name = m.str("grandparentTitle");
            // Daily programmes have a date instead of a number.
            t.episode = m.num("index", -1) < 0 ? m.str("originallyAvailableAt")
                    : "S" + m.num("parentIndex", 0) + " E" + m.num("index", 0);
            t.episodeName = m.str("title");
        } else {
            t.name = m.str("title");
            t.year = (int) m.num("year", 0);
        }
        long offset = m.num("viewOffset", 0);
        long duration = m.num("duration", 0);
        if (offset > 0 && duration > 0) {
            t.progress = Math.min(1, (double) offset / duration);
            t.minutesLeft = (duration - offset) / 60_000;
        }
        t.when = m.num("lastViewedAt", 0) * 1000;
        t.length = duration / 1000;
        // So that what is left comes out in whole seconds too.
        t.at = t.length - Math.max(0, duration - offset) / 1000;
        for (Json.Obj g : m.arr("Genre").objs()) {
            t.genre(g.str("tag"));
        }
        t.rating = m.str("contentRating");
        t.tall = poster(a, first(m, type.equals("episode")
                ? new String[] {"grandparentThumb", "parentThumb"} : new String[] {"thumb"}));
        t.summary = m.str("summary");
        String picture = first(m, type.equals("episode")
                ? new String[] {"grandparentArt", "art", "thumb", "grandparentThumb"}
                : new String[] {"art", "thumb"});
        t.picture = picture(a, picture);
        return t;
    }

    /** A wide copy of one of the server's pictures, made by the server. */
    private static String picture(Account a, String path) {
        return copy(a, path, 960, 540);
    }

    private static String poster(Account a, String path) {
        return copy(a, path, 360, 540);
    }

    private static String copy(Account a, String path, int w, int h) {
        if (path.isEmpty()) {
            return "";
        }
        String base = Servers.addresses(a).get(0);
        return base + "/photo/:/transcode?width=" + w + "&height=" + h + "&minSize=1&upscale=1&url=" + Http.enc(path);
    }

    private static String first(Json.Obj m, String[] keys) {
        for (String k : keys) {
            if (m.str(k).startsWith("/")) {
                return m.str(k);
            }
        }
        return "";
    }

    @Override
    public Map<String, String> pictureHeaders(Account a) {
        return Collections.singletonMap("X-Plex-Token", a.token);
    }

    /** The headers Plex wants on everything: who is asking, and as whom. */
    private Map<String, String> who(String token) {
        Map<String, String> h = new java.util.LinkedHashMap<>();
        h.put("X-Plex-Product", client.product);
        h.put("X-Plex-Version", client.version);
        h.put("X-Plex-Client-Identifier", client.deviceId);
        h.put("X-Plex-Device-Name", client.device);
        h.put("X-Plex-Platform", "Android");
        if (token != null) {
            h.put("X-Plex-Token", token);
        }
        return h;
    }
}
