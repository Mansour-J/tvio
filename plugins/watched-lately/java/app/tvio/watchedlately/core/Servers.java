package app.tvio.watchedlately.core;

import java.io.IOException;
import java.io.InterruptedIOException;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.concurrent.CompletionService;
import java.util.concurrent.ExecutionException;
import java.util.concurrent.ExecutorCompletionService;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.Future;
import java.util.concurrent.TimeUnit;

/** A server can have several addresses; the one that last worked is tried first. */
final class Servers {
    /** How long an address has to itself before the next one is tried beside it. */
    static final long HEAD_START_MS = 2000;

    private Servers() {}

    /** Asks the server at one of its addresses. */
    interface Ask<T> {
        T at(String base) throws IOException;
    }

    /**
     * The first good answer from any of the account's addresses, which goes first next time.
     * They are tried in order, each with a head start on the next: some never answer at all,
     * such as those Docker gives a server for itself, and waiting them out one after another
     * would take longer than the rows have. An address that answers with something else may
     * have been given to another device since, so that isn't the end of it either.
     */
    static <T> T first(Account a, Ask<T> ask) throws IOException {
        List<String> all = addresses(a);
        if (all.isEmpty()) {
            throw new IOException("no address for " + a.name);
        }
        ExecutorService pool = Executors.newFixedThreadPool(all.size(), r -> {
            Thread t = new Thread(r, "address");
            t.setDaemon(true);
            return t;
        });
        CompletionService<T> answers = new ExecutorCompletionService<>(pool);
        Map<Future<T>, String> asked = new HashMap<>();
        IOException signedOut = null;
        IOException trouble = null;
        int next = 0;
        int waiting = 0;
        try {
            while (next < all.size() || waiting > 0) {
                if (next < all.size()) {
                    String base = all.get(next++);
                    asked.put(answers.submit(() -> ask.at(base)), base);
                    waiting++;
                }
                Future<T> f = next < all.size() ? answers.poll(HEAD_START_MS, TimeUnit.MILLISECONDS) : answers.take();
                if (f == null) {
                    continue;
                }
                waiting--;
                String base = asked.get(f);
                try {
                    T t = f.get();
                    reached(a, base);
                    return t;
                } catch (ExecutionException e) {
                    Throwable why = e.getCause();
                    IOException io = why instanceof IOException ? (IOException) why : new IOException(why);
                    if (Lately.signedOut(io)) {
                        signedOut = io;
                    }
                    // What the best address had to say is the most use to the user.
                    if (trouble == null || base.equals(all.get(0))) {
                        trouble = io;
                    }
                }
            }
        } catch (InterruptedException e) {
            Thread.currentThread().interrupt();
            throw new InterruptedIOException("interrupted");
        } finally {
            pool.shutdownNow();
        }
        throw signedOut != null ? signedOut : trouble;
    }

    static List<String> addresses(Account a) {
        List<String> all = new ArrayList<>();
        if (!a.server.isEmpty()) {
            all.add(a.server);
        }
        for (String o : a.others.strs()) {
            if (!all.contains(o)) {
                all.add(o);
            }
        }
        return all;
    }

    /** This address answered: try it first next time. */
    static void reached(Account a, String base) {
        if (base.equals(a.server)) {
            return;
        }
        List<String> all = addresses(a);
        all.remove(base);
        a.server = base;
        a.others = new Json.Arr();
        for (String o : all) {
            a.others.add(o);
        }
    }
}
