package app.tvio.watchedlately.core;

import java.io.IOException;
import java.util.ArrayList;
import java.util.Collections;
import java.util.HashSet;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.TimeZone;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.Future;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.TimeoutException;

/**
 * Reads every connected account at once and puts what they have into rows: part way
 * through, up next, and if the user wants it, what's newly added.
 */
public final class Lately {
    /** Each row's length; Tvio takes up to 40. */
    public static final int MOST = 20;
    /** However slow a server, the rows are ready by then with what the others had. */
    static final long PATIENCE_MS = 15_000;

    /** Where each service's web parts are. Only tests change them. */
    public static final class Places {
        public String plex = "https://plex.tv";
        public String stremioLink = "https://link.stremio.com";
        public String stremioApi = "https://api.strem.io";
        public String stremioPictures = "https://images.metahub.space";
    }

    private final Map<Account.Service, Source> sources = new LinkedHashMap<>();

    public Lately(Source.Client client, Places at, TimeZone zone) {
        sources.put(Account.Service.PLEX, new Plex(client, at.plex));
        sources.put(Account.Service.JELLYFIN, new MediaBrowser(Account.Service.JELLYFIN, client));
        sources.put(Account.Service.EMBY, new MediaBrowser(Account.Service.EMBY, client));
        sources.put(Account.Service.KODI, new Kodi(zone));
        sources.put(Account.Service.STREMIO, new Stremio(at.stremioLink, at.stremioApi, at.stremioPictures));
    }

    public Source source(Account.Service s) {
        return sources.get(s);
    }

    /** The rows, and how each account fared. */
    public static final class Rows {
        public final List<Title> lately = new ArrayList<>();
        public final List<Title> next = new ArrayList<>();
        /** Empty unless asked for. */
        public final List<Title> latest = new ArrayList<>();
        /** Accounts that couldn't be read, and why, in the user's words. */
        public final Map<String, String> trouble = new LinkedHashMap<>();
        /** Accounts that need signing in again. */
        public final Set<String> signedOut = new HashSet<>();
    }

    public Rows read(List<Account> accounts) {
        return read(accounts, false);
    }

    /** Every account's rows; Latest as well if {@code latest}. */
    public Rows read(List<Account> accounts, boolean latest) {
        Rows rows = new Rows();
        if (accounts.isEmpty()) {
            return rows;
        }
        ExecutorService pool = Executors.newFixedThreadPool(Math.min(accounts.size(), 6));
        List<Future<Source.Found>> asked = new ArrayList<>();
        for (Account a : accounts) {
            Source s = sources.get(a.service);
            asked.add(pool.submit(() -> s.read(a, MOST, latest)));
        }
        pool.shutdown();
        long until = System.currentTimeMillis() + PATIENCE_MS;
        List<Title> next = new ArrayList<>();
        List<Title> added = new ArrayList<>();
        for (int i = 0; i < accounts.size(); i++) {
            Account a = accounts.get(i);
            try {
                long left = Math.max(1, until - System.currentTimeMillis());
                Source.Found f = asked.get(i).get(left, TimeUnit.MILLISECONDS);
                rows.lately.addAll(f.lately);
                next.addAll(f.next);
                added.addAll(f.latest);
            } catch (TimeoutException e) {
                asked.get(i).cancel(true);
                rows.trouble.put(a.id, "took too long to answer");
            } catch (InterruptedException e) {
                Thread.currentThread().interrupt();
                break;
            } catch (java.util.concurrent.ExecutionException e) {
                Throwable why = e.getCause();
                if (signedOut(why)) {
                    rows.signedOut.add(a.id);
                    rows.trouble.put(a.id, "needs signing in again");
                } else {
                    rows.trouble.put(a.id, words(why));
                }
            }
        }
        pool.shutdownNow();

        Collections.sort(rows.lately, (x, y) -> Long.compare(y.when, x.when));
        trim(rows.lately);
        // Up next: newest first as well, leaving out series already in the first row.
        Set<String> seen = new HashSet<>();
        for (Title t : rows.lately) {
            seen.add(t.account.id + "\n" + t.name);
        }
        Collections.sort(next, (x, y) -> Long.compare(y.when, x.when));
        for (Title t : next) {
            if (seen.add(t.account.id + "\n" + t.name)) {
                rows.next.add(t);
            }
        }
        trim(rows.next);
        // Latest: newest first, leaving out what is already in the other two rows.
        Set<String> shown = new HashSet<>();
        for (Title t : rows.lately) {
            shown.add(t.id());
        }
        for (Title t : rows.next) {
            shown.add(t.id());
        }
        Collections.sort(added, (x, y) -> Long.compare(y.when, x.when));
        for (Title t : added) {
            if (shown.add(t.id())) {
                rows.latest.add(t);
            }
        }
        trim(rows.latest);
        return rows;
    }

    /**
     * Keeps a server's own order, newest first, where its dates disagree with it: a title
     * with no date, or dated after the title before it, takes that title's date.
     */
    static void inOrder(List<Title> titles) {
        long before = 0;
        for (Title t : titles) {
            if (before > 0 && (t.when <= 0 || t.when > before)) {
                t.when = before;
            }
            before = t.when;
        }
    }

    private static void trim(List<Title> list) {
        while (list.size() > MOST) {
            list.remove(list.size() - 1);
        }
    }

    public static boolean signedOut(Throwable why) {
        return why instanceof Http.Refused && ((Http.Refused) why).signedOut() || why instanceof Stremio.SignedOut;
    }

    /** What went wrong, as the setup screen says it. */
    public static String words(Throwable why) {
        if (why instanceof java.net.UnknownHostException) {
            return "couldn't find the server";
        }
        if (why instanceof java.net.ConnectException || why instanceof java.net.NoRouteToHostException) {
            return "the server isn't answering";
        }
        if (why instanceof java.net.SocketTimeoutException) {
            return "the server took too long to answer";
        }
        if (why instanceof javax.net.ssl.SSLException) {
            return "the server's secure connection didn't check out";
        }
        if (why instanceof IOException && why.getMessage() != null) {
            return why.getMessage();
        }
        return "something went wrong (" + why.getClass().getSimpleName() + ")";
    }
}
