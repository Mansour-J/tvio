package app.tvio.watchedlately.core;

import java.util.ArrayList;
import java.util.Collections;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;

/**
 * Just enough JSON for talking to media servers and keeping settings: objects come back as
 * {@link Obj} and arrays as {@link Arr}, so reading them needs no unchecked casts. Numbers
 * are kept as {@code Double} unless they are whole and fit a {@code Long}.
 */
public final class Json {
    private final String s;
    private int at;

    private Json(String s) {
        this.s = s;
    }

    /** Thrown for text that isn't JSON. */
    public static final class Bad extends RuntimeException {
        private static final long serialVersionUID = 1L;

        Bad(String why, int at) {
            super(why + " at character " + at);
        }
    }

    /** The value in this text: an Obj, Arr, String, Long, Double, Boolean, or null. */
    public static Object parse(String text) {
        Json j = new Json(text);
        j.space();
        Object v = j.value();
        j.space();
        if (j.at != text.length()) {
            throw new Bad("more after the value", j.at);
        }
        return v;
    }

    /** The object in this text, or an empty one if it holds something else. */
    public static Obj object(String text) {
        Object v = parse(text);
        return v instanceof Obj ? (Obj) v : new Obj();
    }

    /** The array in this text, or an empty one if it holds something else. */
    public static Arr array(String text) {
        Object v = parse(text);
        return v instanceof Arr ? (Arr) v : new Arr();
    }

    private void space() {
        while (at < s.length() && Character.isWhitespace(s.charAt(at))) {
            at++;
        }
    }

    private char next() {
        if (at >= s.length()) {
            throw new Bad("unexpected end", at);
        }
        return s.charAt(at++);
    }

    private void expect(String word) {
        if (!s.startsWith(word, at)) {
            throw new Bad("expected " + word, at);
        }
        at += word.length();
    }

    private Object value() {
        if (at >= s.length()) {
            throw new Bad("unexpected end", at);
        }
        char c = s.charAt(at);
        switch (c) {
            case '{':
                return object();
            case '[':
                return array();
            case '"':
                return string();
            case 't':
                expect("true");
                return Boolean.TRUE;
            case 'f':
                expect("false");
                return Boolean.FALSE;
            case 'n':
                expect("null");
                return null;
            default:
                return number();
        }
    }

    private Obj object() {
        Obj o = new Obj();
        at++;
        space();
        if (at < s.length() && s.charAt(at) == '}') {
            at++;
            return o;
        }
        while (true) {
            space();
            if (at >= s.length() || s.charAt(at) != '"') {
                throw new Bad("expected a name", at);
            }
            String k = string();
            space();
            if (next() != ':') {
                throw new Bad("expected :", at - 1);
            }
            space();
            o.put(k, value());
            space();
            char c = next();
            if (c == '}') {
                return o;
            }
            if (c != ',') {
                throw new Bad("expected , or }", at - 1);
            }
        }
    }

    private Arr array() {
        Arr a = new Arr();
        at++;
        space();
        if (at < s.length() && s.charAt(at) == ']') {
            at++;
            return a;
        }
        while (true) {
            space();
            a.add(value());
            space();
            char c = next();
            if (c == ']') {
                return a;
            }
            if (c != ',') {
                throw new Bad("expected , or ]", at - 1);
            }
        }
    }

    private String string() {
        at++;
        StringBuilder b = new StringBuilder();
        while (true) {
            char c = next();
            if (c == '"') {
                return b.toString();
            }
            if (c != '\\') {
                b.append(c);
                continue;
            }
            char e = next();
            switch (e) {
                case 'n':
                    b.append('\n');
                    break;
                case 't':
                    b.append('\t');
                    break;
                case 'r':
                    b.append('\r');
                    break;
                case 'b':
                    b.append('\b');
                    break;
                case 'f':
                    b.append('\f');
                    break;
                case 'u':
                    if (at + 4 > s.length()) {
                        throw new Bad("short \\u escape", at);
                    }
                    try {
                        b.append((char) Integer.parseInt(s.substring(at, at + 4), 16));
                    } catch (NumberFormatException x) {
                        throw new Bad("bad \\u escape", at);
                    }
                    at += 4;
                    break;
                default:
                    b.append(e);
            }
        }
    }

    private Object number() {
        int start = at;
        while (at < s.length() && "+-0123456789.eE".indexOf(s.charAt(at)) >= 0) {
            at++;
        }
        String n = s.substring(start, at);
        if (n.isEmpty()) {
            throw new Bad("unexpected character", at);
        }
        try {
            if (n.indexOf('.') < 0 && n.indexOf('e') < 0 && n.indexOf('E') < 0) {
                return Long.parseLong(n);
            }
            return Double.parseDouble(n);
        } catch (NumberFormatException x) {
            try {
                return Double.parseDouble(n);
            } catch (NumberFormatException y) {
                throw new Bad("bad number", start);
            }
        }
    }

    /** The value as JSON text. */
    public static String write(Object v) {
        StringBuilder b = new StringBuilder();
        write(b, v);
        return b.toString();
    }

    private static void write(StringBuilder b, Object v) {
        if (v == null) {
            b.append("null");
        } else if (v instanceof Obj) {
            b.append('{');
            boolean first = true;
            for (Map.Entry<String, Object> e : ((Obj) v).entries()) {
                if (!first) {
                    b.append(',');
                }
                first = false;
                quote(b, e.getKey());
                b.append(':');
                write(b, e.getValue());
            }
            b.append('}');
        } else if (v instanceof Arr) {
            b.append('[');
            Arr a = (Arr) v;
            for (int i = 0; i < a.size(); i++) {
                if (i > 0) {
                    b.append(',');
                }
                write(b, a.get(i));
            }
            b.append(']');
        } else if (v instanceof String) {
            quote(b, (String) v);
        } else if (v instanceof Double || v instanceof Float) {
            double d = ((Number) v).doubleValue();
            b.append(Double.isNaN(d) || Double.isInfinite(d) ? "null" : String.valueOf(d));
        } else if (v instanceof Number || v instanceof Boolean) {
            b.append(v);
        } else {
            quote(b, v.toString());
        }
    }

    private static void quote(StringBuilder b, String s) {
        b.append('"');
        for (int i = 0; i < s.length(); i++) {
            char c = s.charAt(i);
            switch (c) {
                case '"':
                    b.append("\\\"");
                    break;
                case '\\':
                    b.append("\\\\");
                    break;
                case '\n':
                    b.append("\\n");
                    break;
                case '\r':
                    b.append("\\r");
                    break;
                case '\t':
                    b.append("\\t");
                    break;
                default:
                    if (c < 0x20) {
                        b.append(String.format("\\u%04x", (int) c));
                    } else {
                        b.append(c);
                    }
            }
        }
        b.append('"');
    }

    /** A JSON object. Reading a missing or mistyped value gives the fallback, never an error. */
    public static final class Obj {
        private final Map<String, Object> m = new LinkedHashMap<>();

        public Obj put(String k, Object v) {
            m.put(k, v);
            return this;
        }

        public boolean has(String k) {
            return m.containsKey(k) && m.get(k) != null;
        }

        public Object get(String k) {
            return m.get(k);
        }

        public Iterable<Map.Entry<String, Object>> entries() {
            return Collections.unmodifiableMap(m).entrySet();
        }

        public List<String> keys() {
            return new ArrayList<>(m.keySet());
        }

        public String str(String k) {
            Object v = m.get(k);
            if (v instanceof String) {
                return (String) v;
            }
            if (v instanceof Long || v instanceof Boolean) {
                return v.toString();
            }
            return "";
        }

        public long num(String k, long fallback) {
            Object v = m.get(k);
            if (v instanceof Number) {
                return ((Number) v).longValue();
            }
            if (v instanceof String) {
                try {
                    return Long.parseLong((String) v);
                } catch (NumberFormatException e) {
                    return fallback;
                }
            }
            return fallback;
        }

        public double dbl(String k, double fallback) {
            Object v = m.get(k);
            return v instanceof Number ? ((Number) v).doubleValue() : fallback;
        }

        public boolean bool(String k) {
            Object v = m.get(k);
            return v instanceof Boolean && (Boolean) v;
        }

        /** The object under this name, or an empty one. */
        public Obj obj(String k) {
            Object v = m.get(k);
            return v instanceof Obj ? (Obj) v : new Obj();
        }

        /** The array under this name, or an empty one. */
        public Arr arr(String k) {
            Object v = m.get(k);
            return v instanceof Arr ? (Arr) v : new Arr();
        }

        @Override
        public String toString() {
            return write(this);
        }
    }

    /** A JSON array. */
    public static final class Arr {
        private final List<Object> l = new ArrayList<>();

        public Arr add(Object v) {
            l.add(v);
            return this;
        }

        public int size() {
            return l.size();
        }

        public Object get(int i) {
            return l.get(i);
        }

        /** The objects in it, skipping anything else. */
        public List<Obj> objs() {
            List<Obj> out = new ArrayList<>();
            for (Object v : l) {
                if (v instanceof Obj) {
                    out.add((Obj) v);
                }
            }
            return out;
        }

        /** The strings in it, skipping anything else. */
        public List<String> strs() {
            List<String> out = new ArrayList<>();
            for (Object v : l) {
                if (v instanceof String) {
                    out.add((String) v);
                }
            }
            return out;
        }

        public static Arr of(Object... vs) {
            Arr a = new Arr();
            for (Object v : vs) {
                a.add(v);
            }
            return a;
        }

        @Override
        public String toString() {
            return write(this);
        }
    }
}
