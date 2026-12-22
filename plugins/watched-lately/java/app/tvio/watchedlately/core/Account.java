package app.tvio.watchedlately.core;

/**
 * A service the user has connected: where it is and what lets us in. Kept only in the
 * plugin's own private storage.
 */
public final class Account {
    public enum Service {
        PLEX("plex", "Plex"),
        JELLYFIN("jellyfin", "Jellyfin"),
        EMBY("emby", "Emby"),
        KODI("kodi", "Kodi"),
        STREMIO("stremio", "Stremio");

        public final String code;
        public final String label;

        Service(String code, String label) {
            this.code = code;
            this.label = label;
        }

        public static Service of(String code) {
            for (Service s : values()) {
                if (s.code.equals(code)) {
                    return s;
                }
            }
            return null;
        }
    }

    /** Short and stable: names the account in title ids. */
    public final String id;
    public final Service service;
    /** What the user would call it: a server's name, or the service's. */
    public String name = "";
    /** The server's address, without a slash at the end; empty for services on the web. */
    public String server = "";
    /** Other addresses for the same server, tried in turn when the first doesn't answer. */
    public Json.Arr others = new Json.Arr();
    public String token = "";
    /** The user on the server, for services that have several. */
    public String user = "";
    /** Anything else a service needs: Plex's server id, Kodi's password. */
    public Json.Obj extra = new Json.Obj();

    public Account(String id, Service service) {
        this.id = id;
        this.service = service;
    }

    public Json.Obj save() {
        return new Json.Obj().put("id", id).put("service", service.code).put("name", name).put("server", server)
                .put("others", others).put("token", token).put("user", user).put("extra", extra);
    }

    public static Account load(Json.Obj o) {
        Service s = Service.of(o.str("service"));
        if (s == null || o.str("id").isEmpty()) {
            return null;
        }
        Account a = new Account(o.str("id"), s);
        a.name = o.str("name");
        a.server = o.str("server");
        a.others = o.arr("others");
        a.token = o.str("token");
        a.user = o.str("user");
        a.extra = o.obj("extra");
        return a;
    }

    /** Whether an address is on one of this account's servers, so may be sent its sign-in. */
    public boolean owns(String url) {
        for (String base : Servers.addresses(this)) {
            if (Http.sameServer(base, url)) {
                return true;
            }
        }
        return false;
    }

    /** What the setup screen shows for it. */
    public String describe() {
        return name.isEmpty() || name.equals(service.label) ? service.label : service.label + ": " + name;
    }
}
