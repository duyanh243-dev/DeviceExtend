package com.duyanh243.deviceextend;

import android.app.Activity;
import android.content.ActivityNotFoundException;
import android.content.BroadcastReceiver;
import android.content.Intent;
import android.content.res.Configuration;
import android.net.Uri;
import android.os.Bundle;
import android.view.View;
import android.widget.TextView;

public class AboutActivity extends Activity {
    private static final int TAPS_FOR_DEV_MODE = 5;
    private static final String CHANGELOG =
            "Build 2 - H.264 video (MediaCodec) with MJPEG fallback, system audio, auto-resolution sync, "
                    + "server auto-discovery, multi-touch and touchpad mouse modes, auto-rotate sync (Beta), About page and developer mode\n"
                    + "Build 1 - MJPEG stream, mouse, keyboard, Root input, Diverse mouse movements";

    private ThemeManager.Palette palette;
    private BroadcastReceiver powerSaveWatcher;
    private TextView version;
    private View normal;
    private TextView changelog;
    private int taps;
    private RotationFadeController rotationFade;

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        palette = ThemeManager.applyActivityTheme(this);
        super.onCreate(savedInstanceState);
        setContentView(R.layout.activity_about);
        powerSaveWatcher = ThemeManager.registerPowerSaveWatcher(this, palette.isDark);

        version = findViewById(R.id.about_version);
        normal = findViewById(R.id.about_normal);
        changelog = findViewById(R.id.about_changelog);
        changelog.setText(getString(R.string.about_changelog_title) + "\n\n" + CHANGELOG);

        applyPalette();

        version.setOnClickListener(v -> onVersionTapped());
        findViewById(R.id.about_github_link).setOnClickListener(v -> {
            try {
                startActivity(new Intent(Intent.ACTION_VIEW, Uri.parse(getString(R.string.about_github_url))));
            } catch (ActivityNotFoundException ignored) {
            }
        });

        taps = AppSettings.isDevMode(this) ? TAPS_FOR_DEV_MODE : 0;
        refreshMode();
        rotationFade = new RotationFadeController(this, RotationFadeController.Mode.SYSTEM_FOLLOW);
    }

    private void applyPalette() {
        float d = getResources().getDisplayMetrics().density;
        findViewById(R.id.about_root).setBackgroundColor(palette.background);
        ((TextView) findViewById(R.id.about_title)).setTextColor(palette.onSurface);
        version.setBackground(ThemeManager.badgeBg(palette, d));
        version.setTextColor(palette.onSurfaceVariant);

        findViewById(R.id.about_body_card).setBackground(ThemeManager.cardBg(palette, d));
        ((TextView) findViewById(R.id.about_body_text)).setTextColor(palette.onSurfaceVariant);
        findViewById(R.id.about_links_card).setBackground(ThemeManager.cardBg(palette, d));
        findViewById(R.id.about_links_divider).setBackgroundColor(palette.divider);
        ((TextView) findViewById(R.id.about_github_label)).setTextColor(palette.onSurfaceVariant);
        ((TextView) findViewById(R.id.about_donate_label)).setTextColor(palette.onSurfaceVariant);

        TextView githubLink = findViewById(R.id.about_github_link);
        githubLink.setTextColor(palette.primary);
        githubLink.setBackground(ThemeManager.linkRipple(palette, d));
        ((TextView) findViewById(R.id.about_donate_value)).setTextColor(palette.primary);

        changelog.setBackground(ThemeManager.cardBg(palette, d));
        changelog.setTextColor(palette.onSurfaceVariant);
    }

    private void refreshMode() {
        boolean dev = AppSettings.isDevMode(this);
        version.setText(dev ? "Build " + BuildConfig.VERSION_CODE + " (v" + BuildConfig.VERSION_NAME + ")"
                : "v" + BuildConfig.VERSION_NAME);
        normal.setVisibility(dev ? View.GONE : View.VISIBLE);
        changelog.setVisibility(dev ? View.VISIBLE : View.GONE);
    }

    private void onVersionTapped() {
        taps++;
        if (taps < TAPS_FOR_DEV_MODE) return;
        if (!AppSettings.isDevMode(this)) {
            AppSettings.setDevMode(this, true);
            Toaster.show(this, R.string.dev_mode_on, 3000);
            refreshMode();
        } else if (taps > TAPS_FOR_DEV_MODE) {
            Toaster.show(this, R.string.dev_mode_already, 3000);
        }
    }

    @Override
    protected void onResume() {
        super.onResume();
        if (ThemeManager.isDarkMode(this) != palette.isDark) {
            recreate();
            return;
        }
        refreshMode();
        if (rotationFade != null) rotationFade.onResume();
    }

    @Override
    protected void onPause() {
        if (rotationFade != null) rotationFade.onPause();
        super.onPause();
    }

    @Override
    public void onConfigurationChanged(Configuration newConfig) {
        super.onConfigurationChanged(newConfig);
        if (rotationFade != null) rotationFade.onConfigurationChanged(newConfig);
    }

    @Override
    protected void onDestroy() {
        if (rotationFade != null) rotationFade.onDestroy();
        ThemeManager.unregisterPowerSaveWatcher(this, powerSaveWatcher);
        super.onDestroy();
    }
}
