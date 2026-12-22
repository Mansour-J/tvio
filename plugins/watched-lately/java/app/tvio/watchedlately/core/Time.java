package app.tvio.watchedlately.core;

import java.util.Calendar;
import java.util.TimeZone;

/** Dates as servers write them, read without java.time, which older televisions lack. */
public final class Time {
    private Time() {}

    /**
     * Milliseconds since 1970 for an ISO 8601 time such as "2024-05-01T20:15:07.1234567Z"
     * or "2024-05-01T20:15:07+02:00". 0 if it isn't one.
     */
    public static long iso(String s) {
        if (s == null || s.length() < 19 || s.charAt(4) != '-' || s.charAt(10) != 'T') {
            return 0;
        }
        try {
            int year = Integer.parseInt(s.substring(0, 4));
            int month = Integer.parseInt(s.substring(5, 7));
            int day = Integer.parseInt(s.substring(8, 10));
            int hour = Integer.parseInt(s.substring(11, 13));
            int minute = Integer.parseInt(s.substring(14, 16));
            int second = Integer.parseInt(s.substring(17, 19));
            int at = 19;
            long millis = 0;
            if (at < s.length() && s.charAt(at) == '.') {
                int start = ++at;
                while (at < s.length() && Character.isDigit(s.charAt(at))) {
                    at++;
                }
                String f = (s.substring(start, at) + "000").substring(0, 3);
                millis = Integer.parseInt(f);
            }
            long offset = 0;
            if (at < s.length()) {
                char z = s.charAt(at);
                if (z == '+' || z == '-') {
                    String o = s.substring(at + 1).replace(":", "");
                    int hh = Integer.parseInt(o.substring(0, 2));
                    int mm = o.length() >= 4 ? Integer.parseInt(o.substring(2, 4)) : 0;
                    offset = (z == '+' ? 1 : -1) * (hh * 60L + mm) * 60_000L;
                } else if (z != 'Z') {
                    return 0;
                }
            }
            long days = days(year, month, day);
            return ((days * 24 + hour) * 60 + minute) * 60_000L + second * 1000L + millis - offset;
        } catch (RuntimeException e) {
            return 0;
        }
    }

    /** Kodi's "2024-05-01 20:15:07", which is the time where Kodi is: taken to be here. */
    public static long local(String s, TimeZone zone) {
        if (s == null || s.length() < 19 || s.charAt(4) != '-' || s.charAt(10) != ' ') {
            return 0;
        }
        try {
            Calendar c = Calendar.getInstance(zone);
            c.clear();
            c.set(Integer.parseInt(s.substring(0, 4)), Integer.parseInt(s.substring(5, 7)) - 1,
                    Integer.parseInt(s.substring(8, 10)), Integer.parseInt(s.substring(11, 13)),
                    Integer.parseInt(s.substring(14, 16)), Integer.parseInt(s.substring(17, 19)));
            return c.getTimeInMillis();
        } catch (RuntimeException e) {
            return 0;
        }
    }

    /** Days from 1970-01-01 to a date, by Howard Hinnant's method. */
    static long days(int y, int m, int d) {
        y -= m <= 2 ? 1 : 0;
        // Math.floorDiv would do, but older Androids don't have it.
        long era = (y >= 0 ? y : y - 399) / 400;
        long yoe = y - era * 400;
        long doy = (153L * (m + (m > 2 ? -3 : 9)) + 2) / 5 + d - 1;
        long doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        return era * 146097 + doe - 719468;
    }

    /** "18 min left", "1 h 5 min left". */
    public static String left(long minutes) {
        if (minutes < 60) {
            return Math.max(1, minutes) + " min left";
        }
        long m = minutes % 60;
        return minutes / 60 + " h" + (m == 0 ? "" : " " + m + " min") + " left";
    }
}
