package app.tvio.watchedlately.core;

import java.nio.charset.StandardCharsets;
import java.security.GeneralSecurityException;
import java.security.MessageDigest;
import javax.crypto.Mac;
import javax.crypto.spec.SecretKeySpec;

/**
 * What a title's link carries: which account, and what to open. It is signed with a key
 * only this installation has, so another app can't use the plugin to make Kodi play
 * something, or open a server's app on a title of its choosing.
 */
public final class Links {
    private Links() {}

    public static String make(String account, Title.Open open) {
        Json.Obj o = new Json.Obj().put("account", account).put("open", open.what);
        return Json.write(o);
    }

    public static String sign(String key, String link) {
        try {
            Mac mac = Mac.getInstance("HmacSHA256");
            mac.init(new SecretKeySpec(key.getBytes(StandardCharsets.UTF_8), "HmacSHA256"));
            byte[] d = mac.doFinal(link.getBytes(StandardCharsets.UTF_8));
            StringBuilder s = new StringBuilder();
            for (byte b : d) {
                s.append(String.format("%02x", b & 0xff));
            }
            return s.toString();
        } catch (GeneralSecurityException e) {
            throw new IllegalStateException(e);
        }
    }

    /** The link's contents if the signature is ours; null otherwise. */
    public static Json.Obj check(String key, String link, String signature) {
        if (link == null || signature == null) {
            return null;
        }
        byte[] want = sign(key, link).getBytes(StandardCharsets.UTF_8);
        if (!MessageDigest.isEqual(want, signature.getBytes(StandardCharsets.UTF_8))) {
            return null;
        }
        try {
            return Json.object(link);
        } catch (Json.Bad e) {
            return null;
        }
    }
}
