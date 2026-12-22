package app.tvio.watchedlately.core;

import java.util.ArrayList;
import java.util.List;

/** A server can have several addresses; the one that last worked is tried first. */
final class Servers {
    private Servers() {}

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
