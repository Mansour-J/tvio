package app.tvio.watchedlately;

import android.app.Activity;
import android.content.Intent;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.graphics.Typeface;
import android.graphics.drawable.GradientDrawable;
import android.graphics.drawable.StateListDrawable;
import android.os.Bundle;
import android.text.InputType;
import android.util.TypedValue;
import android.view.Gravity;
import android.view.KeyEvent;
import android.view.View;
import android.view.inputmethod.EditorInfo;
import android.widget.Button;
import android.widget.EditText;
import android.widget.ImageView;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;
import android.widget.Toast;

import app.tvio.watchedlately.core.Account;
import app.tvio.watchedlately.core.Discover;
import app.tvio.watchedlately.core.Http;
import app.tvio.watchedlately.core.Json;
import app.tvio.watchedlately.core.Kodi;
import app.tvio.watchedlately.core.Lately;
import app.tvio.watchedlately.core.MediaBrowser;
import app.tvio.watchedlately.core.Plex;
import app.tvio.watchedlately.core.Stremio;

import java.io.IOException;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

/**
 * Connecting services, made for a remote: everything is a button or a short field, and the
 * services that can sign in by code do, so the user never types a password on the TV.
 */
public final class Setup extends Activity {
    private static final int WALL = 0xff121012;
    private static final int INK = 0xfff2eee8;
    private static final int QUIET = 0xffa8a29a;
    private static final int LAMP = 0xffffb454;
    /** How often to ask whether a code has been entered, and for how long. */
    private static final long POLL_MS = 2000;
    private static final long CODE_LIFE_MS = 14 * 60_000;

    private Store store;
    private LinearLayout column;
    private ScrollView scroll;
    private final ExecutorService work = Executors.newCachedThreadPool();
    /** Bumped on every new screen, so that waits for an old one stop. */
    private volatile int screen;
    private Runnable back;
    /** Each connected account's line on the first screen, kept up to date while it shows. */
    private final Map<String, TextView> states = new HashMap<>();
    private final Runnable read = () -> runOnUiThread(this::states);

    @Override
    protected void onCreate(Bundle saved) {
        super.onCreate(saved);
        store = Store.get(this);
        scroll = new ScrollView(this);
        scroll.setBackgroundColor(WALL);
        scroll.setFillViewport(true);
        column = new LinearLayout(this);
        column.setOrientation(LinearLayout.VERTICAL);
        column.setPadding(dp(64), dp(40), dp(64), dp(40));
        scroll.addView(column);
        setContentView(scroll);
        home();
    }

    /** Opened again, from Tvio or the list of apps: start from the first screen. */
    @Override
    protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        home();
    }

    @Override
    protected void onResume() {
        super.onResume();
        store.listen(read);
        store.refresh(false);
        states();
    }

    @Override
    protected void onPause() {
        store.unlisten(read);
        super.onPause();
    }

    @Override
    protected void onDestroy() {
        screen++;
        work.shutdownNow();
        super.onDestroy();
    }

    /** Back goes to the screen before, until the first; then it leaves. */
    @Override
    public boolean dispatchKeyEvent(KeyEvent e) {
        if (e.getKeyCode() == KeyEvent.KEYCODE_BACK && back != null) {
            if (e.getAction() == KeyEvent.ACTION_UP && !e.isCanceled()) {
                back.run();
            }
            return true;
        }
        return super.dispatchKeyEvent(e);
    }

    // ----- Screens ---------------------------------------------------------------------------

    private void home() {
        start(null);
        heading(getString(R.string.setup_title));
        text(getString(R.string.setup_intro), QUIET);
        List<Account> all = store.accounts.all();
        Json.Obj trouble = store.shown().obj("trouble");
        if (!all.isEmpty()) {
            sub(getString(R.string.connected));
            for (Account a : all) {
                states.put(a.id, text("", INK));
                LinearLayout line = row();
                if (trouble.has(a.id)) {
                    button(line, getString(R.string.sign_in_again), v -> connect(a.service));
                }
                button(line, getString(R.string.remove), v -> {
                    store.forget(a.id);
                    home();
                });
            }
            states();
        }
        sub(getString(R.string.latest_title));
        text(getString(R.string.latest_note), QUIET);
        Button latest = button(row(), latestLabel(), null);
        latest.setOnClickListener(v -> {
            store.latest(!store.accounts.latest());
            latest.setText(latestLabel());
            states();
        });
        sub(getString(all.isEmpty() ? R.string.connect_first : R.string.connect_more));
        LinearLayout line = row();
        for (Account.Service s : Account.Service.values()) {
            button(line, s.label, v -> connect(s));
        }
        text(getString(R.string.closed_note), QUIET);
        // The services, rather than Remove: one press too many shouldn't lose a sign-in.
        line.getChildAt(0).requestFocus();
    }

    private String latestLabel() {
        return getString(store.accounts.latest() ? R.string.latest_on : R.string.latest_off);
    }

    /** How each account did when last read: what it has, or what's wrong. */
    private void states() {
        Json.Obj shown = store.shown();
        Json.Obj trouble = shown.obj("trouble");
        List<String> read = shown.arr("read").strs();
        for (Account a : store.accounts.all()) {
            TextView t = states.get(a.id);
            if (t == null) {
                continue;
            }
            String state;
            if (trouble.has(a.id)) {
                state = trouble.str(a.id);
            } else if (!read.contains(a.id)) {
                state = getString(R.string.reading);
            } else {
                int lately = count(shown.arr("lately"), a.id);
                int next = count(shown.arr("next"), a.id);
                int latest = store.accounts.latest() ? count(shown.arr("latest"), a.id) : 0;
                if (lately + next + latest == 0) {
                    state = getString(R.string.nothing_yet);
                } else if (store.accounts.latest()) {
                    state = getString(R.string.counts_latest, lately, next, latest);
                } else {
                    state = getString(R.string.counts, lately, next);
                }
            }
            t.setText(getString(R.string.account_state, a.describe(), state));
            t.setTextColor(trouble.has(a.id) ? LAMP : INK);
        }
    }

    private static int count(Json.Arr items, String account) {
        int n = 0;
        for (Json.Obj i : items.objs()) {
            if (i.str("id").startsWith(account + "-")) {
                n++;
            }
        }
        return n;
    }

    private void connect(Account.Service s) {
        switch (s) {
            case PLEX:
                plex();
                break;
            case JELLYFIN:
            case EMBY:
                server(s);
                break;
            case KODI:
                kodi();
                break;
            case STREMIO:
                stremio();
                break;
        }
    }

    private void plex() {
        int me = start(this::home);
        heading("Plex");
        TextView status = text(getString(R.string.working), QUIET);
        Plex plex = (Plex) store.lately.source(Account.Service.PLEX);
        background(me, () -> {
            Plex.Pin pin = plex.pin();
            ui(me, () -> {
                status.setText(R.string.plex_steps);
                code(pin.code);
                qr(me, pin.qr);
                text(getString(R.string.waiting), QUIET);
            });
            String token = poll(me, () -> plex.token(pin));
            if (token == null) {
                return;
            }
            List<Plex.Server> servers = plex.servers(token);
            ui(me, () -> pickServer(servers));
        });
    }

    private void pickServer(List<Plex.Server> servers) {
        if (servers.size() == 1) {
            add(Plex.account(idFor(Account.Service.PLEX, "machine", servers.get(0).id), servers.get(0)));
            return;
        }
        start(this::home);
        heading("Plex");
        if (servers.isEmpty()) {
            text(getString(R.string.plex_none), INK);
            button(row(), getString(R.string.back), v -> home());
        } else {
            text(getString(R.string.plex_pick), INK);
            for (Plex.Server s : servers) {
                button(row(), s.name, v -> add(Plex.account(idFor(Account.Service.PLEX, "machine", s.id), s)));
            }
        }
        focusFirst();
    }

    /** Jellyfin or Emby: find the server, then sign in. */
    private void server(Account.Service s) {
        int me = start(this::home);
        heading(getString(R.string.server_title, s.label));
        text(getString(R.string.server_address), INK);
        EditText[] address = new EditText[1];
        Runnable next = () -> {
            String a = Http.address(address[0].getText().toString(), 8096);
            if (a == null) {
                address[0].setError(getString(R.string.server_hint));
            } else {
                signIn(s, a);
            }
        };
        address[0] = field(getString(R.string.server_hint), false, next);
        LinearLayout found = new LinearLayout(this);
        found.setOrientation(LinearLayout.VERTICAL);
        TextView looking = text(getString(R.string.looking), QUIET);
        column.addView(found);
        button(row(), getString(R.string.next), v -> next.run());
        focusFirst();
        background(me, () -> {
            List<Discover.Found> servers = Discover.find(s);
            ui(me, () -> {
                looking.setText(servers.isEmpty() ? getString(R.string.found_none) : getString(R.string.found_some));
                for (Discover.Found f : servers) {
                    button(found, f.name + " \u00b7 " + f.address, v -> signIn(s, f.address));
                }
            });
        });
    }

    private void signIn(Account.Service s, String server) {
        int me = start(() -> server(s));
        heading(getString(R.string.server_title, s.label));
        TextView status = text(getString(R.string.working), QUIET);
        MediaBrowser mb = (MediaBrowser) store.lately.source(s);
        background(me, () -> {
            MediaBrowser.About about = mb.about(server);
            boolean quick = s == Account.Service.JELLYFIN && mb.quickConnect(server);
            if (!quick) {
                ui(me, () -> password(s, server, about));
                return;
            }
            MediaBrowser.Quick q = mb.quick(server);
            ui(me, () -> {
                status.setText(getString(R.string.quick_steps, about.name));
                code(q.code);
                text(getString(R.string.waiting), QUIET);
                button(row(), getString(R.string.use_password), v -> password(s, server, about));
                focusFirst();
            });
            String id = idFor(s, "serverId", about.id);
            Account a = poll(me, () -> mb.quickDone(id, server, q));
            if (a != null) {
                ui(me, () -> add(a));
            }
        });
    }

    private void password(Account.Service s, String server, MediaBrowser.About about) {
        int me = start(() -> server(s));
        heading(about.name.isEmpty() ? s.label : about.name);
        EditText user = field(getString(R.string.user_name), false, null);
        EditText[] pass = new EditText[1];
        TextView[] status = new TextView[1];
        MediaBrowser mb = (MediaBrowser) store.lately.source(s);
        Runnable go = () -> {
            String u = user.getText().toString().trim();
            String p = pass[0].getText().toString();
            status[0].setText(R.string.working);
            background(me, () -> {
                Account a = mb.signIn(idFor(s, "serverId", about.id), server, u, p);
                ui(me, () -> add(a));
            }, status[0]);
        };
        pass[0] = field(getString(R.string.password), true, go);
        text(getString(R.string.password_note), QUIET);
        status[0] = text("", LAMP);
        button(row(), getString(R.string.sign_in), v -> go.run());
        focusFirst();
    }

    private void kodi() {
        int me = start(this::home);
        heading("Kodi");
        text(getString(R.string.kodi_steps), QUIET);
        EditText address = field(getString(R.string.kodi_hint), false, null);
        EditText user = field(getString(R.string.kodi_user), false, null);
        EditText[] pass = new EditText[1];
        TextView[] status = new TextView[1];
        Kodi kodi = (Kodi) store.lately.source(Account.Service.KODI);
        Runnable go = () -> {
            String a = Http.address(address.getText().toString(), Kodi.PORT);
            if (a == null) {
                address.setError(getString(R.string.kodi_hint));
                return;
            }
            String u = user.getText().toString().trim();
            String p = pass[0].getText().toString();
            status[0].setText(R.string.working);
            background(me, () -> {
                Account k = Kodi.account(idFor(Account.Service.KODI, null, a), a, u, p);
                kodi.check(k);
                ui(me, () -> add(k));
            }, status[0]);
        };
        pass[0] = field(getString(R.string.password), true, go);
        text(getString(R.string.kodi_note), QUIET);
        status[0] = text("", LAMP);
        button(row(), getString(R.string.next), v -> go.run());
        focusFirst();
    }

    private void stremio() {
        int me = start(this::home);
        heading("Stremio");
        TextView status = text(getString(R.string.working), QUIET);
        Stremio st = (Stremio) store.lately.source(Account.Service.STREMIO);
        background(me, () -> {
            Stremio.Code c = st.code();
            ui(me, () -> {
                status.setText(R.string.stremio_steps);
                code(c.page.replaceFirst("^https://", ""));
                qr(me, c.qr);
                text(getString(R.string.waiting), QUIET);
            });
            Account a = poll(me, () -> st.done(idFor(Account.Service.STREMIO, null, null), c));
            if (a != null) {
                ui(me, () -> add(a));
            }
        });
    }

    private void add(Account a) {
        store.accounts.put(a);
        store.changed();
        Toast.makeText(this, getString(R.string.added, a.describe()), Toast.LENGTH_LONG).show();
        home();
    }

    /**
     * The id for a new account, or the one it replaces: the same server signed in to again.
     * Kodi is matched on its address, Stremio is only ever one account.
     */
    private String idFor(Account.Service s, String key, String value) {
        for (Account a : store.accounts.all()) {
            if (a.service != s) {
                continue;
            }
            boolean same = s == Account.Service.STREMIO
                    || (key == null ? a.server.equals(value) : !value.isEmpty() && a.extra.str(key).equals(value));
            if (same) {
                return a.id;
            }
        }
        return store.accounts.newId(s);
    }

    // ----- Waiting ---------------------------------------------------------------------------

    interface Step {
        void run() throws IOException;
    }

    interface Check<T> {
        T get() throws IOException;
    }

    private void background(int me, Step step) {
        background(me, step, null);
    }

    /** Runs a step away from the screen. If it fails, says why, here or on a new screen. */
    private void background(int me, Step step, TextView status) {
        work.execute(() -> {
            try {
                step.run();
            } catch (IOException | RuntimeException e) {
                String why = Lately.signedOut(e) ? getString(R.string.refused) : Lately.words(e);
                ui(me, () -> {
                    if (status != null) {
                        status.setText(getString(R.string.failed, why));
                    } else {
                        // "Working..." gives way to what went wrong.
                        for (int i = 0; i < column.getChildCount(); i++) {
                            View v = column.getChildAt(i);
                            if (v instanceof TextView && !(v instanceof Button)
                                    && ((TextView) v).getText().toString().equals(getString(R.string.working))) {
                                v.setVisibility(View.GONE);
                            }
                        }
                        text(getString(R.string.failed, why), LAMP);
                        button(row(), getString(R.string.back), v -> back.run());
                        focusFirst();
                    }
                });
            }
        });
    }

    /** Asks until there's an answer, the code has run out, or the user has gone elsewhere. */
    private <T> T poll(int me, Check<T> check) throws IOException {
        long until = System.currentTimeMillis() + CODE_LIFE_MS;
        while (me == screen && System.currentTimeMillis() < until) {
            try {
                Thread.sleep(POLL_MS);
            } catch (InterruptedException e) {
                Thread.currentThread().interrupt();
                return null;
            }
            if (me != screen) {
                return null;
            }
            T t = check.get();
            if (t != null) {
                return t;
            }
        }
        if (me == screen) {
            ui(me, () -> {
                text(getString(R.string.expired), LAMP);
                button(row(), getString(R.string.back), v -> back.run());
                focusFirst();
            });
        }
        return null;
    }

    private void ui(int me, Runnable r) {
        runOnUiThread(() -> {
            if (me == screen && !isFinishing()) {
                r.run();
            }
        });
    }

    private void qr(int me, String url) {
        if (!url.startsWith("https://")) {
            return;
        }
        ImageView image = new ImageView(this);
        LinearLayout.LayoutParams p = new LinearLayout.LayoutParams(dp(180), dp(180));
        p.topMargin = dp(12);
        column.addView(image, p);
        work.execute(() -> {
            try {
                byte[] b = Http.get(url).header("Accept", "image/*").bytes();
                Bitmap bitmap = BitmapFactory.decodeByteArray(b, 0, b.length);
                ui(me, () -> image.setImageBitmap(bitmap));
            } catch (IOException e) {
                ui(me, () -> image.setVisibility(View.GONE));
            }
        });
    }

    // ----- Building screens ------------------------------------------------------------------

    private int start(Runnable back) {
        this.back = back;
        states.clear();
        column.removeAllViews();
        scroll.scrollTo(0, 0);
        return ++screen;
    }

    private void heading(String s) {
        TextView t = text(s, INK);
        t.setTextSize(TypedValue.COMPLEX_UNIT_SP, 30);
        t.setTypeface(Typeface.DEFAULT_BOLD);
    }

    private void sub(String s) {
        TextView t = text(s, INK);
        t.setTextSize(TypedValue.COMPLEX_UNIT_SP, 20);
        t.setTypeface(Typeface.DEFAULT_BOLD);
        ((LinearLayout.LayoutParams) t.getLayoutParams()).topMargin = dp(24);
    }

    private TextView text(String s, int color) {
        TextView t = new TextView(this);
        t.setText(s);
        t.setTextColor(color);
        t.setTextSize(TypedValue.COMPLEX_UNIT_SP, 16);
        t.setLineSpacing(0, 1.2f);
        LinearLayout.LayoutParams p = new LinearLayout.LayoutParams(-1, -2);
        p.topMargin = dp(10);
        column.addView(t, p);
        return t;
    }

    /** A code to enter elsewhere: large, and easy to read across a room. */
    private void code(String s) {
        TextView t = text(s, LAMP);
        t.setTextSize(TypedValue.COMPLEX_UNIT_SP, 44);
        t.setTypeface(Typeface.MONOSPACE, Typeface.BOLD);
        t.setLetterSpacing(0.12f);
    }

    private LinearLayout row() {
        LinearLayout r = new LinearLayout(this);
        r.setOrientation(LinearLayout.HORIZONTAL);
        LinearLayout.LayoutParams p = new LinearLayout.LayoutParams(-1, -2);
        p.topMargin = dp(10);
        column.addView(r, p);
        return r;
    }

    private Button button(LinearLayout to, String label, View.OnClickListener click) {
        Button b = new Button(this);
        b.setText(label);
        b.setAllCaps(false);
        b.setTextSize(TypedValue.COMPLEX_UNIT_SP, 16);
        b.setTextColor(INK);
        b.setBackground(look());
        b.setPadding(dp(20), dp(10), dp(20), dp(10));
        b.setOnClickListener(click);
        b.setOnFocusChangeListener((v, has) -> ((Button) v).setTextColor(has ? WALL : INK));
        LinearLayout.LayoutParams p = new LinearLayout.LayoutParams(-2, -2);
        p.rightMargin = dp(12);
        p.topMargin = dp(6);
        to.addView(b, p);
        return b;
    }

    /** Lit when focused, as Tvio's own lists are, so it's clear where the remote is. */
    private StateListDrawable look() {
        StateListDrawable s = new StateListDrawable();
        s.addState(new int[] {android.R.attr.state_focused}, shape(LAMP));
        s.addState(new int[] {android.R.attr.state_pressed}, shape(LAMP));
        s.addState(new int[0], shape(0xff2a2628));
        return s;
    }

    private GradientDrawable shape(int color) {
        GradientDrawable g = new GradientDrawable();
        g.setColor(color);
        g.setCornerRadius(dp(10));
        return g;
    }

    /** A field to type in. The last one on a screen says what happens when the keyboard is done. */
    private EditText field(String hint, boolean secret, Runnable done) {
        EditText e = new EditText(this);
        e.setHint(hint);
        e.setSingleLine(true);
        e.setTextColor(INK);
        e.setHintTextColor(QUIET);
        e.setTextSize(TypedValue.COMPLEX_UNIT_SP, 18);
        e.setInputType(secret ? InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_PASSWORD
                : InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_URI);
        // Password fields otherwise change to a typewriter face.
        e.setTypeface(Typeface.DEFAULT);
        e.setImeOptions(done == null ? EditorInfo.IME_ACTION_NEXT : EditorInfo.IME_ACTION_GO);
        if (done != null) {
            e.setOnEditorActionListener((v, action, ev) -> {
                done.run();
                return true;
            });
        }
        e.setGravity(Gravity.CENTER_VERTICAL);
        LinearLayout.LayoutParams p = new LinearLayout.LayoutParams(dp(520), -2);
        p.topMargin = dp(8);
        column.addView(e, p);
        return e;
    }

    private void focusFirst() {
        View v = first(column);
        if (v != null) {
            v.requestFocus();
        }
    }

    private static View first(View v) {
        if (v.isFocusable()) {
            return v;
        }
        if (v instanceof LinearLayout) {
            LinearLayout l = (LinearLayout) v;
            for (int i = 0; i < l.getChildCount(); i++) {
                View f = first(l.getChildAt(i));
                if (f != null) {
                    return f;
                }
            }
        }
        return null;
    }

    private int dp(int v) {
        return Math.round(v * getResources().getDisplayMetrics().density);
    }
}
