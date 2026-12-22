package app.tvio.watchedlately.core;

import com.sun.net.httpserver.HttpExchange;
import com.sun.net.httpserver.HttpServer;

import java.io.File;
import java.io.IOException;
import java.io.OutputStream;
import java.net.DatagramPacket;
import java.net.DatagramSocket;
import java.net.InetAddress;
import java.net.InetSocketAddress;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.util.ArrayList;
import java.util.Base64;
import java.util.List;
import java.util.Map;
import java.util.TimeZone;
import java.util.concurrent.atomic.AtomicInteger;

/**
 * Watched Lately's core against stand-ins for each service, on this computer. The answers
 * are shaped as the services send them: Jellyfin's as its public demo server gave them,
 * plex.tv's sign-in and Stremio's link service as they answered, and the rest as their
 * documentation and their own apps' source describe them. Run by `cargo xtask plugin test`.
 */
public final class Tests {
    private static int checks;
    private static final List<String> failed = new ArrayList<>();

    public static void main(String[] args) throws Exception {
        json();
        time();
        addresses();
        links();
        accounts();
        plex();
        PlexTests.all();
        jellyfin();
        emby();
        kodi();
        stremio();
        together();
        discover();
        if (!failed.isEmpty()) {
            System.out.println(failed.size() + " of " + checks + " checks failed:");
            for (String f : failed) {
                System.out.println("  " + f);
            }
            System.exit(1);
        }
        System.out.println("Watched Lately: all " + checks + " checks passed.");
    }

    static void check(String what, boolean ok) {
        checks++;
        if (!ok) {
            failed.add(what);
        }
    }

    static void same(String what, Object want, Object got) {
        checks++;
        if (want == null ? got != null : !want.equals(got)) {
            failed.add(what + ": wanted " + want + ", got " + got);
        }
    }

    static final Source.Client CLIENT = new Source.Client("Watched Lately", "1.0", "Living \"Room\" TV", "install-1");

    // ----- Plumbing --------------------------------------------------------------------------

    static void json() {
        Json.Obj o = Json.object("{\"a\":1,\"b\":[true,false,null,2.5,\"x\\u00e9\\n\\\"\"],\"c\":{\"d\":-3e2}}");
        same("json number", 1L, o.num("a", 0));
        same("json array", 5, o.arr("b").size());
        same("json escapes", "x\u00e9\n\"", o.arr("b").get(4));
        same("json exponent", -300.0, o.obj("c").dbl("d", 0));
        same("json round trip", o.toString(), Json.object(o.toString()).toString());
        same("json missing", "", o.str("nope"));
        same("json wrong type", 7L, o.num("b", 7));
        same("json number as text", "1", o.str("a"));
        boolean bad = false;
        try {
            Json.parse("{\"a\":1,}");
        } catch (Json.Bad e) {
            bad = true;
        }
        check("json refuses a trailing comma", bad);
        bad = false;
        try {
            Json.parse("[1] 2");
        } catch (Json.Bad e) {
            bad = true;
        }
        check("json refuses more after the value", bad);
        same("json writes control characters", "\"\\u0001\"", Json.write("\u0001"));
        same("json array of nothing", 0, Json.array("[]").size());
    }

    static void time() {
        same("iso Z", 1714594507123L, Time.iso("2024-05-01T20:15:07.123Z"));
        same("iso seven digits", 1714594507123L, Time.iso("2024-05-01T20:15:07.1234567Z"));
        same("iso offset", 1714594507000L, Time.iso("2024-05-01T22:15:07+02:00"));
        same("iso no fraction", 1714594507000L, Time.iso("2024-05-01T20:15:07Z"));
        same("iso before 1970", -86400000L, Time.iso("1969-12-31T00:00:00Z"));
        same("iso nonsense", 0L, Time.iso("yesterday"));
        same("kodi time", 1714594507000L, Time.local("2024-05-01 20:15:07", TimeZone.getTimeZone("UTC")));
        same("kodi never", 0L, Time.local("", TimeZone.getTimeZone("UTC")));
        same("minutes left", "18 min left", Time.left(18));
        same("hours left", "1 h 5 min left", Time.left(65));
        same("whole hours left", "2 h left", Time.left(120));
    }

    static void addresses() {
        same("address gets a scheme and port", "http://192.168.1.5:8096", Http.address(" 192.168.1.5/ ", 8096));
        same("address keeps its port", "http://nas:9000", Http.address("nas:9000", 8096));
        same("address keeps https", "https://jelly.example.com", Http.address("https://jelly.example.com/", 8096));
        same("address keeps a path", "http://nas:8096/jellyfin", Http.address("nas/jellyfin", 8096));
        same("address refuses spaces", null, Http.address("my server", 8096));
        same("address refuses nothing", null, Http.address("", 8096));
        check("same server", Http.sameServer("http://a:8096/Items/1", "http://a:8096"));
        check("other port is another server", !Http.sameServer("http://a:8096", "http://a:8097"));
        check("other host is another server", !Http.sameServer("http://a:8096", "http://b:8096"));
        check("https default port", Http.sameServer("https://a/x", "https://a:443"));
        Account owner = new Account("plex1", Account.Service.PLEX);
        owner.server = "https://a.plex.direct:32400";
        owner.others.add("http://10.0.0.2:32400");
        check("sign-in goes to the account's server", owner.owns("http://10.0.0.2:32400/photo/:/transcode?url=x"));
        check("and to no other", !owner.owns("https://images.example.com/x.jpg"));
        same("addresses hide queries", "http://a/b?...", Http.safe("http://a/b?X-Plex-Token=secret"));
        same("base64", Base64.getEncoder().encodeToString("kodi:p\u00e4ss".getBytes(StandardCharsets.UTF_8)),
                Kodi.base64("kodi:p\u00e4ss".getBytes(StandardCharsets.UTF_8)));
        same("base64 one byte", "YQ==", Kodi.base64(new byte[] {'a'}));
        same("base64 two bytes", "YWI=", Kodi.base64(new byte[] {'a', 'b'}));
        same("device name loses quotes", "Living  Room  TV", CLIENT.device);
    }

    static void links() {
        String link = Links.make("jellyfin1", Title.Open.of("app", "jellyfin", "item", "abc"));
        String sig = Links.sign("key", link);
        Json.Obj back = Links.check("key", link, sig);
        same("link round trip", "abc", back == null ? null : back.obj("open").str("item"));
        same("link with another key", null, Links.check("other", link, sig));
        same("link changed", null, Links.check("key", link.replace("abc", "abd"), sig));
        same("link unsigned", null, Links.check("key", link, null));
    }

    static void accounts() throws IOException {
        File dir = Files.createTempDirectory("watched-lately").toFile();
        File file = new File(dir, "accounts.json");
        Accounts one = new Accounts(file);
        String install = one.install();
        check("install id made", install.length() == 32);
        check("key made", one.key().length() == 64);
        Account a = new Account(one.newId(Account.Service.KODI), Account.Service.KODI);
        a.server = "http://kodi:8080";
        a.others.add("http://10.0.0.2:8080");
        one.put(a);
        same("first id", "kodi1", a.id);
        same("next id", "kodi2", one.newId(Account.Service.KODI));
        Accounts two = new Accounts(file);
        same("install id kept", install, two.install());
        same("account kept", "http://kodi:8080", two.find("kodi1").server);
        same("other addresses kept", "http://10.0.0.2:8080", two.find("kodi1").others.strs().get(0));
        Account seen = two.find("kodi1");
        Servers.reached(seen, "http://10.0.0.2:8080");
        two.addresses(seen);
        same("the address that answered goes first", "http://10.0.0.2:8080", new Accounts(file).find("kodi1").server);
        same("and the other one after", "http://kodi:8080", new Accounts(file).find("kodi1").others.strs().get(0));
        check("latest is off to start with", !two.latest());
        two.latest(true);
        check("latest kept", new Accounts(file).latest());
        two.remove("kodi1");
        same("account removed", null, new Accounts(file).find("kodi1"));
        Files.write(file.toPath(), "{not json".getBytes(StandardCharsets.UTF_8));
        same("a broken file is no accounts", 0, new Accounts(file).all().size());
    }

    // ----- Plex ------------------------------------------------------------------------------

    static void plex() throws Exception {
        AtomicInteger polls = new AtomicInteger();
        Fake server = new Fake();
        Fake web = new Fake();
        web.on("POST /api/v2/pins", x -> {
            same("plex pin names us", "install-1", x.getRequestHeaders().getFirst("X-Plex-Client-Identifier"));
            same("plex pin names the product", "Watched Lately", x.getRequestHeaders().getFirst("X-Plex-Product"));
            return "{\"id\":4711,\"code\":\"74B3\",\"product\":\"Watched Lately\",\"trusted\":false,"
                    + "\"qr\":\"https://plex.tv/api/v2/pins/qr/74B3\",\"clientIdentifier\":\"install-1\","
                    + "\"expiresIn\":900,\"createdAt\":\"2026-12-22T09:00:00Z\",\"expiresAt\":\"2026-12-22T09:15:00Z\","
                    + "\"authToken\":null,\"newRegistration\":null}";
        });
        web.on("GET /api/v2/pins/4711", x -> "{\"id\":4711,\"code\":\"74B3\",\"authToken\":"
                + (polls.incrementAndGet() < 2 ? "null" : "\"user-token\"") + "}");
        String home = server.base();
        web.on("GET /api/v2/resources", x -> {
            same("plex resources token", "user-token", x.getRequestHeaders().getFirst("X-Plex-Token"));
            return "[{\"name\":\"Phone\",\"provides\":\"client,player\",\"clientIdentifier\":\"p1\",\"connections\":[]},"
                    + "{\"name\":\"Friend's\",\"provides\":\"server\",\"clientIdentifier\":\"f1\",\"owned\":false,"
                    + "\"accessToken\":\"shared-token\",\"connections\":[{\"protocol\":\"https\",\"address\":\"8.8.8.8\","
                    + "\"port\":32400,\"uri\":\"https://8-8-8-8.f1.plex.direct:32400\",\"local\":false,\"relay\":false}]},"
                    + "{\"name\":\"Living Room\",\"product\":\"Plex Media Server\",\"provides\":\"server\","
                    + "\"clientIdentifier\":\"m1\",\"owned\":true,\"accessToken\":\"server-token\",\"connections\":["
                    + "{\"protocol\":\"https\",\"address\":\"127.0.0.1\",\"port\":1,\"uri\":\"https://127-0-0-1.m1.plex.direct:1\","
                    + "\"local\":true,\"relay\":false},"
                    + "{\"protocol\":\"https\",\"address\":\"10.9.8.7\",\"port\":443,\"uri\":\"https://relay.plex.direct:443\","
                    + "\"local\":false,\"relay\":true}]}]";
        });
        Plex plex = new Plex(CLIENT, web.base());
        Plex.Pin pin = plex.pin();
        same("plex code", "74B3", pin.code);
        same("plex qr", "https://plex.tv/api/v2/pins/qr/74B3", pin.qr);
        same("plex before the code is entered", null, plex.token(pin));
        same("plex after", "user-token", plex.token(pin));
        List<Plex.Server> servers = plex.servers("user-token");
        same("plex servers only", 2, servers.size());
        same("plex own server first", "Living Room", servers.get(0).name);
        same("plex shared token", "shared-token", servers.get(1).token);
        List<String> ways = servers.get(0).addresses;
        same("plex home first", "https://127-0-0-1.m1.plex.direct:1", ways.get(0));
        same("plex then the plain home address", "http://127.0.0.1:1", ways.get(1));
        same("plex relay last", "https://relay.plex.direct:443", ways.get(ways.size() - 1));

        Account a = Plex.account("plex1", servers.get(0));
        // Neither of its own addresses answers here; the stand-in is reached as one more.
        a.others.add(home);
        server.on("GET /hubs/continueWatching/items", x -> {
            same("plex server token", "server-token", x.getRequestHeaders().getFirst("X-Plex-Token"));
            same("plex asks for json", "application/json", x.getRequestHeaders().getFirst("Accept"));
            return "{\"MediaContainer\":{\"size\":4,\"Metadata\":["
                    + "{\"ratingKey\":\"501\",\"type\":\"episode\",\"title\":\"The Ledger\",\"grandparentTitle\":\"Harbour Lights\","
                    + "\"parentIndex\":2,\"index\":5,\"viewOffset\":1500000,\"duration\":2700000,\"lastViewedAt\":1766390000,"
                    + "\"summary\":\"A boat comes back.\",\"thumb\":\"/library/metadata/501/thumb/1\","
                    + "\"grandparentArt\":\"/library/metadata/400/art/2\"},"
                    + "{\"ratingKey\":\"777\",\"type\":\"movie\",\"title\":\"The Quiet Planet\",\"year\":2023,"
                    + "\"viewOffset\":3600000,\"duration\":6000000,\"lastViewedAt\":1766395000,\"art\":\"/library/metadata/777/art/3\"},"
                    + "{\"ratingKey\":\"502\",\"type\":\"episode\",\"title\":\"Pilot\",\"grandparentTitle\":\"Two Rivers\","
                    + "\"parentIndex\":3,\"index\":1,\"duration\":2700000,\"lastViewedAt\":1766300000},"
                    + "{\"ratingKey\":\"900\",\"type\":\"track\",\"title\":\"A song\"}]}}";
        });
        Source.Found f = plex.read(a, 20, false);
        same("plex in progress", 2, f.lately.size());
        same("plex next", 1, f.next.size());
        Title ep = f.lately.get(0);
        same("plex series name", "Harbour Lights", ep.name);
        same("plex detail", "S2 E5 \u00b7 20 min left \u00b7 Plex", ep.detail());
        same("plex progress", 1500000.0 / 2700000, ep.progress);
        same("plex when", 1766390000000L, ep.when);
        same("plex summary", "The Ledger: A boat comes back.", ep.about());
        same("plex picture", home + "/photo/:/transcode?width=960&height=540&minSize=1&upscale=1&url="
                + "%2Flibrary%2Fmetadata%2F400%2Fart%2F2", ep.picture);
        same("plex film detail", "2023 \u00b7 40 min left \u00b7 Plex", f.lately.get(1).detail());
        same("plex opens on its server", "m1", ep.open.what.str("server"));
        same("plex next episode", "S3 E1 \u00b7 Plex", f.next.get(0).detail());
        same("plex remembers the address that answered", home, a.server);
        check("plex picture headers", plex.pictureHeaders(a).get("X-Plex-Token").equals("server-token"));
        same("plex no latest unless asked", 0, f.latest.size());

        AtomicInteger recent = new AtomicInteger();
        server.on("GET /library/recentlyAdded", x -> {
            recent.incrementAndGet();
            same("plex recently added token", "server-token", x.getRequestHeaders().getFirst("X-Plex-Token"));
            check("plex recently added asks for no more than it shows",
                    x.getRequestURI().getQuery().contains("X-Plex-Container-Size=20"));
            return "{\"MediaContainer\":{\"size\":4,\"mixedParents\":true,\"Metadata\":["
                    + "{\"ratingKey\":\"610\",\"type\":\"season\",\"title\":\"Season 3\",\"parentTitle\":\"Two Rivers\","
                    + "\"index\":3,\"parentSummary\":\"Two towns.\",\"art\":\"/library/metadata/600/art/9\","
                    + "\"thumb\":\"/library/metadata/610/thumb/9\",\"addedAt\":1766400000,\"leafCount\":4},"
                    + "{\"ratingKey\":\"901\",\"type\":\"album\",\"title\":\"Songs\",\"addedAt\":1766399000},"
                    + "{\"ratingKey\":\"778\",\"type\":\"movie\",\"title\":\"Saltmarsh\",\"year\":2026,"
                    + "\"summary\":\"Birds.\",\"art\":\"/library/metadata/778/art/1\",\"addedAt\":1766398000},"
                    + "{\"ratingKey\":\"503\",\"type\":\"episode\",\"title\":\"Low Tide\",\"grandparentTitle\":\"Harbour Lights\","
                    + "\"parentIndex\":2,\"index\":7,\"duration\":2700000,\"addedAt\":1766390000}]}}";
        });
        f = plex.read(a, 20, true);
        same("plex latest, not music", 3, f.latest.size());
        same("plex still reads the rest", 2, f.lately.size());
        Title season = f.latest.get(0);
        same("plex latest season", "Two Rivers", season.name);
        same("plex latest season detail", "Season 3 \u00b7 Plex", season.detail());
        same("plex latest season summary", "Two towns.", season.about());
        same("plex latest when added", 1766400000000L, season.when);
        same("plex latest season opens", "610", season.open.what.str("key"));
        same("plex latest picture", home + "/photo/:/transcode?width=960&height=540&minSize=1&upscale=1&url="
                + "%2Flibrary%2Fmetadata%2F600%2Fart%2F9", season.picture);
        same("plex latest film", "2026 \u00b7 Plex", f.latest.get(1).detail());
        same("plex latest episode", "S2 E7 \u00b7 Plex", f.latest.get(2).detail());
        plex.read(a, 20, false);
        same("plex asks for latest only when on", 1, recent.get());
        server.on("GET /library/recentlyAdded", x -> {
            throw new Status(500);
        });
        f = plex.read(a, 20, true);
        same("plex keeps going without latest", 2, f.lately.size());
        same("plex no latest when it fails", 0, f.latest.size());

        server.on("GET /hubs/continueWatching/items", x -> {
            throw new Status(401);
        });
        boolean out = false;
        try {
            plex.read(a, 20, false);
        } catch (IOException e) {
            out = Lately.signedOut(e);
        }
        check("plex signed out", out);
        server.on("GET /hubs/continueWatching/items", x -> {
            throw new Status(404);
        });
        server.on("GET /library/onDeck", x -> "{\"MediaContainer\":{\"Metadata\":[{\"ratingKey\":\"1\",\"type\":\"movie\","
                + "\"title\":\"Old\",\"viewOffset\":10,\"duration\":100}]}}");
        same("plex falls back to on deck", "Old", plex.read(a, 20, false).lately.get(0).name);
        server.stop();
        web.stop();
    }

    // ----- Jellyfin and Emby -----------------------------------------------------------------

    static final String RESUME = "{\"Items\":["
            + "{\"Name\":\"The Ledger\",\"ServerId\":\"s1\",\"Id\":\"e5a1b2c3d4e5f60718293a4b5c6d7e8f\",\"RunTimeTicks\":27000000000,"
            + "\"Overview\":\"A boat comes back.\",\"IndexNumber\":5,\"ParentIndexNumber\":2,\"Type\":\"Episode\","
            + "\"UserData\":{\"PlaybackPositionTicks\":16200000000,\"PlayedPercentage\":60.0,\"PlayCount\":0,"
            + "\"IsFavorite\":false,\"LastPlayedDate\":\"2026-12-21T20:15:07.1234567Z\",\"Played\":false},"
            + "\"SeriesName\":\"Harbour Lights\",\"SeriesId\":\"5e41e5\",\"SeasonId\":\"5ea501\",\"ImageTags\":{\"Primary\":\"p1\"},"
            + "\"BackdropImageTags\":[],\"ParentBackdropItemId\":\"5e41e5\",\"ParentBackdropImageTags\":[\"b1\"],"
            + "\"ParentThumbItemId\":\"5e41e5\",\"ParentThumbImageTag\":\"t1\",\"SeriesThumbImageTag\":\"t1\"},"
            + "{\"Name\":\"The Quiet Planet\",\"Id\":\"f11f\",\"RunTimeTicks\":60000000000,\"ProductionYear\":2023,"
            + "\"Type\":\"Movie\",\"UserData\":{\"PlaybackPositionTicks\":6000000000,\"LastPlayedDate\":\"2026-12-20T10:00:00Z\"},"
            + "\"ImageTags\":{\"Primary\":\"p2\"},\"BackdropImageTags\":[\"b2\"]},"
            + "{\"Name\":\"A song\",\"Id\":\"a0d10\",\"Type\":\"Audio\",\"UserData\":{}}"
            + "],\"TotalRecordCount\":3,\"StartIndex\":0}";
    static final String NEXT_UP = "{\"Items\":["
            + "{\"Name\":\"The Lamp\",\"Id\":\"e6\",\"Type\":\"Episode\",\"SeriesName\":\"Harbour Lights\",\"SeriesId\":\"5e41e5\","
            + "\"IndexNumber\":6,\"ParentIndexNumber\":2,\"UserData\":{\"PlaybackPositionTicks\":0}},"
            + "{\"Name\":\"Pilot\",\"Id\":\"e7\",\"Type\":\"Episode\",\"SeriesName\":\"The Night Desk\",\"SeriesId\":\"de5c\","
            + "\"IndexNumber\":5,\"ParentIndexNumber\":1,\"UserData\":{\"PlaybackPositionTicks\":0},\"ImageTags\":{\"Primary\":\"p7\"}}"
            + "],\"TotalRecordCount\":2}";

    /** As Jellyfin's Latest answers: a bare list, new episodes of one series as the series. */
    static final String LATEST = "["
            + "{\"Name\":\"Marlow Street\",\"Id\":\"5e7135\",\"Type\":\"Series\",\"ProductionYear\":2019,\"ChildCount\":3,"
            + "\"DateCreated\":\"2024-03-01T10:00:00Z\",\"DateLastMediaAdded\":\"2026-12-22T06:00:00Z\","
            + "\"ImageTags\":{\"Primary\":\"p9\",\"Thumb\":\"t9\"},\"BackdropImageTags\":[\"b9\"],\"UserData\":{}},"
            + "{\"Name\":\"Saltmarsh\",\"Id\":\"5a17\",\"Type\":\"Movie\",\"ProductionYear\":2026,"
            + "\"DateCreated\":\"2026-12-21T12:00:00.0000000Z\",\"ImageTags\":{\"Primary\":\"p8\"},\"UserData\":{}},"
            + "{\"Name\":\"Second\",\"Id\":\"e8\",\"Type\":\"Episode\",\"SeriesName\":\"The Night Desk\",\"SeriesId\":\"de5c\","
            + "\"IndexNumber\":2,\"ParentIndexNumber\":1,\"UserData\":{}},"
            + "{\"Name\":\"Songs\",\"Id\":\"a1b\",\"Type\":\"MusicAlbum\",\"DateCreated\":\"2026-12-22T07:00:00Z\"}"
            + "]";

    static void jellyfin() throws Exception {
        Fake s = new Fake();
        AtomicInteger polls = new AtomicInteger();
        s.on("GET /System/Info/Public", x -> "{\"LocalAddress\":\"http://10.0.0.5:8096\",\"ServerName\":\"Den\","
                + "\"Version\":\"10.10.7\",\"ProductName\":\"Jellyfin Server\",\"OperatingSystem\":\"\",\"Id\":\"s1\","
                + "\"StartupWizardCompleted\":true}");
        s.on("GET /QuickConnect/Enabled", x -> "true");
        s.on("POST /QuickConnect/Initiate", x -> {
            String auth = x.getRequestHeaders().getFirst("Authorization");
            check("jellyfin says who we are", auth != null && auth.startsWith("MediaBrowser Client=\"Watched Lately\"")
                    && auth.contains("DeviceId=\"install-1\"") && !auth.contains("Token="));
            return "{\"Authenticated\":false,\"Secret\":\"" + "ab".repeat(32) + "\",\"Code\":\"261843\","
                    + "\"DeviceId\":\"install-1\",\"DeviceName\":\"TV\",\"AppName\":\"Watched Lately\",\"AppVersion\":\"1.0\","
                    + "\"DateAdded\":\"2026-12-22T09:00:00Z\"}";
        });
        s.on("GET /QuickConnect/Connect", x -> {
            same("jellyfin quick connect secret", "secret=" + "ab".repeat(32), x.getRequestURI().getQuery());
            return "{\"Authenticated\":" + (polls.incrementAndGet() >= 2) + "}";
        });
        s.on("POST /Users/AuthenticateWithQuickConnect", x -> {
            same("jellyfin quick connect body", "ab".repeat(32), Json.object(body(x)).str("Secret"));
            return "{\"User\":{\"Name\":\"sam\",\"ServerId\":\"s1\",\"Id\":\"u1\"},\"AccessToken\":\"jf-token\",\"ServerId\":\"s1\"}";
        });
        s.on("POST /Users/AuthenticateByName", x -> {
            Json.Obj b = Json.object(body(x));
            if (!b.str("Pw").equals("right")) {
                throw new Status(401);
            }
            same("jellyfin user name", "sam", b.str("Username"));
            return "{\"User\":{\"Name\":\"sam\",\"Id\":\"u1\"},\"AccessToken\":\"jf-token\",\"ServerId\":\"s1\"}";
        });
        s.on("GET /Users/u1/Items/Resume", x -> {
            String auth = x.getRequestHeaders().getFirst("Authorization");
            if (auth == null || !auth.contains("Token=\"jf-token\"")) {
                throw new Status(401);
            }
            check("jellyfin asks for overviews", x.getRequestURI().getQuery().contains("Fields=Overview"));
            return RESUME;
        });
        s.on("GET /Shows/NextUp", x -> {
            check("jellyfin next up for the user", x.getRequestURI().getQuery().contains("UserId=u1"));
            return NEXT_UP;
        });
        s.on("GET /Users/u1/Items/Latest", x -> {
            String q = x.getRequestURI().getQuery();
            check("jellyfin latest asks for dates", q.contains("DateLastMediaAdded") && q.contains("DateCreated"));
            check("jellyfin latest groups episodes", q.contains("GroupItems=true"));
            return LATEST;
        });

        MediaBrowser jf = new MediaBrowser(Account.Service.JELLYFIN, CLIENT);
        same("jellyfin about", "Den", jf.about(s.base()).name);
        check("jellyfin quick connect on", jf.quickConnect(s.base()));
        MediaBrowser.Quick q = jf.quick(s.base());
        same("jellyfin code", "261843", q.code);
        same("jellyfin before approval", null, jf.quickDone("jellyfin1", s.base(), q));
        Account a = jf.quickDone("jellyfin1", s.base(), q);
        same("jellyfin token", "jf-token", a.token);
        same("jellyfin user", "u1", a.user);
        same("jellyfin server name", "Den", a.name);
        boolean refused = false;
        try {
            jf.signIn("jellyfin2", s.base(), "sam", "wrong");
        } catch (Http.Refused e) {
            refused = e.signedOut();
        }
        check("jellyfin wrong password", refused);
        same("jellyfin password", "jf-token", jf.signIn("jellyfin2", s.base(), "sam", "right").token);

        Source.Found f = jf.read(a, 20, false);
        same("jellyfin in progress, not music", 2, f.lately.size());
        Title ep = f.lately.get(0);
        same("jellyfin series", "Harbour Lights", ep.name);
        same("jellyfin detail", "S2 E5 \u00b7 18 min left \u00b7 Jellyfin", ep.detail());
        same("jellyfin progress", 0.6, ep.progress);
        same("jellyfin when", Time.iso("2026-12-21T20:15:07.123Z"), ep.when);
        same("jellyfin picture: the series' thumb", s.base() + "/Items/5e41e5/Images/Thumb?maxWidth=960&quality=85&tag=t1",
                ep.picture);
        same("jellyfin film picture: its backdrop", s.base() + "/Items/f11f/Images/Backdrop?maxWidth=960&quality=85&tag=b2",
                f.lately.get(1).picture);
        same("jellyfin film detail", "2023 \u00b7 1 h 30 min left \u00b7 Jellyfin", f.lately.get(1).detail());
        same("jellyfin opens the item", "e5a1b2c3d4e5f60718293a4b5c6d7e8f", ep.open.what.str("item"));
        same("jellyfin next up leaves out what's in progress", 1, f.next.size());
        same("jellyfin next up", "The Night Desk", f.next.get(0).name);
        same("jellyfin no latest unless asked", 0, f.latest.size());

        f = jf.read(a, 20, true);
        same("jellyfin latest, not music", 3, f.latest.size());
        Title series = f.latest.get(0);
        same("jellyfin latest series", "Marlow Street", series.name);
        same("jellyfin latest series detail", "2019 \u00b7 Jellyfin", series.detail());
        same("jellyfin latest series: when its newest episode came", Time.iso("2026-12-22T06:00:00Z"), series.when);
        same("jellyfin latest series opens", "5e7135", series.open.what.str("item"));
        same("jellyfin latest series picture", s.base() + "/Items/5e7135/Images/Thumb?maxWidth=960&quality=85&tag=t9",
                series.picture);
        same("jellyfin latest film", "Saltmarsh", f.latest.get(1).name);
        same("jellyfin latest film when", Time.iso("2026-12-21T12:00:00Z"), f.latest.get(1).when);
        same("jellyfin latest episode", "S1 E2 \u00b7 Jellyfin", f.latest.get(2).detail());
        same("jellyfin latest undated keeps the server's order", f.latest.get(1).when, f.latest.get(2).when);

        a.token = "stale";
        boolean out = false;
        try {
            jf.read(a, 20, false);
        } catch (IOException e) {
            out = Lately.signedOut(e);
        }
        check("jellyfin signed out", out);
        s.stop();
    }

    static void emby() throws Exception {
        Fake s = new Fake();
        s.on("GET /System/Info/Public", x -> "{\"LocalAddress\":\"http://10.0.0.6:8096\",\"ServerName\":\"Attic\","
                + "\"Version\":\"4.8.10.0\",\"Id\":\"em1\"}");
        s.on("POST /Users/AuthenticateByName", x -> {
            String who = x.getRequestHeaders().getFirst("X-Emby-Authorization");
            check("emby says who we are", who != null && who.startsWith("Emby ") && who.contains("Client=\"Watched Lately\""));
            return "{\"User\":{\"Name\":\"sam\",\"Id\":\"eu1\"},\"AccessToken\":\"emby-token\",\"ServerId\":\"em1\"}";
        });
        s.on("GET /Users/eu1/Items/Resume", x -> {
            if (!"emby-token".equals(x.getRequestHeaders().getFirst("X-Emby-Token"))) {
                throw new Status(401);
            }
            check("emby names the user", x.getRequestHeaders().getFirst("X-Emby-Authorization").contains("UserId=\"eu1\""));
            return RESUME;
        });
        s.on("GET /Shows/NextUp", x -> {
            throw new Status(500);
        });
        s.on("GET /Users/eu1/Items/Latest", x -> {
            throw new Status(500);
        });
        MediaBrowser emby = new MediaBrowser(Account.Service.EMBY, CLIENT);
        Account a = emby.signIn("emby1", s.base(), "sam", "pw");
        same("emby name", "Attic", a.name);
        same("emby server id", "em1", a.extra.str("serverId"));
        Source.Found f = emby.read(a, 20, false);
        same("emby in progress", 2, f.lately.size());
        same("emby detail", "S2 E5 \u00b7 18 min left \u00b7 Emby", f.lately.get(0).detail());
        same("emby keeps going without next up", 0, f.next.size());
        f = emby.read(a, 20, true);
        same("emby keeps going without latest", 2, f.lately.size());
        same("emby no latest when it fails", 0, f.latest.size());
        s.on("GET /Users/eu1/Items/Latest", x -> {
            same("emby latest sends the token", "emby-token", x.getRequestHeaders().getFirst("X-Emby-Token"));
            return LATEST;
        });
        Title latest = emby.read(a, 20, true).latest.get(0);
        same("emby latest", "Marlow Street: 2019 \u00b7 Emby", latest.name + ": " + latest.detail());
        check("emby pictures send the token", "emby-token".equals(emby.pictureHeaders(a).get("X-Emby-Token")));
        s.stop();
    }

    // ----- Kodi ------------------------------------------------------------------------------

    static void kodi() throws Exception {
        Fake s = new Fake();
        List<String> played = new ArrayList<>();
        s.on("POST /jsonrpc", x -> {
            String auth = x.getRequestHeaders().getFirst("Authorization");
            if (!("Basic " + Base64.getEncoder().encodeToString("kodi:pw".getBytes(StandardCharsets.UTF_8))).equals(auth)) {
                throw new Status(401);
            }
            Json.Obj ask = Json.object(body(x));
            Json.Obj p = ask.obj("params");
            String result;
            switch (ask.str("method")) {
                case "JSONRPC.Ping":
                    result = "\"pong\"";
                    break;
                case "XBMC.GetInfoLabels":
                    result = "{\"System.FriendlyName\":\"Kodi (Lounge)\"}";
                    break;
                case "VideoLibrary.GetMovies":
                    same("kodi asks for films in progress", "inprogress", p.obj("filter").str("field"));
                    result = "{\"limits\":{\"start\":0,\"end\":1,\"total\":1},\"movies\":[{\"movieid\":12,\"label\":\"The Quiet Planet\","
                            + "\"title\":\"The Quiet Planet\",\"year\":2023,\"plot\":\"Silence.\",\"lastplayed\":\"2026-12-20 10:00:00\","
                            + "\"resume\":{\"position\":1800.5,\"total\":6000},\"art\":{\"fanart\":\"image://smb%3a%2f%2fnas%2ffanart.jpg/\","
                            + "\"poster\":\"image://smb%3a%2f%2fnas%2fposter.jpg/\"}}]}";
                    break;
                case "VideoLibrary.GetEpisodes":
                    if (p.has("tvshowid")) {
                        same("kodi next episode of the right show", 31L, p.num("tvshowid", 0));
                        result = "{\"episodes\":[{\"episodeid\":88,\"title\":\"Pilot\",\"showtitle\":\"Glasshouse\","
                                + "\"season\":2,\"episode\":3,\"lastplayed\":\"\",\"art\":{}}]}";
                    } else {
                        result = "{\"episodes\":[{\"episodeid\":41,\"title\":\"Six chefs\",\"showtitle\":\"Cold Kitchen\","
                                + "\"season\":1,\"episode\":8,\"tvshowid\":30,\"lastplayed\":\"2026-12-21 21:30:00\","
                                + "\"resume\":{\"position\":2000,\"total\":2540},\"art\":{\"thumb\":\"image://thumb.jpg/\","
                                + "\"tvshow.fanart\":\"image://show-fanart.jpg/\"}}]}";
                    }
                    break;
                case "VideoLibrary.GetTVShows":
                    result = "{\"tvshows\":[{\"tvshowid\":30,\"title\":\"Cold Kitchen\",\"lastplayed\":\"2026-12-21 21:30:00\"},"
                            + "{\"tvshowid\":31,\"title\":\"Glasshouse\",\"lastplayed\":\"2026-12-19 20:00:00\"}]}";
                    break;
                case "VideoLibrary.GetRecentlyAddedMovies":
                    same("kodi recently added asks for when", true, p.arr("properties").strs().contains("dateadded"));
                    result = "{\"limits\":{\"start\":0,\"end\":2,\"total\":2},\"movies\":["
                            + "{\"movieid\":14,\"label\":\"Saltmarsh\",\"title\":\"Saltmarsh\",\"year\":2026,\"plot\":\"Birds.\","
                            + "\"dateadded\":\"2026-12-21 12:00:00\",\"resume\":{\"position\":0,\"total\":0},"
                            + "\"art\":{\"fanart\":\"image://saltmarsh.jpg/\"}},"
                            + "{\"movieid\":12,\"title\":\"The Quiet Planet\",\"year\":2023,\"dateadded\":\"2026-11-02 09:00:00\","
                            + "\"art\":{}}]}";
                    break;
                case "VideoLibrary.GetRecentlyAddedEpisodes":
                    result = "{\"episodes\":[{\"episodeid\":90,\"title\":\"Thaw\",\"showtitle\":\"Glasshouse\","
                            + "\"season\":2,\"episode\":4,\"dateadded\":\"2026-12-22 06:30:00\","
                            + "\"art\":{\"tvshow.fanart\":\"image://glasshouse.jpg/\"}}]}";
                    break;
                case "Player.Open":
                    played.add(p.toString());
                    result = "\"OK\"";
                    break;
                default:
                    return "{\"jsonrpc\":\"2.0\",\"id\":1,\"error\":{\"code\":-32601,\"message\":\"Method not found.\"}}";
            }
            return "{\"jsonrpc\":\"2.0\",\"id\":1,\"result\":" + result + "}";
        });
        Kodi kodi = new Kodi(TimeZone.getTimeZone("UTC"));
        Account a = Kodi.account("kodi1", s.base(), "kodi", "pw");
        kodi.check(a);
        same("kodi name", "Kodi (Lounge)", a.name);
        Source.Found f = kodi.read(a, 20, false);
        same("kodi in progress", 2, f.lately.size());
        Title ep = f.lately.get(0);
        same("kodi newest first", "Cold Kitchen", ep.name);
        same("kodi detail", "S1 E8 \u00b7 9 min left \u00b7 Kodi", ep.detail());
        same("kodi picture: the show's fanart", s.base() + "/image/image%3A%2F%2Fshow-fanart.jpg%2F", ep.picture);
        same("kodi film detail", "2023 \u00b7 1 h 10 min left \u00b7 Kodi", f.lately.get(1).detail());
        same("kodi next, not the show in progress", 1, f.next.size());
        same("kodi next episode", "S2 E3 \u00b7 Kodi", f.next.get(0).detail());
        same("kodi no latest unless asked", 0, f.latest.size());
        f = kodi.read(a, 20, true);
        same("kodi latest", 3, f.latest.size());
        same("kodi latest newest first", "Glasshouse", f.latest.get(0).name);
        same("kodi latest episode", "S2 E4 \u00b7 Kodi", f.latest.get(0).detail());
        same("kodi latest when added", Time.iso("2026-12-22T06:30:00Z"), f.latest.get(0).when);
        same("kodi latest picture", s.base() + "/image/image%3A%2F%2Fsaltmarsh.jpg%2F", f.latest.get(1).picture);
        same("kodi latest plays", "movie", f.latest.get(1).open.what.str("kind"));
        same("kodi latest, at most", 2, kodi.read(a, 2, true).latest.size());
        kodi.play(a, "episode", 41);
        same("kodi plays from where it was left", "{\"item\":{\"episodeid\":41},\"options\":{\"resume\":true}}",
                played.get(0));
        Account wrong = Kodi.account("kodi2", s.base(), "kodi", "nope");
        boolean out = false;
        try {
            kodi.read(wrong, 20, false);
        } catch (IOException e) {
            out = Lately.signedOut(e);
        }
        check("kodi wrong password", out);
        boolean said = false;
        try {
            kodi.call(a, "Nope.Nothing", new Json.Obj());
        } catch (IOException e) {
            said = e.getMessage().contains("Method not found");
        }
        check("kodi errors come through", said);
        s.stop();
    }

    // ----- Stremio ---------------------------------------------------------------------------

    static void stremio() throws Exception {
        Fake link = new Fake();
        Fake api = new Fake();
        AtomicInteger polls = new AtomicInteger();
        link.on("GET /api/v2/create", x -> "{\"result\":{\"success\":true,\"code\":\"XAB7\",\"link\":\"https://link.stremio.com/XAB7\","
                + "\"qrcode\":\"https://link.stremio.com/qr?data=XAB7\"}}");
        link.on("GET /api/v2/read", x -> {
            same("stremio asks about the code", "type=Read&code=XAB7", x.getRequestURI().getQuery());
            return polls.incrementAndGet() < 2 ? "{\"error\":{\"code\":101,\"message\":\"Invalid or expired token\"}}"
                    : "{\"result\":{\"authKey\":\"st-key\"}}";
        });
        String items = "["
                + "{\"_id\":\"tt0000001\",\"name\":\"Last Train North\",\"type\":\"movie\",\"poster\":\"https://img/p1.jpg\","
                + "\"removed\":false,\"temp\":false,\"_ctime\":\"2026-12-01T00:00:00.000Z\",\"_mtime\":\"2026-12-21T19:00:00.000Z\","
                + "\"state\":{\"lastWatched\":\"2026-12-21T19:00:00.000Z\",\"timeWatched\":1,\"timeOffset\":1500000,"
                + "\"overallTimeWatched\":1,\"timesWatched\":0,\"flaggedWatched\":0,\"duration\":6000000,\"video_id\":\"tt0000001\","
                + "\"watched\":\"\",\"noNotif\":false}},"
                + "{\"_id\":\"tt0000002\",\"name\":\"Ninth Floor\",\"type\":\"series\",\"poster\":\"https://img/p2.jpg\","
                + "\"removed\":true,\"temp\":true,\"_mtime\":\"2026-12-22T08:00:00.000Z\","
                + "\"state\":{\"lastWatched\":\"2026-12-22T08:00:00.000Z\",\"timeOffset\":600000,\"duration\":2400000,"
                + "\"video_id\":\"tt0000002:1:2\"}},"
                + "{\"_id\":\"tt0000003\",\"name\":\"Gone\",\"type\":\"movie\",\"removed\":true,\"temp\":false,"
                + "\"_mtime\":\"2026-12-22T09:00:00.000Z\",\"state\":{\"timeOffset\":5,\"duration\":10}},"
                + "{\"_id\":\"yt_id:abc\",\"name\":\"A channel\",\"type\":\"other\",\"_mtime\":\"2026-12-22T09:00:00.000Z\","
                + "\"state\":{\"timeOffset\":5,\"duration\":10}},"
                + "{\"_id\":\"kitsu:5\",\"name\":\"Unstarted\",\"type\":\"series\",\"poster\":\"https://img/p5.jpg\","
                + "\"_mtime\":\"2026-12-22T09:00:00.000Z\",\"state\":{\"timeOffset\":0,\"duration\":0}},"
                + "{\"_id\":\"kitsu:6\",\"name\":\"Elsewhere\",\"type\":\"series\",\"poster\":\"http://insecure/p6.jpg\","
                + "\"_mtime\":\"2026-12-18T09:00:00.000Z\",\"state\":{\"timeOffset\":100,\"duration\":1000,\"video_id\":\"kitsu:6:1:4\"}}"
                + "]";
        api.on("POST /api/datastoreMeta", x -> {
            Json.Obj b = Json.object(body(x));
            if (!b.str("authKey").equals("st-key")) {
                return "{\"error\":{\"message\":\"Session not found\",\"code\":1}}";
            }
            same("stremio meta of the library", "libraryItem", b.str("collection"));
            StringBuilder meta = new StringBuilder("{\"result\":[");
            List<Json.Obj> all = Json.array(items).objs();
            for (int i = 0; i < all.size(); i++) {
                meta.append(i == 0 ? "" : ",").append("[\"").append(all.get(i).str("_id")).append("\",")
                        .append(Time.iso(all.get(i).str("_mtime"))).append("]");
            }
            return meta.append("]}").toString();
        });
        api.on("POST /api/datastoreGet", x -> {
            Json.Obj b = Json.object(body(x));
            same("stremio asks for some, not all", false, b.get("all"));
            same("stremio asks for the ids", 6, b.arr("ids").size());
            return "{\"result\":" + items + "}";
        });
        Stremio st = new Stremio(link.base(), api.base(), "https://images.metahub.space");
        Stremio.Code c = st.code();
        same("stremio code", "XAB7", c.code);
        same("stremio page", "https://link.stremio.com/XAB7", c.page);
        same("stremio before approval", null, st.done("stremio1", c));
        Account a = st.done("stremio1", c);
        same("stremio key", "st-key", a.token);
        Source.Found f = st.read(a, 20, false);
        same("stremio continue watching", 3, f.lately.size());
        same("stremio newest first", "Ninth Floor", f.lately.get(0).name);
        same("stremio episode", "S1 E2 \u00b7 30 min left \u00b7 Stremio", f.lately.get(0).detail());
        same("stremio wide picture", "https://images.metahub.space/background/medium/tt0000002/img", f.lately.get(0).picture);
        same("stremio film", "1 h 15 min left \u00b7 Stremio", f.lately.get(1).detail());
        same("stremio other ids keep their episode", "S1 E4 \u00b7 Stremio", f.lately.get(2).detail());
        same("stremio no insecure pictures", "", f.lately.get(2).picture);
        same("stremio opens the episode", "tt0000002:1:2", f.lately.get(0).open.what.str("video"));
        a.token = "lost";
        boolean out = false;
        try {
            st.read(a, 20, false);
        } catch (IOException e) {
            out = Lately.signedOut(e);
        }
        check("stremio signed out", out);
        link.stop();
        api.stop();
    }

    // ----- Everything at once ----------------------------------------------------------------

    static void together() throws Exception {
        Fake jf = new Fake();
        jf.on("GET /Users/u1/Items/Resume", x -> RESUME);
        jf.on("GET /Shows/NextUp", x -> NEXT_UP);
        Fake slow = new Fake();
        slow.on("GET /Users/u2/Items/Resume", x -> {
            throw new Status(401);
        });
        Lately.Places at = new Lately.Places();
        at.plex = "http://127.0.0.1:1";
        Lately lately = new Lately(CLIENT, at, TimeZone.getTimeZone("UTC"));
        Account good = new Account("jellyfin1", Account.Service.JELLYFIN);
        good.server = jf.base();
        good.user = "u1";
        good.token = "t";
        Account out = new Account("jellyfin2", Account.Service.JELLYFIN);
        out.server = slow.base();
        out.user = "u2";
        out.token = "t";
        Account gone = Kodi.account("kodi1", "http://127.0.0.1:1", "", "");
        long start = System.currentTimeMillis();
        Lately.Rows rows = lately.read(java.util.Arrays.asList(good, out, gone));
        check("together: quick when a server is off", System.currentTimeMillis() - start < Lately.PATIENCE_MS);
        same("together: what worked", 2, rows.lately.size());
        same("together: newest first", "Harbour Lights", rows.lately.get(0).name);
        same("together: next", 1, rows.next.size());
        check("together: signed out", rows.signedOut.contains("jellyfin2"));
        same("together: a server that is off", "the server isn't answering", rows.trouble.get("kodi1"));
        same("together: nothing connected", 0, lately.read(new ArrayList<>()).lately.size());
        same("together: ids are unique and plain", "jellyfin1-e5a1b2c3d4e5f60718293a4b5c6d7e8f", rows.lately.get(0).id());
        same("together: no latest unless asked", 0, rows.latest.size());
        // Latest holds what's new, less what is already in the other rows.
        jf.on("GET /Users/u1/Items/Latest", x -> "["
                + "{\"Name\":\"The Quiet Planet\",\"Id\":\"f11f\",\"Type\":\"Movie\",\"DateCreated\":\"2026-12-22T00:00:00Z\"},"
                + "{\"Name\":\"Saltmarsh\",\"Id\":\"5a17\",\"Type\":\"Movie\",\"DateCreated\":\"2026-12-21T00:00:00Z\"},"
                + "{\"Name\":\"Pilot\",\"Id\":\"e7\",\"Type\":\"Episode\",\"SeriesName\":\"The Night Desk\","
                + "\"DateCreated\":\"2026-12-20T00:00:00Z\"}]");
        rows = lately.read(java.util.Arrays.asList(good, out, gone), true);
        same("together: latest leaves out what's in the other rows", 1, rows.latest.size());
        same("together: latest", "Saltmarsh", rows.latest.get(0).name);
        same("together: latest doesn't change the others", 2, rows.lately.size());
        same("together: a server that is off, with latest", "the server isn't answering", rows.trouble.get("kodi1"));

        List<Title> order = new ArrayList<>();
        long[] dates = {0, 500, 900, 0, 100};
        for (int i = 0; i < dates.length; i++) {
            Title t = new Title(good, "o" + i, Title.Open.of());
            t.when = dates[i];
            order.add(t);
        }
        Lately.inOrder(order);
        same("in order: as the server put them", "0 500 500 500 100", order.get(0).when + " " + order.get(1).when + " "
                + order.get(2).when + " " + order.get(3).when + " " + order.get(4).when);
        jf.stop();
        slow.stop();
    }

    static void discover() throws Exception {
        try (DatagramSocket server = new DatagramSocket(0, InetAddress.getLoopbackAddress())) {
            Thread answer = new Thread(() -> {
                try {
                    byte[] b = new byte[256];
                    DatagramPacket p = new DatagramPacket(b, b.length);
                    server.receive(p);
                    same("discover asks for jellyfin", "who is JellyfinServer?",
                            new String(p.getData(), 0, p.getLength(), StandardCharsets.UTF_8));
                    byte[] r = ("{\"Address\":\"http://192.168.1.20:8096\",\"Id\":\"s1\",\"Name\":\"Den\","
                            + "\"EndpointAddress\":null}").getBytes(StandardCharsets.UTF_8);
                    server.send(new DatagramPacket(r, r.length, p.getSocketAddress()));
                    server.send(new DatagramPacket(r, r.length, p.getSocketAddress()));
                } catch (IOException e) {
                    failed.add("discover: " + e);
                }
            });
            answer.start();
            List<Discover.Found> found = Discover.find(Account.Service.JELLYFIN, InetAddress.getLoopbackAddress(),
                    server.getLocalPort(), 700);
            answer.join();
            same("discover finds one server, once", 1, found.size());
            same("discover address", "http://192.168.1.20:8096", found.isEmpty() ? null : found.get(0).address);
            same("discover name", "Den", found.isEmpty() ? null : found.get(0).name);
        }
    }

    // ----- Stand-in servers ------------------------------------------------------------------

    interface Answer {
        String answer(HttpExchange x) throws IOException;
    }

    /** An answer other than 200. */
    static final class Status extends IOException {
        private static final long serialVersionUID = 1L;
        final int code;

        Status(int code) {
            super("HTTP " + code);
            this.code = code;
        }
    }

    /** An answer starting with this is a picture, drawn for the title after it. */
    static final String PICTURE = "picture:";

    static byte[] picture(String title) throws IOException {
        java.awt.image.BufferedImage img = new java.awt.image.BufferedImage(960, 540,
                java.awt.image.BufferedImage.TYPE_INT_RGB);
        java.awt.Graphics2D g = img.createGraphics();
        int h = title.hashCode();
        java.awt.Color a = java.awt.Color.getHSBColor((h & 0xff) / 255f, 0.45f, 0.55f);
        java.awt.Color b = java.awt.Color.getHSBColor(((h >> 8) & 0xff) / 255f, 0.5f, 0.2f);
        g.setPaint(new java.awt.GradientPaint(0, 0, a, 960, 540, b));
        g.fillRect(0, 0, 960, 540);
        g.setRenderingHint(java.awt.RenderingHints.KEY_ANTIALIASING, java.awt.RenderingHints.VALUE_ANTIALIAS_ON);
        g.setColor(new java.awt.Color(255, 255, 255, 40));
        g.fillOval(560, 60, 300, 300);
        g.dispose();
        java.io.ByteArrayOutputStream out = new java.io.ByteArrayOutputStream();
        javax.imageio.ImageIO.write(img, "png", out);
        return out.toByteArray();
    }

    static String body(HttpExchange x) throws IOException {
        return new String(Http.read(x.getRequestBody(), 1 << 20), StandardCharsets.UTF_8);
    }

    /** A web server on this computer that answers what each test tells it to. */
    static final class Fake {
        final HttpServer server;
        final Map<String, Answer> answers = new java.util.concurrent.ConcurrentHashMap<>();

        Fake() throws IOException {
            this(0);
        }

        Fake(int port) throws IOException {
            server = HttpServer.create(new InetSocketAddress(InetAddress.getLoopbackAddress(), port), 0);
            server.createContext("/", x -> {
                String key = x.getRequestMethod() + " " + x.getRequestURI().getPath();
                Answer a = answers.get(key);
                int code = 200;
                String text;
                try {
                    if (a == null) {
                        throw new Status(404);
                    }
                    text = a.answer(x);
                } catch (Status s) {
                    code = s.code;
                    text = "";
                } catch (IOException | RuntimeException e) {
                    code = 500;
                    text = e.toString();
                }
                byte[] b = text.startsWith(PICTURE) ? picture(text.substring(PICTURE.length()))
                        : text.getBytes(StandardCharsets.UTF_8);
                x.getResponseHeaders().set("Content-Type", text.startsWith(PICTURE) ? "image/png" : "application/json");
                x.sendResponseHeaders(code, b.length == 0 ? -1 : b.length);
                if (b.length > 0) {
                    try (OutputStream out = x.getResponseBody()) {
                        out.write(b);
                    }
                }
                x.close();
            });
            server.start();
        }

        void on(String what, Answer a) {
            answers.put(what, a);
        }

        String base() {
            return "http://127.0.0.1:" + server.getAddress().getPort();
        }

        void stop() {
            server.stop(0);
        }
    }
}
