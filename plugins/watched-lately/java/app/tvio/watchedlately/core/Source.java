package app.tvio.watchedlately.core;

import java.io.IOException;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;

/** One kind of service: how to read what the user has been watching there. */
public interface Source {
    /** What the user is part way through, and what comes next, at most this many of each. */
    Found read(Account a, int most) throws IOException;

    /** The headers that fetch one of this account's pictures. Only ever sent to its own server. */
    Map<String, String> pictureHeaders(Account a);

    /** What one account has. */
    final class Found {
        /** Part way through, newest first. */
        public final List<Title> lately = new ArrayList<>();
        /** Not started: the next episode of something being followed. */
        public final List<Title> next = new ArrayList<>();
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
