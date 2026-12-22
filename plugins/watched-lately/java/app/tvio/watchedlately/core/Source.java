package app.tvio.watchedlately.core;

import java.io.IOException;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;

/** One kind of service: how to read what the user has been watching there. */
public interface Source {
    /**
     * What the user is part way through, and what comes next, at most this many of each; and
     * if asked for, what was newly added to the library. Not being able to read that last one
     * isn't an error: the row is left empty.
     */
    Found read(Account a, int most, boolean latest) throws IOException;

    /** The headers that fetch one of this account's pictures. Only ever sent to its own server. */
    Map<String, String> pictureHeaders(Account a);

    /** What one account has. */
    final class Found {
        /** Part way through, newest first. */
        public final List<Title> lately = new ArrayList<>();
        /** Not started: the next episode of something being followed. */
        public final List<Title> next = new ArrayList<>();
        /** Newly added to the library, newest first; {@link Title#when} is when it was added. */
        public final List<Title> latest = new ArrayList<>();
    }

    /** Who we are, as each service likes to be told. */
    final class Client {
        public final String product;
        public final String version;
        /** The television's name, as the user would know it. */
        public final String device;
        /** Random, made once per installation; never anything from the device itself. */
        public final String deviceId;

        public Client(String product, String version, String device, String deviceId) {
            this.product = product;
            this.version = version;
            this.device = device.replaceAll("[\",=]", " ").trim();
            this.deviceId = deviceId;
        }
    }
}
