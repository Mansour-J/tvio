package app.tvio.watchedlately.core;

import java.io.IOException;
import java.util.Collections;
import java.util.HashSet;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.Set;

/**
 * Jellyfin and Emby, which grew from the same server and still answer to the same calls,
 * apart from how a client says who it is. Jellyfin can also sign in with Quick Connect: we
 * show a code, and the user approves it in Jellyfin on another device.
 */
public final class MediaBrowser implements Source {
    private final Account.Service service;
    private final Client client;

    /** Ticks are a ten-millionth of a second. */
    private static final long TICKS_PER_MINUTE = 600_000_000L;
    private static final String IMAGES = "Primary,Backdrop,Thumb";

    public MediaBrowser(Account.Service service, Client client) {
        if (service != Account.Service.JELLYFIN && service != Account.Service.EMBY) {
            throw new IllegalArgumentException(service.label);
        }
        this.service = service;
        this.client = client;
    }

    // ----- Finding the server and signing in -------------------------------------------------

    /** What a server says about itself to anybody: its name, and which server it is. */
    public static final class About {
        public final String name;
        public final String id;
        public final String product;

        About(String name, String id, String product) {
            this.name = name;
            this.id = id;
            this.product = product;
        }
    }

    public About about(String server) throws IOException {
        Json.Obj i = Http.get(server + "/System/Info/Public").object();
        if (i.str("Id").isEmpty()) {
            throw new IOException("that doesn't look like a " + service.label + " server");
        }
        return new About(i.str("ServerName"), i.str("Id"), i.str("ProductName"));
    }

    /** Signs in with a name and password. The password is sent once and never kept. */
    public Account signIn(String id, String server, String user, String password) throws IOException {
        Json.Obj body = new Json.Obj().put("Username", user).put("Pw", password);
        Json.Obj r = Http.post(server + "/Users/AuthenticateByName").headers(who(null, null)).json(body).object();
        return account(id, server, r);
    }

    /** A Quick Connect code waiting for the user to approve it. */
    public static final class Quick {
        public final String code;
        final String secret;

        Quick(String code, String secret) {
            this.code = code;
            this.secret = secret;
        }
    }

    public boolean quickConnect(String server) throws IOException {
        try {
            return Boolean.parseBoolean(Http.get(server + "/QuickConnect/Enabled").headers(who(null, null)).text().trim());
        } catch (Http.Refused e) {
            return false;
        }
    }

    public Quick quick(String server) throws IOException {
        Json.Obj q = Http.post(server + "/QuickConnect/Initiate").headers(who(null, null)).object();
        if (q.str("Code").isEmpty() || q.str("Secret").isEmpty()) {
            throw new IOException("the server gave no Quick Connect code");
        }
        return new Quick(q.str("Code"), q.str("Secret"));
    }

    /** The account once the user has approved the code; null until then. */
    public Account quickDone(String id, String server, Quick q) throws IOException {
        Json.Obj state = Http.get(server + "/QuickConnect/Connect?secret=" + Http.enc(q.secret)).headers(who(null, null)).object();
        if (!state.bool("Authenticated")) {
            return null;
        }
        Json.Obj body = new Json.Obj().put("Secret", q.secret);
        Json.Obj r = Http.post(server + "/Users/AuthenticateWithQuickConnect").headers(who(null, null)).json(body).object();
        return account(id, server, r);
    }

    private Account account(String id, String server, Json.Obj r) throws IOException {
        String token = r.str("AccessToken");
        String user = r.obj("User").str("Id");
        if (token.isEmpty() || user.isEmpty()) {
            throw new IOException("the server didn't sign us in");
        }
        Account a = new Account(id, service);
        a.server = server;
        a.token = token;
        a.user = user;
        a.name = service.label;
        try {
            About about = about(server);
            a.name = about.name.isEmpty() ? service.label : about.name;
            a.extra.put("serverId", about.id);
        } catch (IOException e) {
            // Only a name: the account works without it.
        }
        return a;
    }

    // ----- Reading ---------------------------------------------------------------------------

    @Override
    public Found read(Account a, int most) throws IOException {
        String common = "&Fields=Overview&EnableImageTypes=" + IMAGES + "&ImageTypeLimit=1&EnableUserData=true";
        Json.Obj resume = Http.get(a.server + "/Users/" + a.user + "/Items/Resume?Limit=" + most
                + "&MediaTypes=Video&Recursive=true" + common).headers(who(a.token, a.user)).object();
        Found f = new Found();
        Set<String> series = new HashSet<>();
        for (Json.Obj i : resume.arr("Items").objs()) {
            Title t = title(a, i);
            if (t != null) {
                f.lately.add(t);
                if (!i.str("SeriesId").isEmpty()) {
                    series.add(i.str("SeriesId"));
                }
            }
        }
        Json.Obj next;
        try {
            next = Http.get(a.server + "/Shows/NextUp?UserId=" + a.user + "&Limit=" + most + common)
                    .headers(who(a.token, a.user)).object();
        } catch (Http.Refused e) {
            if (e.signedOut()) {
                throw e;
            }
            return f;
        }
        for (Json.Obj i : next.arr("Items").objs()) {
            // Something part way through is already in the other row.
            Title t = series.contains(i.str("SeriesId")) ? null : title(a, i);
            if (t != null && !t.started()) {
                f.next.add(t);
            }
        }
        return f;
    }

    Title title(Account a, Json.Obj i) {
        String id = i.str("Id");
        String type = i.str("Type");
        if (!id.matches("[0-9A-Za-z-]+") || !(type.equals("Movie") || type.equals("Episode") || type.equals("Video"))) {
            return null;
        }
        Title t = new Title(a, id, Title.Open.of("app", service.code, "item", id, "server", a.extra.str("serverId")));
        if (type.equals("Episode")) {
            t.name = i.str("SeriesName");
            t.episode = "S" + i.num("ParentIndexNumber", 0) + " E" + i.num("IndexNumber", 0);
            t.episodeName = i.str("Name");
        } else {
            t.name = i.str("Name");
            t.year = (int) i.num("ProductionYear", 0);
        }
        Json.Obj u = i.obj("UserData");
        long runtime = i.num("RunTimeTicks", 0);
        long position = u.num("PlaybackPositionTicks", 0);
        if (position > 0 && runtime > 0) {
            t.progress = Math.min(1, (double) position / runtime);
            t.minutesLeft = (runtime - position) / TICKS_PER_MINUTE;
        } else if (u.dbl("PlayedPercentage", 0) > 0) {
            t.progress = Math.min(1, u.dbl("PlayedPercentage", 0) / 100);
        }
        t.when = Time.iso(u.str("LastPlayedDate"));
        t.summary = i.str("Overview");
        t.picture = picture(a, i, type.equals("Episode"));
        return t;
    }

    /** A wide picture: the series' or film's thumb or backdrop before an episode's still. */
    private static String picture(Account a, Json.Obj i, boolean episode) {
        Json.Obj tags = i.obj("ImageTags");
        String[][] choices = episode
                ? new String[][] {
                    {i.str("ParentThumbItemId"), "Thumb", i.str("ParentThumbImageTag")},
                    {i.str("SeriesId"), "Thumb", i.str("SeriesThumbImageTag")},
                    {i.str("ParentBackdropItemId"), "Backdrop", first(i.arr("ParentBackdropImageTags"))},
                    {i.str("Id"), "Primary", tags.str("Primary")},
                }
                : new String[][] {
                    {i.str("Id"), "Thumb", tags.str("Thumb")},
                    {i.str("Id"), "Backdrop", first(i.arr("BackdropImageTags"))},
                    {i.str("Id"), "Primary", tags.str("Primary")},
                };
        for (String[] c : choices) {
            if (!c[0].isEmpty() && !c[2].isEmpty() && c[0].matches("[0-9A-Za-z-]+")) {
                return a.server + "/Items/" + c[0] + "/Images/" + c[1] + "?maxWidth=960&quality=85&tag=" + Http.enc(c[2]);
            }
        }
        return "";
    }

    private static String first(Json.Arr a) {
        List<String> s = a.strs();
        return s.isEmpty() ? "" : s.get(0);
    }

    @Override
    public Map<String, String> pictureHeaders(Account a) {
        return who(a.token, a.user);
    }

    /** Who we are, in the form each of the two servers expects. */
    private Map<String, String> who(String token, String user) {
        Map<String, String> h = new LinkedHashMap<>();
        String me = "Client=\"" + client.product + "\", Device=\"" + client.device + "\", DeviceId=\""
                + client.deviceId + "\", Version=\"" + client.version + "\"";
        if (service == Account.Service.JELLYFIN) {
            h.put("Authorization", "MediaBrowser " + me + (token == null ? "" : ", Token=\"" + token + "\""));
        } else {
            h.put("X-Emby-Authorization", "Emby " + (user == null ? "" : "UserId=\"" + user + "\", ") + me);
            if (token != null) {
                h.put("X-Emby-Token", token);
            }
        }
        return Collections.unmodifiableMap(h);
    }
}
