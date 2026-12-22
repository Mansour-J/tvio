package app.tvio.watchedlately.core;

import java.util.concurrent.atomic.AtomicInteger;

/**
 * Stand-in Jellyfin and Kodi servers with made-up titles, to try Watched Lately on an
 * emulator without a real server: `cargo xtask plugin stand`. An emulator reaches this
 * computer as 10.0.2.2, so the addresses to type are 10.0.2.2:8096 and 10.0.2.2:8080.
 * Jellyfin approves the Quick Connect code by itself after a few seconds; with a name and
 * password, use "demo" and "demo". Kodi takes "kodi" and "kodi".
 */
public final class Stand {
    public static void main(String[] args) throws Exception {
        System.setProperty("java.awt.headless", "true");
        int jellyfinPort = args.length > 0 ? Integer.parseInt(args[0]) : 8096;
        int kodiPort = args.length > 1 ? Integer.parseInt(args[1]) : 8080;
        jellyfin(new Tests.Fake(jellyfinPort));
        kodi(new Tests.Fake(kodiPort));
        System.out.println("Stand-in Jellyfin on port " + jellyfinPort + " and Kodi on port " + kodiPort + ".");
        System.out.println("From an emulator: 10.0.2.2:" + jellyfinPort + " and 10.0.2.2:" + kodiPort
                + ". Stop with Ctrl+C.");
        Thread.currentThread().join();
    }

    static void jellyfin(Tests.Fake s) {
        AtomicInteger polls = new AtomicInteger();
        String login = "{\"User\":{\"Name\":\"demo\",\"Id\":\"u1\"},\"AccessToken\":\"stand-token\",\"ServerId\":\"stand\"}";
        s.on("GET /System/Info/Public", x -> "{\"ServerName\":\"Stand-in Jellyfin\",\"Version\":\"10.10.7\","
                + "\"ProductName\":\"Jellyfin Server\",\"Id\":\"stand\"}");
        s.on("GET /QuickConnect/Enabled", x -> "true");
        s.on("POST /QuickConnect/Initiate", x -> {
            polls.set(0);
            return "{\"Authenticated\":false,\"Secret\":\"stand-secret\",\"Code\":\"424242\"}";
        });
        s.on("GET /QuickConnect/Connect", x -> "{\"Authenticated\":" + (polls.incrementAndGet() >= 3) + "}");
        s.on("POST /Users/AuthenticateWithQuickConnect", x -> login);
        s.on("POST /Users/AuthenticateByName", x -> {
            Json.Obj b = Json.object(Tests.body(x));
            if (!b.str("Username").equals("demo") || !b.str("Pw").equals("demo")) {
                throw new Tests.Status(401);
            }
            return login;
        });
        s.on("GET /Users/u1/Items/Resume", x -> "{\"Items\":["
                + item("e1", "Episode", "Harbour Lights", "The Ledger", 2, 5, 0.62, "2026-12-21T20:15:07Z",
                        "A harbour master keeps a ledger of every boat that never came back, and one of them just did.")
                + "," + item("m1", "Movie", "The Quiet Planet", "", 0, 0, 0.34, "2026-12-20T19:00:00Z",
                        "A sound engineer travels the world recording places with no human noise at all.")
                + "," + item("e2", "Episode", "Marlow Street", "Number Nine", 4, 2, 0.27, "2026-12-18T21:00:00Z",
                        "Neighbours on a single street in a northern town, over forty years.")
                + "]}");
        s.on("GET /Shows/NextUp", x -> "{\"Items\":["
                + item("e3", "Episode", "Two Rivers", "Where They Meet", 3, 1, 0, "", "")
                + "," + item("e4", "Episode", "The Night Desk", "Late Edition", 1, 5, 0, "", "")
                + "]}");
        // Latest: a bare list, newest first, with new episodes of one series as the series.
        s.on("GET /Users/u1/Items/Latest", x -> "["
                + added("s9", "Series", "Lantern Bay", "2026-12-22T07:00:00Z",
                        "A coastguard station on an island with one road and too many secrets.")
                + "," + added("m2", "Movie", "Saltmarsh", "2026-12-21T18:30:00Z",
                        "A year in the life of an estuary, from the birds that stop there on their way south.")
                + "," + added("m3", "Movie", "The Long Field", "2026-12-20T12:00:00Z",
                        "Two brothers inherit a farm, and one of them wants to sell it.")
                + "]");
        for (String id : new String[] {"e1", "m1", "e2", "e3", "e4", "s9", "m2", "m3"}) {
            for (String kind : new String[] {"Primary", "Thumb", "Backdrop"}) {
                s.on("GET /Items/" + id + "/Images/" + kind, x -> Tests.PICTURE + id);
            }
        }
    }

    static String item(String id, String type, String name, String episode, int season, int number, double progress,
            String when, String overview) {
        long runtime = 27_000_000_000L;
        Json.Obj o = new Json.Obj().put("Id", id).put("Type", type).put("RunTimeTicks", runtime).put("Overview", overview)
                .put("ImageTags", new Json.Obj().put("Primary", "p-" + id).put("Thumb", "t-" + id))
                .put("BackdropImageTags", Json.Arr.of("b-" + id))
                .put("UserData", new Json.Obj().put("PlaybackPositionTicks", (long) (runtime * progress))
                        .put("LastPlayedDate", when));
        if (type.equals("Episode")) {
            o.put("Name", episode).put("SeriesName", name).put("ParentIndexNumber", season).put("IndexNumber", number)
                    .put("SeriesId", "s-" + name.hashCode());
        } else {
            o.put("Name", name).put("ProductionYear", 2023);
        }
        return o.toString();
    }

    /** Something newly added: a film, or a series with new episodes. */
    static String added(String id, String type, String name, String when, String overview) {
        Json.Obj o = new Json.Obj().put("Id", id).put("Type", type).put("Name", name).put("ProductionYear", 2026)
                .put("Overview", overview).put("DateCreated", type.equals("Series") ? "2025-01-10T09:00:00Z" : when)
                .put("ImageTags", new Json.Obj().put("Primary", "p-" + id).put("Thumb", "t-" + id))
                .put("BackdropImageTags", Json.Arr.of("b-" + id)).put("UserData", new Json.Obj());
        if (type.equals("Series")) {
            o.put("DateLastMediaAdded", when).put("ChildCount", 3);
        }
        return o.toString();
    }

    static void kodi(Tests.Fake s) {
        s.on("POST /jsonrpc", x -> {
            Json.Obj ask = Json.object(Tests.body(x));
            String result;
            switch (ask.str("method")) {
                case "JSONRPC.Ping":
                    result = "\"pong\"";
                    break;
                case "XBMC.GetInfoLabels":
                    result = "{\"System.FriendlyName\":\"Stand-in Kodi\"}";
                    break;
                case "VideoLibrary.GetEpisodes":
                    result = ask.obj("params").has("tvshowid")
                            ? "{\"episodes\":[{\"episodeid\":9,\"title\":\"Frost\",\"showtitle\":\"Glasshouse\",\"season\":2,"
                                    + "\"episode\":3,\"art\":{\"tvshow.fanart\":\"image://glasshouse/\"}}]}"
                            : "{\"episodes\":[{\"episodeid\":8,\"title\":\"Six Chefs\",\"showtitle\":\"Cold Kitchen\","
                                    + "\"season\":1,\"episode\":8,\"tvshowid\":30,\"lastplayed\":\"2026-12-21 21:30:00\","
                                    + "\"resume\":{\"position\":2000,\"total\":2540},\"plot\":\"Six chefs, one winter, and a "
                                    + "restaurant with no heating.\",\"art\":{\"tvshow.fanart\":\"image://cold-kitchen/\"}}]}";
                    break;
                case "VideoLibrary.GetMovies":
                    result = "{\"movies\":[]}";
                    break;
                case "VideoLibrary.GetTVShows":
                    result = "{\"tvshows\":[{\"tvshowid\":31,\"title\":\"Glasshouse\",\"lastplayed\":\"2026-12-19 20:00:00\"}]}";
                    break;
                case "VideoLibrary.GetRecentlyAddedMovies":
                    result = "{\"movies\":[{\"movieid\":20,\"title\":\"Paper Moon Hotel\",\"year\":2026,"
                            + "\"dateadded\":\"2026-12-21 22:00:00\",\"plot\":\"A night porter, a lost key and a wedding "
                            + "that nobody remembers booking.\",\"art\":{\"fanart\":\"image://paper-moon/\"}}]}";
                    break;
                case "VideoLibrary.GetRecentlyAddedEpisodes":
                    result = "{\"episodes\":[{\"episodeid\":10,\"title\":\"Thaw\",\"showtitle\":\"Glasshouse\","
                            + "\"season\":2,\"episode\":4,\"dateadded\":\"2026-12-22 06:30:00\","
                            + "\"art\":{\"tvshow.fanart\":\"image://glasshouse/\"}}]}";
                    break;
                case "Player.Open":
                    System.out.println("Kodi was asked to play " + ask.obj("params"));
                    result = "\"OK\"";
                    break;
                default:
                    return "{\"error\":{\"code\":-32601,\"message\":\"Method not found.\"}}";
            }
            return "{\"jsonrpc\":\"2.0\",\"id\":1,\"result\":" + result + "}";
        });
        s.on("GET /image/image://cold-kitchen/", x -> Tests.PICTURE + "cold-kitchen");
        s.on("GET /image/image://glasshouse/", x -> Tests.PICTURE + "glasshouse");
        s.on("GET /image/image://paper-moon/", x -> Tests.PICTURE + "paper-moon");
    }
}
