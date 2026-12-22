package app.tvio.sample;

import android.app.Activity;
import android.os.Bundle;
import android.view.Gravity;
import android.widget.TextView;

/** Stands in for a player: a real plugin opens its own app's screen for the title. */
public final class Play extends Activity {
    static final String TITLE = "title";

    @Override
    protected void onCreate(Bundle saved) {
        super.onCreate(saved);
        String title = getIntent().getStringExtra(TITLE);
        TextView text = new TextView(this);
        text.setText(getString(R.string.playing, title == null ? "?" : title));
        text.setTextSize(28);
        text.setGravity(Gravity.CENTER);
        text.setTextColor(0xffffffff);
        text.setBackgroundColor(0xff121012);
        setContentView(text);
    }
}
