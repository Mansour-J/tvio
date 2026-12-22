package app.tvio.watchedlately.core;

import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.io.UnsupportedEncodingException;
import java.net.HttpURLConnection;
import java.net.URL;
import java.net.URLEncoder;
import java.nio.charset.StandardCharsets;
import java.util.LinkedHashMap;
import java.util.Map;

/**
 * Asks web servers things, with short waits and a cap on how much is read: a media server
 * that has gone to sleep shouldn't hold up a row for long.
 */
public final class Http {
    /** Nothing a media server says to us is bigger; pictures included. */
    public static final int MOST = 8 << 20;
    /** How long to wait for a server on the same network, or for one on the internet. */
    public static final int WAIT_MS = 6000;

    private Http() {}

    /** The server answered, but not with what was asked for. */
    public static final class Refused extends IOException {
        private static final long serialVersionUID = 1L;
        public final int code;

        Refused(int code, String url) {
            super("HTTP " + code + " from " + safe(url));
            this.code = code;
        }

        /** The server didn't accept who we said we were: sign in again. */
        public boolean signedOut() {
            return code == 401 || code == 403;
        }
    }

    /** One request. */
    public static final class Ask {
        final String method;
        final String url;
        final Map<String, String> headers = new LinkedHashMap<>();
        byte[] body;
        int wait = WAIT_MS;

        private Ask(String method, String url) {
            this.method = method;
            this.url = url;
        }

        public Ask header(String k, String v) {
            if (v != null) {
                headers.put(k, v);
            }
            return this;
        }

        public Ask headers(Map<String, String> all) {
            headers.putAll(all);
            return this;
        }

        public Ask json(Object body) {
            this.body = Json.write(body).getBytes(StandardCharsets.UTF_8);
            headers.put("Content-Type", "application/json");
            return this;
        }

        public Ask wait(int ms) {
            this.wait = ms;
            return this;
        }

        /** The answer's bytes; anything but a 2xx answer is an error. */
        public byte[] bytes() throws IOException {
            HttpURLConnection c = (HttpURLConnection) new URL(url).openConnection();
            try {
                c.setConnectTimeout(wait);
                c.setReadTimeout(wait);
                c.setInstanceFollowRedirects(false);
                c.setUseCaches(false);
                c.setRequestMethod(method);
                for (Map.Entry<String, String> h : headers.entrySet()) {
                    c.setRequestProperty(h.getKey(), h.getValue());
                }
                if (body != null) {
                    c.setDoOutput(true);
                    c.setFixedLengthStreamingMode(body.length);
                    try (OutputStream out = c.getOutputStream()) {
                        out.write(body);
                    }
                }
                int code = c.getResponseCode();
                if (code < 200 || code > 299) {
                    throw new Refused(code, url);
                }
                try (InputStream in = c.getInputStream()) {
                    return read(in, MOST);
                }
            } finally {
                c.disconnect();
            }
        }

        public String text() throws IOException {
            return new String(bytes(), StandardCharsets.UTF_8);
        }

        public Json.Obj object() throws IOException {
            return Json.object(parsed());
        }

        public Json.Arr array() throws IOException {
            return Json.array(parsed());
        }

        private String parsed() throws IOException {
            String t = text();
            try {
                Json.parse(t);
            } catch (Json.Bad e) {
                throw new IOException("not JSON from " + safe(url) + ": " + e.getMessage());
            }
            return t;
        }
    }

    public static Ask get(String url) {
        return new Ask("GET", url).header("Accept", "application/json");
    }

    public static Ask post(String url) {
        return new Ask("POST", url).header("Accept", "application/json");
    }

    public static byte[] read(InputStream in, int most) throws IOException {
        ByteArrayOutputStream out = new ByteArrayOutputStream(1 << 14);
        byte[] buffer = new byte[1 << 14];
        for (int n = in.read(buffer); n >= 0; n = in.read(buffer)) {
            out.write(buffer, 0, n);
            if (out.size() > most) {
                throw new IOException("answer larger than " + most + " bytes");
            }
        }
        return out.toByteArray();
    }

    /** For a query string. */
    public static String enc(String s) {
        try {
            return URLEncoder.encode(s, "UTF-8").replace("+", "%20");
        } catch (UnsupportedEncodingException e) {
            throw new IllegalStateException(e);
        }
    }

    /** An address without its query, which may hold a token, for messages and logs. */
    public static String safe(String url) {
        int q = url.indexOf('?');
        return q < 0 ? url : url.substring(0, q) + "?...";
    }

    /**
     * What someone typed as a server's address, made whole: a scheme, a port if the
     * service has a usual one, and no slash at the end. Null if it can't be an address.
     */
    public static String address(String typed, int port) {
        String a = typed == null ? "" : typed.trim();
        while (a.endsWith("/")) {
            a = a.substring(0, a.length() - 1);
        }
        if (a.isEmpty() || a.contains(" ")) {
            return null;
        }
        if (!a.startsWith("http://") && !a.startsWith("https://")) {
            a = "http://" + a;
        }
        try {
            URL u = new URL(a);
            if (u.getHost().isEmpty() || (u.getQuery() != null) || (u.getRef() != null)) {
                return null;
            }
            if (u.getPort() < 0 && port > 0 && u.getProtocol().equals("http")) {
                a = u.getProtocol() + "://" + hostPart(u.getHost()) + ":" + port + u.getPath();
            }
            return a;
        } catch (java.net.MalformedURLException e) {
            return null;
        }
    }

    private static String hostPart(String host) {
        return host.contains(":") && !host.startsWith("[") ? "[" + host + "]" : host;
    }

    /** Whether two addresses are on the same server: a token for one is not for the other. */
    public static boolean sameServer(String a, String b) {
        try {
            URL x = new URL(a);
            URL y = new URL(b);
            return x.getProtocol().equals(y.getProtocol()) && x.getHost().equalsIgnoreCase(y.getHost())
                    && port(x) == port(y);
        } catch (java.net.MalformedURLException e) {
            return false;
        }
    }

    private static int port(URL u) {
        return u.getPort() < 0 ? u.getDefaultPort() : u.getPort();
    }
}
