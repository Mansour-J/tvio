package app.tvio.watchedlately.core;

import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.nio.charset.StandardCharsets;
import java.security.SecureRandom;
import java.util.ArrayList;
import java.util.List;

/**
 * The connected accounts, kept in one file in the plugin's private storage, and a few
 * other things made once: an id for this installation, and a key that marks the plugin's
 * own links to titles. The user's one choice, whether to show the Latest row, goes in it too.
 */
public final class Accounts {
    private final File file;
    private final List<Account> list = new ArrayList<>();
    private String install = "";
    private String key = "";
    private boolean latest;

    public Accounts(File file) {
        this.file = file;
        load();
    }

    private synchronized void load() {
        list.clear();
        if (file.exists()) {
            try (InputStream in = new FileInputStream(file)) {
                Json.Obj all = Json.object(new String(Http.read(in, Http.MOST), StandardCharsets.UTF_8));
                for (Json.Obj o : all.arr("accounts").objs()) {
                    Account a = Account.load(o);
                    if (a != null) {
                        list.add(a);
                    }
                }
                install = all.str("install");
                key = all.str("key");
                latest = all.bool("latest");
            } catch (IOException | Json.Bad e) {
                // A file we can't read is as good as none: the user signs in again.
                list.clear();
            }
        }
        if (install.isEmpty() || key.isEmpty()) {
            install = random(16);
            key = random(32);
            save();
        }
    }

    /** A copy: each refresh works on its own, and saves what changed. */
    public synchronized List<Account> all() {
        List<Account> copy = new ArrayList<>();
        for (Account a : list) {
            copy.add(Account.load(a.save()));
        }
        return copy;
    }

    public synchronized Account find(String id) {
        for (Account a : list) {
            if (a.id.equals(id)) {
                return Account.load(a.save());
            }
        }
        return null;
    }

    /** Adds an account, or replaces the one with its id. */
    public synchronized void put(Account a) {
        for (int i = 0; i < list.size(); i++) {
            if (list.get(i).id.equals(a.id)) {
                list.set(i, a);
                save();
                return;
            }
        }
        list.add(a);
        save();
    }

    /** Remembers which address answered, without undoing a change made meanwhile. */
    public synchronized void addresses(Account seen) {
        for (Account a : list) {
            if (a.id.equals(seen.id) && a.token.equals(seen.token) && !a.server.equals(seen.server)) {
                a.server = seen.server;
                a.others = seen.others;
                save();
            }
        }
    }

    public synchronized void remove(String id) {
        for (int i = 0; i < list.size(); i++) {
            if (list.get(i).id.equals(id)) {
                list.remove(i);
                save();
                return;
            }
        }
    }

    /** A new account id, short and not in use. */
    public synchronized String newId(Account.Service s) {
        for (int n = 1;; n++) {
            String id = s.code + n;
            if (find(id) == null) {
                return id;
            }
        }
    }

    /** Random, made for this installation; identifies it to servers in place of anything real. */
    public synchronized String install() {
        return install;
    }

    /** Signs the plugin's own links, so its title opener can't be used by other apps. */
    public synchronized String key() {
        return key;
    }

    /** Whether to show what's newly added to each library. Off until the user switches it on. */
    public synchronized boolean latest() {
        return latest;
    }

    public synchronized void latest(boolean on) {
        if (latest != on) {
            latest = on;
            save();
        }
    }

    private void save() {
        Json.Arr accounts = new Json.Arr();
        for (Account a : list) {
            accounts.add(a.save());
        }
        Json.Obj all = new Json.Obj().put("accounts", accounts).put("install", install).put("key", key).put("latest", latest);
        File temp = new File(file.getPath() + ".new");
        try {
            File dir = file.getParentFile();
            if (dir != null && !dir.isDirectory() && !dir.mkdirs()) {
                throw new IOException("cannot make " + dir);
            }
            try (OutputStream out = new FileOutputStream(temp)) {
                out.write(Json.write(all).getBytes(StandardCharsets.UTF_8));
            }
            // Android replaces the old file in one step; Windows, where the tests run, won't.
            if (!temp.renameTo(file) && !(file.delete() && temp.renameTo(file))) {
                throw new IOException("cannot replace " + file);
            }
        } catch (IOException e) {
            throw new IllegalStateException("cannot save accounts", e);
        }
    }

    private static String random(int bytes) {
        byte[] b = new byte[bytes];
        new SecureRandom().nextBytes(b);
        StringBuilder s = new StringBuilder();
        for (byte x : b) {
            s.append(String.format("%02x", x & 0xff));
        }
        return s.toString();
    }
}
