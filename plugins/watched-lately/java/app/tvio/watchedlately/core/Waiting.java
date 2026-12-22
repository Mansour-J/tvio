package app.tvio.watchedlately.core;

import java.io.IOException;

/** Asks a service whether the user has entered a code yet, until they have. */
public final class Waiting {
    /** This many failures in a row, and there's no use going on. */
    static final int FAILURES = 5;

    private Waiting() {}

    /** One question; null means not yet. */
    public interface Check<T> {
        T get() throws IOException;
    }

    /** Whether the user is still on the screen with the code. */
    public interface Wanted {
        boolean still();
    }

    /**
     * The answer, or null if the code ran out or the user went elsewhere. A moment without
     * network doesn't lose the code they are typing; a service that says no does end it.
     */
    public static <T> T until(Wanted wanted, long every, long life, Check<T> check) throws IOException {
        long start = System.nanoTime();
        int failures = 0;
        while (wanted.still() && (System.nanoTime() - start) / 1_000_000 < life) {
            try {
                Thread.sleep(every);
            } catch (InterruptedException e) {
                Thread.currentThread().interrupt();
                return null;
            }
            if (!wanted.still()) {
                return null;
            }
            try {
                T t = check.get();
                if (t != null) {
                    return t;
                }
                failures = 0;
            } catch (IOException e) {
                if (Lately.signedOut(e) || saidNo(e) || ++failures >= FAILURES) {
                    throw e;
                }
            }
        }
        return null;
    }

    /** An answer that won't change by asking again, unlike "too busy" or a server's own trouble. */
    private static boolean saidNo(IOException e) {
        int code = e instanceof Http.Refused ? ((Http.Refused) e).code : 0;
        return code >= 400 && code < 500 && code != 408 && code != 429;
    }
}
