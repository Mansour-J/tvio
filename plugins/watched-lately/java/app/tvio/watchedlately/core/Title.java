package app.tvio.watchedlately.core;

/** Something watched, or to watch next, on one of the user's services. */
public final class Title {
    /** The account it comes from. */
    public final Account account;
    /** The service's own name for it; unique within the account. */
    public final String key;
    /** The film, or the series an episode belongs to. */
    public String name = "";
    /** For an episode, which one: "S2 E5". Empty for a film. */
    public String episode = "";
    /** The episode's own name, if it has one. */
    public String episodeName = "";
    public int year;
    /** How far through, from 0 to 1, or a negative number for not started. */
    public double progress = -1;
    /** Minutes still to watch, or a negative number if that isn't known. */
    public long minutesLeft = -1;
    /**
     * When it was last watched, in milliseconds since 1970; 0 if never or not known. For
     * something in the Latest row, when it was added to the library.
     */
    public long when;
    public String summary = "";
    /** A wide picture for it, on the account's server or the web; empty for none. */
    public String picture = "";
    /** What the service's app needs to open it; see {@link Open}. */
    public final Open open;

    public Title(Account account, String key, Open open) {
        this.account = account;
        this.key = key;
        this.open = open;
    }

    public boolean started() {
        return progress > 0;
    }

    /** One line under the title: which episode, how long is left, and where. */
    public String detail() {
        StringBuilder b = new StringBuilder();
        if (!episode.isEmpty()) {
            b.append(episode);
        } else if (year > 0) {
            b.append(year);
        }
        if (started() && minutesLeft > 0) {
            sep(b).append(Time.left(minutesLeft));
        }
        sep(b).append(account.service.label);
        return b.toString();
    }

    /** A few sentences about it; for an episode, its name first. */
    public String about() {
        if (episodeName.isEmpty() || summary.startsWith(episodeName)) {
            return summary;
        }
        return summary.isEmpty() ? episodeName : episodeName + ": " + summary;
    }

    /** Unique among everything shown, whatever service it is from. */
    public String id() {
        return account.id + "-" + key.replaceAll("[^A-Za-z0-9._-]", "_");
    }

    private static StringBuilder sep(StringBuilder b) {
        return b.length() == 0 ? b : b.append(" \u00b7 ");
    }

    /** Which app opens a title, and what it needs to know. Only plain values: no addresses. */
    public static final class Open {
        public final Json.Obj what;

        public Open(Json.Obj what) {
            this.what = what;
        }

        public static Open of(String... pairs) {
            Json.Obj o = new Json.Obj();
            for (int i = 0; i + 1 < pairs.length; i += 2) {
                o.put(pairs[i], pairs[i + 1]);
            }
            return new Open(o);
        }
    }
}
