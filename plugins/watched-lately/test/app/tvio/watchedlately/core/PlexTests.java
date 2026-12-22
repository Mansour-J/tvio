package app.tvio.watchedlately.core;

import java.io.IOException;
import java.util.ArrayList;
import java.util.List;
import java.util.TimeZone;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicInteger;

/**
 * Watched Lately and Plex, one scenario at a time: what a home with a real Plex server puts
 * it through, from entering the code to the server being switched off. {@link Tests} runs
 * these after its own checks. A scenario that throws fails by itself, and the rest still run.
 */
final class PlexTests {
    private PlexTests() {}

    interface Scenario {
        void play() throws Exception;
    }

    private static void scenario(String name, Scenario s) {
        try {
            s.play();
        } catch (Exception e) {
            Tests.check(name + ": " + e, false);
        }
    }

    static void all() {
        signingIn();
        waitingForTheCode();
        servers();
        reachingTheServer();
        rows();
        latest();
        opening();
        oddAnswers();
        turns();
    }

    // ----- Signing in ------------------------------------------------------------------------

    private static void signingIn() {
        scenario("sign-in: plex.tv is down", () -> {
            Tests.Fake web = new Tests.Fake();
            web.on("POST /api/v2/pins", x -> {
                throw new Tests.Status(503);
            });
            fails("sign-in: plex.tv is down", () -> new Plex(Tests.CLIENT, web.base()).pin());
            web.stop();
        });
        scenario("sign-in: an answer without a code", () -> {
            Tests.Fake web = new Tests.Fake();
            web.on("POST /api/v2/pins", x -> "{\"errors\":[]}");
            fails("sign-in: an answer without a code", () -> new Plex(Tests.CLIENT, web.base()).pin());
            web.stop();
        });
        scenario("sign-in: no internet", () ->
                fails("sign-in: no internet", () -> new Plex(Tests.CLIENT, "http://127.0.0.1:1").pin()));
        scenario("sign-in: a code plex.tv has forgotten", () -> {
            Tests.Fake web = new Tests.Fake();
            fails("sign-in: a code plex.tv has forgotten",
                    () -> new Plex(Tests.CLIENT, web.base()).token(new Plex.Pin(9, "ABCD", "")));
            web.stop();
        });
    }

    private static void waitingForTheCode() {
        scenario("code: entered after a while", () -> {
            AtomicInteger n = new AtomicInteger();
            Tests.same("code: entered after a while", "yes",
                    Waiting.until(() -> true, 1, 5000, () -> n.incrementAndGet() < 4 ? null : "yes"));
        });
        scenario("code: the network drops for a moment", () -> {
            AtomicInteger n = new AtomicInteger();
            Tests.same("code: the network drops for a moment", "yes", Waiting.until(() -> true, 1, 5000, () -> {
                switch (n.incrementAndGet()) {
                    case 1:
                        throw new java.net.SocketTimeoutException();
                    case 2:
                        throw new Http.Refused(429, "http://a");
                    case 3:
                        throw new Http.Refused(502, "http://a");
                    default:
                        return "yes";
                }
            }));
        });
        scenario("code: the network is gone", () -> {
            AtomicInteger n = new AtomicInteger();
            fails("code: the network is gone", () -> Waiting.until(() -> true, 1, 5000, () -> {
                n.incrementAndGet();
                throw new java.net.ConnectException();
            }));
            Tests.same("code: tried a few times first", Waiting.FAILURES, n.get());
        });
        scenario("code: plex.tv says no", () -> {
            AtomicInteger n = new AtomicInteger();
            fails("code: plex.tv says no", () -> Waiting.until(() -> true, 1, 5000, () -> {
                n.incrementAndGet();
                throw new Http.Refused(404, "http://a");
            }));
            Tests.same("code: not asked again after a no", 1, n.get());
        });
        scenario("code: never entered", () ->
                Tests.same("code: never entered", null, Waiting.until(() -> true, 5, 40, () -> null)));
        scenario("code: Back pressed while waiting", () -> {
            AtomicInteger n = new AtomicInteger();
            Tests.same("code: Back pressed while waiting", null,
                    Waiting.until(() -> n.get() < 2, 1, 5000, () -> {
                        n.incrementAndGet();
                        return null;
                    }));
            Tests.same("code: and not asked again", 2, n.get());
        });
    }

    // ----- Which servers ---------------------------------------------------------------------

    private static void servers() {
        scenario("servers: none", () -> Tests.same("servers: none", 0, listed("[]").size()));
        scenario("servers: only players", () -> Tests.same("servers: only players", 0,
                listed("[{\"name\":\"TV\",\"provides\":\"player\",\"connections\":[" + way("10.0.0.9", true, false) + "]}]").size()));
        scenario("servers: one with no way to reach it is left out", () ->
                Tests.same("servers: one with no way to reach it is left out", 0,
                        listed("[{\"name\":\"Off\",\"provides\":\"server\",\"connections\":[]}]").size()));
        scenario("servers: a server without a token of its own uses the user's", () ->
                Tests.same("servers: a server without a token of its own uses the user's", "user-token",
                        listed("[{\"name\":\"Den\",\"provides\":\"server\",\"clientIdentifier\":\"d1\",\"connections\":["
                                + way("10.0.0.2", true, false) + "]}]").get(0).token));
        scenario("servers: home, then away, then the relay", () -> {
            List<String> ways = listed("[{\"name\":\"Den\",\"provides\":\"server\",\"clientIdentifier\":\"d1\",\"connections\":["
                    + way("9.9.9.9", false, true) + "," + way("8.8.8.8", false, false) + "," + way("10.0.0.2", true, false)
                    + "]}]").get(0).addresses;
            Tests.same("servers: home, then away, then the relay", "[https://10.0.0.2.plex.direct:32400, "
                    + "http://10.0.0.2:32400, https://8.8.8.8.plex.direct:32400, https://9.9.9.9.plex.direct:32400]", ways.toString());
        });
        scenario("servers: the account keeps every way, and the server's id", () -> {
            Account a = Plex.account("plex1", listed("[{\"name\":\"Den\",\"provides\":\"server\",\"clientIdentifier\":\"d1\","
                    + "\"connections\":[" + way("10.0.0.2", true, false) + "," + way("8.8.8.8", false, false) + "]}]").get(0));
            Account kept = Account.load(Json.object(a.save().toString()));
            Tests.same("servers: every way kept", 3, Servers.addresses(kept).size());
            Tests.same("servers: id kept", "d1", kept.extra.str("machine"));
            Tests.same("servers: name shown", "Plex: Den", kept.describe());
        });
    }

    // ----- Reaching the server ---------------------------------------------------------------

    private static void reachingTheServer() {
        scenario("reaching: Plex in Docker also gives addresses that never answer", () -> {
            // Docker's own 172.17 addresses, first in the list and silent from the TV.
            Silent one = new Silent();
            Silent two = new Silent();
            Tests.Fake real = server(FILM);
            Account a = account(one.base(), two.base(), real.base());
            long start = System.currentTimeMillis();
            Tests.same("reaching: past silent addresses", 1, plex().read(a, 20, false).lately.size());
            long took = System.currentTimeMillis() - start;
            Tests.check("reaching: past silent addresses in time for the row (" + took + " ms)", took < Http.WAIT_MS);
            Tests.same("reaching: the one that answered is first next time", real.base(), a.server);
            one.stop();
            two.stop();
            real.stop();
        });
        scenario("reaching: an address that now belongs to something else", () -> {
            for (int code : new int[] {401, 403, 404, 500}) {
                Tests.Fake router = new Tests.Fake();
                router.on("GET /hubs/continueWatching/items", x -> {
                    throw new Tests.Status(code);
                });
                Tests.Fake real = server(FILM);
                Tests.same("reaching: past something else that answers " + code, 1,
                        plex().read(account(router.base(), real.base()), 20, false).lately.size());
                router.stop();
                real.stop();
            }
        });
        scenario("reaching: an address that answers with a web page", () -> {
            Tests.Fake router = server("<html>Welcome to your router</html>");
            Tests.Fake real = server(FILM);
            Tests.same("reaching: past a web page", 1,
                    plex().read(account(router.base(), real.base()), 20, false).lately.size());
            router.stop();
            real.stop();
        });
        scenario("reaching: a home address that answers is the only one asked", () -> {
            AtomicInteger away = new AtomicInteger();
            Tests.Fake home = server(FILM);
            Tests.Fake far = new Tests.Fake();
            far.on("GET /hubs/continueWatching/items", x -> {
                away.incrementAndGet();
                return FILM;
            });
            Account a = account(home.base(), far.base());
            plex().read(a, 20, false);
            Tests.same("reaching: the internet left alone", 0, away.get());
            Tests.same("reaching: home stays first", home.base(), a.server);
            home.stop();
            far.stop();
        });
        scenario("reaching: the server is off", () -> {
            Lately.Rows r = lately().read(java.util.Arrays.asList(account("http://127.0.0.1:1", "http://127.0.0.1:2")));
            Tests.same("reaching: off, said plainly", "the server isn't answering", r.trouble.get("plex1"));
            Tests.check("reaching: off isn't signed out", r.signedOut.isEmpty());
        });
        scenario("reaching: the server comes back", () -> {
            Tests.Fake first = server(FILM);
            String base = first.base();
            Account a = account(base);
            Lately l = lately();
            first.stop();
            Tests.same("reaching: gone", 1, l.read(java.util.Arrays.asList(a)).trouble.size());
            Tests.Fake again = new Tests.Fake(Integer.parseInt(base.substring(base.lastIndexOf(':') + 1)));
            again.on("GET /hubs/continueWatching/items", x -> FILM);
            Tests.same("reaching: back", 1, l.read(java.util.Arrays.asList(a)).lately.size());
            again.stop();
        });
        scenario("reaching: signed out at every address that answers", () -> {
            Tests.Fake s = new Tests.Fake();
            s.on("GET /hubs/continueWatching/items", x -> {
                throw new Tests.Status(401);
            });
            Lately.Rows r = lately().read(java.util.Arrays.asList(account(s.base(), "http://127.0.0.1:1")));
            Tests.check("reaching: signed out, though another address is dead", r.signedOut.contains("plex1"));
            Tests.same("reaching: signed out, said plainly", "needs signing in again", r.trouble.get("plex1"));
            s.stop();
        });
        scenario("reaching: an account with no address", () ->
                fails("reaching: an account with no address", () -> plex().read(account(""), 20, false)));
    }

    // ----- The two rows ----------------------------------------------------------------------

    private static void rows() {
        scenario("rows: nothing being watched", () -> {
            Source.Found f = read("{\"MediaContainer\":{\"size\":0}}");
            Tests.same("rows: nothing being watched", 0, f.lately.size() + f.next.size());
        });
        scenario("rows: the last one watched is first", () -> {
            Tests.Fake s = server(hub(
                    "{\"ratingKey\":\"1\",\"type\":\"movie\",\"title\":\"Older\",\"viewOffset\":600000,\"duration\":6000000,\"lastViewedAt\":100}",
                    "{\"ratingKey\":\"2\",\"type\":\"movie\",\"title\":\"Newer\",\"viewOffset\":600000,\"duration\":6000000,\"lastViewedAt\":200}"));
            Tests.same("rows: the last one watched is first", "Newer",
                    lately().read(java.util.Arrays.asList(account(s.base()))).lately.get(0).name);
            s.stop();
        });
        scenario("rows: what the Halo layout shows beside a film", () -> {
            Tests.Fake s = server(hub("{\"ratingKey\":\"7\",\"type\":\"movie\",\"title\":\"Film\",\"year\":2023,"
                    + "\"viewOffset\":3600000,\"duration\":6000000,\"contentRating\":\"PG-13\",\"thumb\":\"/t/7\",\"art\":\"/a/7\","
                    + "\"Genre\":[{\"tag\":\"Drama\"},{\"tag\":\"Mystery|Crime\"},{\"tag\":\"War\"},{\"tag\":\"Fourth\"}]}"));
            Title t = lately().read(java.util.Arrays.asList(account(s.base()))).lately.get(0);
            Tests.same("halo: a film's tags", "2023|Drama|Mystery/Crime|War|PG-13", t.tags());
            Tests.same("halo: no episode code", "", t.code());
            Tests.same("halo: times", "6000 3600", t.length + " " + t.at);
            Tests.same("halo: upright poster", s.base()
                    + "/photo/:/transcode?width=360&height=540&minSize=1&upscale=1&url=%2Ft%2F7", t.tall);
            s.stop();
        });
        scenario("rows: what the Halo layout shows beside an episode", () -> {
            Source.Found f = read(hub("{\"ratingKey\":\"9\",\"type\":\"episode\",\"grandparentTitle\":\"Series\",\"title\":\"Frost\","
                    + "\"parentIndex\":2,\"index\":15,\"viewOffset\":60001,\"duration\":2700000,"
                    + "\"thumb\":\"/still\",\"grandparentThumb\":\"/poster\"}"));
            Title t = f.lately.get(0);
            Tests.same("halo: an episode's code", "S02\u00b7E15", t.code());
            Tests.same("halo: what is left, in whole seconds", 2639L, t.length - t.at);
            Tests.same("halo: an episode's tags", "Series", t.tags());
            Tests.check("halo: the series' poster, not a still", t.tall.endsWith("url=%2Fposter"));
        });
        scenario("rows: a title with nothing more to say", () -> {
            Title t = read(hub("{\"ratingKey\":\"1\",\"type\":\"movie\",\"title\":\"Bare\"}")).next.get(0);
            Tests.same("halo: no poster, tags or length", "  0", t.tall + " " + t.tags() + " " + t.length);
        });
        scenario("rows: one card a series, not one for each episode", () -> {
            Tests.Fake s = server(hub(episode("1", "Harbour Lights", 2, 5, 600000), episode("2", "Harbour Lights", 2, 6, 0),
                    episode("3", "Two Rivers", 1, 1, 0)));
            Lately.Rows r = lately().read(java.util.Arrays.asList(account(s.base())));
            Tests.same("rows: the episode under way", 1, r.lately.size());
            Tests.same("rows: up next leaves that series out", "Two Rivers", r.next.get(0).name);
            Tests.same("rows: and has nothing else", 1, r.next.size());
            s.stop();
        });
        scenario("rows: no more than fit", () -> {
            String[] many = new String[50];
            for (int i = 0; i < many.length; i++) {
                many[i] = episode("" + (i + 1), "Series " + i, 1, 1, 600000);
            }
            Tests.Fake s = server(hub(many));
            Tests.same("rows: no more than fit", Lately.MOST,
                    lately().read(java.util.Arrays.asList(account(s.base()))).lately.size());
            s.stop();
        });
        scenario("rows: two Plex servers", () -> {
            Tests.Fake one = server(FILM);
            Tests.Fake two = server(FILM);
            Account b = new Account("plex2", Account.Service.PLEX);
            b.server = two.base();
            Lately.Rows r = lately().read(java.util.Arrays.asList(account(one.base()), b));
            Tests.same("rows: two Plex servers", 2, r.lately.size());
            Tests.check("rows: the same number on each is not the same title", !r.lately.get(0).id().equals(r.lately.get(1).id()));
            one.stop();
            two.stop();
        });
        scenario("rows: a special", () ->
                Tests.same("rows: a special", "S0 E3 \u00b7 Plex", read(hub(episode("1", "Show", 0, 3, 0))).next.get(0).detail()));
        scenario("rows: an episode known by its date, as the news is", () -> {
            Title t = read(hub("{\"ratingKey\":\"1\",\"type\":\"episode\",\"grandparentTitle\":\"The News\",\"title\":\"Monday\","
                    + "\"parentIndex\":2026,\"originallyAvailableAt\":\"2026-12-21\",\"duration\":60000}")).next.get(0);
            Tests.same("rows: an episode known by its date", "2026-12-21 \u00b7 Plex", t.detail());
        });
        scenario("rows: almost finished", () -> {
            Title t = read(hub("{\"ratingKey\":\"1\",\"type\":\"movie\",\"title\":\"F\",\"viewOffset\":5990000,\"duration\":6000000}")).lately.get(0);
            Tests.same("rows: almost finished says no minutes", "Plex", t.detail());
        });
        scenario("rows: further on than its length", () ->
                Tests.same("rows: further on than its length", 1.0,
                        read(hub("{\"ratingKey\":\"1\",\"type\":\"movie\",\"title\":\"F\",\"viewOffset\":9,\"duration\":5}")).lately.get(0).progress));
        scenario("rows: names in any script", () ->
                Tests.same("rows: names in any script", "\u5343\u3068\u5343\u5c0b \u201cM\u0101ori\u201d",
                        read(hub("{\"ratingKey\":\"1\",\"type\":\"movie\",\"title\":\"\u5343\u3068\u5343\u5c0b \u201cM\u0101ori\u201d\"}")).next.get(0).name));
        scenario("rows: no artwork", () ->
                Tests.same("rows: no artwork", "", read(FILM).lately.get(0).picture));
        scenario("rows: artwork elsewhere on the web is not asked of the server", () ->
                Tests.same("rows: artwork elsewhere on the web", "", read(hub("{\"ratingKey\":\"1\",\"type\":\"movie\","
                        + "\"title\":\"F\",\"art\":\"https://example.com/a.jpg\"}")).next.get(0).picture));
    }

    // ----- Latest ----------------------------------------------------------------------------

    private static void latest() {
        scenario("latest: signed out while reading it", () -> {
            Tests.Fake s = server(FILM);
            s.on("GET /library/recentlyAdded", x -> {
                throw new Tests.Status(401);
            });
            boolean out = false;
            try {
                plex().read(account(s.base()), 20, true);
            } catch (IOException e) {
                out = Lately.signedOut(e);
            }
            Tests.check("latest: signed out while reading it", out);
            s.stop();
        });
        scenario("latest: nothing new", () -> {
            Tests.Fake s = server(FILM);
            s.on("GET /library/recentlyAdded", x -> "{\"MediaContainer\":{\"size\":0}}");
            Tests.same("latest: nothing new", 0, plex().read(account(s.base()), 20, true).latest.size());
            s.stop();
        });
    }

    // ----- Opening a title ---------------------------------------------------------------------

    private static void opening() {
        scenario("open: one under way carries on from where it was", () -> Tests.same("open: one under way",
                "plex://watch/video?uri=server%3A%2F%2Fabc123%2Fcom.plexapp.plugins.library%2Flibrary%2Fmetadata%2F7&offset=3600",
                Plex.link(read(FILM).lately.get(0).open.what)));
        scenario("open: the next episode starts at its start", () -> Tests.check("open: the next episode",
                Plex.link(read(hub(episode("8", "Show", 1, 2, 0))).next.get(0).open.what).endsWith("%2F8&offset=0")));
        for (String type : new String[] {"movie", "episode", "season"}) {
            scenario("open: a new " + type + " plays from its start", () ->
                    Tests.same("open: a new " + type, "plex://watch/video?uri=server%3A%2F%2Fabc123%2Fcom.plexapp.plugins.library"
                            + "%2Flibrary%2Fmetadata%2F9&offset=0", added(type)));
        }
        scenario("open: watching more changes the link, so the card is made again", () -> {
            String before = Links.make("plex1", read(FILM).lately.get(0).open);
            String after = Links.make("plex1", read(FILM.replace("3600000", "3700000")).lately.get(0).open);
            Tests.check("open: a new place to start from", !before.equals(after));
        });
        for (String[] bad : new String[][] {{"7/../8", "abc"}, {"", "abc"}, {"7", ""}, {"7", "abc/x"}, {"7&x=1", "abc"}}) {
            Tests.same("open: not a title: " + bad[0] + " on " + bad[1], "",
                    Plex.link(Title.Open.of("key", bad[0], "server", bad[1], "at", "1").what));
        }
        Tests.check("open: a place that isn't a number is ignored",
                !Plex.link(Title.Open.of("key", "7", "server", "abc", "at", "1&x=2").what).contains("x=2"));
    }

    // ----- Answers that aren't as documented --------------------------------------------------

    private static void oddAnswers() {
        scenario("odd: titles with no number, or of another kind", () -> {
            Source.Found f = read(hub("{\"type\":\"movie\",\"title\":\"No key\"}", "{\"ratingKey\":\"2\",\"type\":\"clip\",\"title\":\"Trailer\"}"));
            Tests.same("odd: left out", 0, f.lately.size() + f.next.size());
        });
        scenario("odd: numbers sent as text", () -> {
            Source.Found f = read(hub("{\"ratingKey\":3,\"type\":\"movie\",\"title\":\"F\"}"));
            Tests.same("odd: a number for a key", "3", f.next.get(0).key);
        });
        scenario("odd: an empty answer", () -> {
            Source.Found f = read("{}");
            Tests.same("odd: an empty answer is no titles", 0, f.lately.size() + f.next.size());
        });
    }

    // ----- When to read -----------------------------------------------------------------------

    private static void turns() {
        Turns t = new Turns(60_000);
        Tests.check("turns: the first time", t.start(1000, false));
        Tests.check("turns: one read at a time", !t.start(1001, false));
        Tests.check("turns: nothing changed, so no second read", !t.finish(1500));
        Tests.check("turns: not again within a minute", !t.start(61_000, false));
        Tests.check("turns: again after a minute", t.start(61_500, false));
        t.finish(62_000);
        Tests.check("turns: at once when an account is added", t.start(62_001, true));
        Tests.check("turns: an account added during a read", !t.start(62_002, true));
        Tests.check("turns: is read straight after", t.finish(63_000));
        Tests.check("turns: which counts as a read under way", !t.start(63_001, false));
        Tests.check("turns: and happens once", !t.finish(64_000));
        Tests.check("turns: the clock was put back", t.start(10, false));
        t.finish(20);
        Turns early = new Turns(60_000);
        Tests.check("turns: a clock that starts at nothing", early.start(5, false));
    }

    // ----- Helpers ---------------------------------------------------------------------------

    static final String FILM = hub("{\"ratingKey\":\"7\",\"type\":\"movie\",\"title\":\"Film\",\"year\":2023,"
            + "\"viewOffset\":3600000,\"duration\":6000000,\"lastViewedAt\":1766395000}");

    static String hub(String... titles) {
        return "{\"MediaContainer\":{\"size\":" + titles.length + ",\"Metadata\":[" + String.join(",", titles) + "]}}";
    }

    private static String episode(String key, String series, int season, int number, long offset) {
        return "{\"ratingKey\":\"" + key + "\",\"type\":\"episode\",\"grandparentTitle\":\"" + series + "\",\"title\":\"T\","
                + "\"parentIndex\":" + season + ",\"index\":" + number + ",\"viewOffset\":" + offset + ",\"duration\":2700000}";
    }

    private static String way(String address, boolean local, boolean relay) {
        return "{\"address\":\"" + address + "\",\"port\":32400,\"uri\":\"https://" + address + ".plex.direct:32400\","
                + "\"local\":" + local + ",\"relay\":" + relay + "}";
    }

    private static List<Plex.Server> listed(String answer) throws IOException {
        Tests.Fake web = new Tests.Fake();
        web.on("GET /api/v2/resources", x -> answer);
        try {
            return new Plex(Tests.CLIENT, web.base()).servers("user-token");
        } finally {
            web.stop();
        }
    }

    private static Tests.Fake server(String answer) throws IOException {
        Tests.Fake s = new Tests.Fake();
        s.on("GET /hubs/continueWatching/items", x -> answer);
        return s;
    }

    private static Source.Found read(String answer) throws IOException {
        Tests.Fake s = server(answer);
        try {
            return plex().read(account(s.base()), 20, false);
        } finally {
            s.stop();
        }
    }

    private static Plex plex() {
        return new Plex(Tests.CLIENT, "http://127.0.0.1:1");
    }

    private static Lately lately() {
        return new Lately(Tests.CLIENT, new Lately.Places(), TimeZone.getTimeZone("UTC"));
    }

    private static Account account(String... addresses) {
        List<String> all = new ArrayList<>(java.util.Arrays.asList(addresses));
        Account a = new Account("plex1", Account.Service.PLEX);
        a.server = all.remove(0);
        for (String o : all) {
            a.others.add(o);
        }
        a.token = "t";
        a.extra.put("machine", "abc123");
        return a;
    }

    /** What OK opens for something just added to the library. */
    private static String added(String type) throws IOException {
        Tests.Fake s = server(FILM);
        s.on("GET /library/recentlyAdded", x -> hub("{\"ratingKey\":\"9\",\"type\":\"" + type + "\",\"title\":\"New\"}"));
        try {
            return Plex.link(plex().read(account(s.base()), 20, true).latest.get(0).open.what);
        } finally {
            s.stop();
        }
    }

    interface Attempt {
        Object go() throws IOException;
    }

    private static void fails(String what, Attempt a) {
        boolean failed = false;
        try {
            a.go();
        } catch (IOException e) {
            failed = !Lately.words(e).isEmpty();
        }
        Tests.check(what, failed);
    }

    /** Takes the connection and says nothing, as an address that leads nowhere does. */
    private static final class Silent {
        private final CountDownLatch over = new CountDownLatch(1);
        private final Tests.Fake fake = new Tests.Fake();

        Silent() throws IOException {
            fake.on("GET /hubs/continueWatching/items", x -> {
                try {
                    over.await(30, TimeUnit.SECONDS);
                } catch (InterruptedException e) {
                    Thread.currentThread().interrupt();
                }
                return "{}";
            });
        }

        String base() {
            return fake.base();
        }

        void stop() {
            over.countDown();
            fake.stop();
        }
    }
}
