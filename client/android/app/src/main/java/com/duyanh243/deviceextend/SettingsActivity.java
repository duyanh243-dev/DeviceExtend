package com.duyanh243.deviceextend;

import android.app.Activity;
import android.app.AlertDialog;
import android.content.BroadcastReceiver;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.content.res.Configuration;
import android.os.Build;
import android.os.Bundle;
import android.view.Gravity;
import android.view.Menu;
import android.view.View;
import android.widget.ImageButton;
import android.widget.ImageView;
import android.widget.PopupMenu;
import android.widget.TextView;

public class SettingsActivity extends Activity {
    private ThemeManager.Palette palette;
    private BroadcastReceiver powerSaveWatcher;
    private TextView decoderValue, interactiveValue, themeValue;
    private View rowDev, dividerDev;
    private RotationFadeController rotationFade;

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        palette = ThemeManager.applyActivityTheme(this);
        super.onCreate(savedInstanceState);
        setContentView(R.layout.activity_settings);
        powerSaveWatcher = ThemeManager.registerPowerSaveWatcher(this, palette.isDark);

        findViewById(R.id.back_button).setOnClickListener(v -> finish());

        applyPalette();

        setupDecoder();
        setupInteractive();
        setupSwitch(R.id.row_audio, R.id.audio_switch, AppSettings.isAudio(this), on -> AppSettings.setAudio(this, on));
        setupSwitch(R.id.row_auto_res, R.id.auto_res_switch, AppSettings.isAutoRes(this), on -> AppSettings.setAutoRes(this, on));
        setupSwitch(R.id.row_auto_rotate, R.id.auto_rotate_switch, AppSettings.isAutoRotate(this), on -> AppSettings.setAutoRotate(this, on));
        setupHideMouseSwitch();

        setupTheme();

        rowDev = findViewById(R.id.row_dev);
        dividerDev = findViewById(R.id.divider_dev);
        rowDev.setOnClickListener(v -> startActivity(new Intent(this, DeveloperSettingsActivity.class)));
        findViewById(R.id.row_about).setOnClickListener(v -> startActivity(new Intent(this, AboutActivity.class)));
        rotationFade = new RotationFadeController(this, RotationFadeController.Mode.SYSTEM_FOLLOW);
    }

    private void applyPalette() {
        float d = getResources().getDisplayMetrics().density;
        findViewById(R.id.settings_root).setBackgroundColor(palette.background);
        ((TextView) findViewById(R.id.settings_title)).setTextColor(palette.onSurface);

        ImageButton back = findViewById(R.id.back_button);
        back.setBackground(ThemeManager.circleButtonBg(palette));
        ThemeManager.tintIcon(back, palette.onSurface);

        findViewById(R.id.settings_card_1).setBackground(ThemeManager.cardBg(palette, d));
        findViewById(R.id.settings_card_2).setBackground(ThemeManager.cardBg(palette, d));
        findViewById(R.id.settings_card_3).setBackground(ThemeManager.cardBg(palette, d));

        int[] labels = {
                R.id.label_decoder, R.id.label_interactive, R.id.label_audio,
                R.id.label_auto_res, R.id.label_auto_rotate, R.id.label_hide_mouse,
                R.id.label_theme, R.id.label_dev, R.id.label_about
        };
        for (int id : labels) {
            ((TextView) findViewById(id)).setTextColor(palette.onSurface);
        }

        int[] dividers = {
                R.id.divider_interactive, R.id.divider_audio, R.id.divider_auto_res,
                R.id.divider_auto_rotate, R.id.divider_dev, R.id.divider_about
        };
        for (int id : dividers) {
            findViewById(id).setBackgroundColor(palette.divider);
        }

        int[] chevrons = { R.id.chevron_decoder, R.id.chevron_interactive, R.id.chevron_theme };
        for (int id : chevrons) {
            ThemeManager.tintIcon((ImageView) findViewById(id), palette.onSurfaceVariant);
        }

        findViewById(R.id.row_decoder).setBackground(ThemeManager.rowBg(palette, d, 20f, 0f));
        findViewById(R.id.row_interactive).setBackground(ThemeManager.rowBg(palette, d, 0f, 0f));
        findViewById(R.id.row_audio).setBackground(ThemeManager.rowBg(palette, d, 0f, 0f));
        findViewById(R.id.row_auto_res).setBackground(ThemeManager.rowBg(palette, d, 0f, 0f));
        findViewById(R.id.row_auto_rotate).setBackground(ThemeManager.rowBg(palette, d, 0f, 20f));

        findViewById(R.id.row_hide_mouse).setBackground(ThemeManager.rowBg(palette, d, 20f, 20f));

        findViewById(R.id.row_theme).setBackground(ThemeManager.rowBg(palette, d, 20f, 0f));
        findViewById(R.id.row_dev).setBackground(ThemeManager.rowBg(palette, d, 0f, 0f));
        findViewById(R.id.row_about).setBackground(ThemeManager.rowBg(palette, d, 0f, 20f));

        ((TextView) findViewById(R.id.decoder_value)).setTextColor(palette.primary);
        ((TextView) findViewById(R.id.interactive_value)).setTextColor(palette.primary);
        ((TextView) findViewById(R.id.theme_value)).setTextColor(palette.primary);
    }

    @Override
    protected void onResume() {
        super.onResume();
        if (ThemeManager.isDarkMode(this) != palette.isDark) {
            recreate();
            return;
        }
        boolean dev = AppSettings.isDevMode(this);
        rowDev.setVisibility(dev ? View.VISIBLE : View.GONE);
        dividerDev.setVisibility(dev ? View.VISIBLE : View.GONE);
        themeValue.setText(ThemeManager.themeLabelRes(AppSettings.getThemeMode(this)));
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
        FadeToast.clear(this);
        ThemeManager.unregisterPowerSaveWatcher(this, powerSaveWatcher);
        super.onDestroy();
    }

    // ---- Theme picker ----

    private void setupTheme() {
        themeValue = findViewById(R.id.theme_value);
        themeValue.setText(ThemeManager.themeLabelRes(AppSettings.getThemeMode(this)));
        findViewById(R.id.row_theme).setOnClickListener(v -> {
            final int current = AppSettings.getThemeMode(this);
            String[] items = {
                    getString(R.string.theme_system),
                    getString(R.string.theme_light),
                    getString(R.string.theme_dark)
            };
            AlertDialog dialog = new AlertDialog.Builder(this, ThemeManager.dialogThemeRes(palette))
                    .setTitle(R.string.theme)
                    .setSingleChoiceItems(items, current, (d, which) -> {
                        d.dismiss();
                        if (which != current) {
                            AppSettings.setThemeMode(this, which);
                            recreate();
                        }
                    })
                    .setNegativeButton(R.string.cancel, null)
                    .create();
            dialog.show();
            ThemeManager.styleDialog(dialog, palette);
        });
    }

    // ---- Dropdown menus ----

    private void setupDecoder() {
        decoderValue = findViewById(R.id.decoder_value);
        decoderValue.setText(AppSettings.isH264(this) ? R.string.decoder_h264 : R.string.decoder_mjpeg);
        findViewById(R.id.row_decoder).setOnClickListener(v -> {
            PopupMenu menu = newMenu(decoderValue, AppSettings.isH264(this) ? 0 : 1,
                    R.string.decoder_h264, R.string.decoder_mjpeg);
            menu.setOnMenuItemClickListener(item -> {
                boolean h264 = item.getItemId() == 0;
                AppSettings.setH264(this, h264);
                decoderValue.setText(h264 ? R.string.decoder_h264 : R.string.decoder_mjpeg);
                return true;
            });
            menu.show();
        });
    }

    private void setupInteractive() {
        View row = findViewById(R.id.row_interactive);
        if (!getPackageManager().hasSystemFeature(PackageManager.FEATURE_TOUCHSCREEN)) {
            row.setVisibility(View.GONE);
            findViewById(R.id.divider_interactive).setVisibility(View.GONE);
            return;
        }
        interactiveValue = findViewById(R.id.interactive_value);
        interactiveValue.setText(AppSettings.isTouchMode(this) ? R.string.interactive_touch : R.string.interactive_mouse);
        row.setOnClickListener(v -> {
            PopupMenu menu = newMenu(interactiveValue, AppSettings.isTouchMode(this) ? 0 : 1,
                    R.string.interactive_touch, R.string.interactive_mouse);
            menu.setOnMenuItemClickListener(item -> {
                boolean touch = item.getItemId() == 0;
                AppSettings.setTouchMode(this, touch);
                interactiveValue.setText(touch ? R.string.interactive_touch : R.string.interactive_mouse);
                return true;
            });
            menu.show();
        });
    }

    private PopupMenu newMenu(View anchor, int checked, int first, int second) {
        PopupMenu menu = new PopupMenu(this, anchor, Gravity.END);
        menu.getMenu().add(Menu.NONE, 0, 0, first);
        menu.getMenu().add(Menu.NONE, 1, 1, second);
        menu.getMenu().setGroupCheckable(Menu.NONE, true, true);
        menu.getMenu().getItem(checked).setChecked(true);
        return menu;
    }

    // ---- Switches ----

    interface Setter {
        void set(boolean on);
    }

    private void setupSwitch(int rowId, int switchId, boolean value, final Setter setter) {
        final M3SwitchView sw = findViewById(switchId);
        ThemeManager.applySwitchColors(sw, palette);
        sw.setChecked(value);
        findViewById(rowId).setOnClickListener(v -> {
            sw.toggle();
            setter.set(sw.isChecked());
        });
    }

    private void setupHideMouseSwitch() {
        final View row = findViewById(R.id.row_hide_mouse);
        final TextView label = findViewById(R.id.label_hide_mouse);
        final M3SwitchView sw = findViewById(R.id.hide_mouse_switch);
        ThemeManager.applySwitchColors(sw, palette);
        if (Build.VERSION.SDK_INT < 24) {
            sw.setChecked(false);
            label.setAlpha(0.45f);
            sw.setAlpha(0.45f);
            row.setOnClickListener(v ->
                    FadeToast.show(this, palette, getString(R.string.hide_mouse_requires_api24)));
            return;
        }
        label.setAlpha(1f);
        sw.setAlpha(1f);
        sw.setChecked(AppSettings.isHideMouseIcon(this));
        row.setOnClickListener(v -> {
            sw.toggle();
            AppSettings.setHideMouseIcon(this, sw.isChecked());
        });
    }
}
