package app.tvio.watchedlately.core;

import java.io.IOException;
import java.net.DatagramPacket;
import java.net.DatagramSocket;
import java.net.InetAddress;
import java.net.SocketTimeoutException;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.List;

/**
 * Finds Jellyfin and Emby servers on the home network, the way their own apps do: a
 * broadcast question on port 7359, which each server answers with its name and address.
 */
public final class Discover {
    public static final int PORT = 7359;

    private Discover() {}

    /** A server that answered. */
    public static final class Found {
        public final String name;
        public final String address;

        Found(String name, String address) {
            this.name = name;
            this.address = address;
        }
    }

    /** Asks, and listens for this long. Never throws: no answer is an empty list. */
    public static List<Found> find(Account.Service s, InetAddress to, int port, int listenMs) {
        String question = s == Account.Service.EMBY ? "who is EmbyServer?" : "who is JellyfinServer?";
        List<Found> out = new ArrayList<>();
        try (DatagramSocket socket = new DatagramSocket()) {
            socket.setBroadcast(true);
            socket.setSoTimeout(250);
            byte[] q = question.getBytes(StandardCharsets.UTF_8);
            socket.send(new DatagramPacket(q, q.length, to, port));
            long until = System.currentTimeMillis() + listenMs;
            byte[] buffer = new byte[4096];
            while (System.currentTimeMillis() < until) {
                DatagramPacket p = new DatagramPacket(buffer, buffer.length);
                try {
                    socket.receive(p);
                } catch (SocketTimeoutException e) {
                    continue;
                }
                Found f = parse(new String(p.getData(), 0, p.getLength(), StandardCharsets.UTF_8), s);
                if (f != null && !has(out, f.address)) {
                    out.add(f);
                }
            }
        } catch (IOException | RuntimeException e) {
            // No network, or broadcasts not allowed: the user types the address instead.
        }
        return out;
    }

    public static List<Found> find(Account.Service s) {
        try {
            return find(s, InetAddress.getByName("255.255.255.255"), PORT, 1500);
        } catch (IOException e) {
            return new ArrayList<>();
        }
    }

    static Found parse(String answer, Account.Service s) {
        try {
            Json.Obj o = Json.object(answer);
            String address = Http.address(o.str("Address"), 8096);
            return address == null ? null : new Found(o.str("Name").isEmpty() ? address : o.str("Name"), address);
        } catch (Json.Bad e) {
            return null;
        }
    }

    private static boolean has(List<Found> list, String address) {
        for (Found f : list) {
            if (f.address.equals(address)) {
                return true;
            }
        }
        return false;
    }
}
