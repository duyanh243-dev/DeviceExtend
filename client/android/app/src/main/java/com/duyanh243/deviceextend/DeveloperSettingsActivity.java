package com.duyanh243.deviceextend;

import android.app.Activity;
import android.app.AlertDialog;
import android.content.BroadcastReceiver;
import android.content.res.ColorStateList;
import android.content.res.Configuration;
import android.os.Bundle;
import android.view.LayoutInflater;
import android.view.View;
import android.widget.ProgressBar;
import android.widget.TextView;

public class DeveloperSettingsActivity extends Activity {
    private ThemeManager.Palette palette;
    private BroadcastReceiver powerSaveWatcher;
    private boolean closing = false;
    private M3SwitchView dev;
    private RootChecker rootChecker;
    private AlertDialog rootDialog;
    private RotationFadeController rotationFade;
    private final Runnable finishAfterToggle = () -> {
        if (!isFinishing()) finish();
    };

    interface RootGrantCallback {
        void onGranted();
    }

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        palette = ThemeManager.applyActivityTheme(this);
        super.onCreate(savedInstanceState);
        setContentView(R.layout.activity_dev_settings);
        powerSaveWatcher = ThemeManager.registerPowerSaveWatcher(this, palette.isDark);

        float d = getResources().getDisplayMetrics().density;
        findViewById(R.id.dev_root).setBackgroundColor(palette.background);
        ((TextView) findViewById(R.id.dev_title)).setTextColor(palette.onSurface);
        findViewById(R.id.dev_card).setBackground(ThemeManager.cardBg(palette, d));
        findViewById(R.id.divider_root_keyboard).setBackgroundColor(palette.divider);

        final TextView devLabel = findViewById(R.id.label_dev_mode);
        devLabel.setTextColor(palette.onPrimaryContainer);
        ((TextView) findViewById(R.id.label_diverse_mouse)).setTextColor(palette.onSurface);
        ((TextView) findViewById(R.id.label_diverse_root)).setTextColor(palette.onSurface);
        ((TextView) findViewById(R.id.label_root_keyboard)).setTextColor(palette.onSurface);

        final View devRow = findViewById(R.id.row_dev_mode);
        devRow.setBackground(ThemeManager.mainSwitchBarBg(palette, d, true));
        dev = findViewById(R.id.dev_switch);
        ThemeManager.applySwitchColors(dev, palette);
        dev.setChecked(true);
        devRow.setOnClickListener(v -> {
            if (closing) return;
            closing = true;
            AppSettings.setDevMode(this, false);
            dev.setChecked(false, true);
            devRow.setBackground(ThemeManager.mainSwitchBarBg(palette, d, false));
            devLabel.setTextColor(palette.onSurface);
            devRow.setEnabled(false);
            dev.postDelayed(finishAfterToggle, 240);
        });

        final View diverseRow = findViewById(R.id.row_diverse_mouse);
        diverseRow.setBackground(ThemeManager.rowBg(palette, d, 20f, 0f));
        final M3SwitchView diverse = findViewById(R.id.diverse_mouse_switch);
        ThemeManager.applySwitchColors(diverse, palette);

        final View rootRow = findViewById(R.id.row_diverse_root);
        rootRow.setBackground(ThemeManager.rowBg(palette, d, 0f, 0f));
        final M3SwitchView diverseRoot = findViewById(R.id.diverse_root_switch);
        ThemeManager.applySwitchColors(diverseRoot, palette);

        final View rootKeyboardRow = findViewById(R.id.row_root_keyboard);
        rootKeyboardRow.setBackground(ThemeManager.rowBg(palette, d, 0f, 20f));
        final M3SwitchView rootKeyboard = findViewById(R.id.root_keyboard_switch);
        ThemeManager.applySwitchColors(rootKeyboard, palette);

        boolean on = AppSettings.isDiverseMouse(this);
        diverse.setChecked(on);
        rootRow.setVisibility(on ? View.VISIBLE : View.GONE);
        diverseRoot.setChecked(AppSettings.isDiverseRoot(this));
        diverseRow.setOnClickListener(v -> {
            diverse.toggle();
            boolean enabled = diverse.isChecked();
            AppSettings.setDiverseMouse(this, enabled);
            rootRow.setVisibility(enabled ? View.VISIBLE : View.GONE);
        });

        rootRow.setOnClickListener(v -> {
            if (diverseRoot.isChecked()) {
                diverseRoot.setChecked(false, true);
                AppSettings.setDiverseRoot(this, false);
                return;
            }
            ensureRoot(() -> {
                diverseRoot.setChecked(true, true);
                AppSettings.setDiverseRoot(this, true);
            });
        });

        rootKeyboard.setChecked(AppSettings.isRootKeyboard(this));
        rootKeyboardRow.setOnClickListener(v -> {
            if (rootKeyboard.isChecked()) {
                rootKeyboard.setChecked(false, true);
                AppSettings.setRootKeyboard(this, false);
                return;
            }
            ensureRoot(() -> {
                rootKeyboard.setChecked(true, true);
                AppSettings.setRootKeyboard(this, true);
            });
        });
        rotationFade = new RotationFadeController(this, RotationFadeController.Mode.SYSTEM_FOLLOW);
    }

    private void ensureRoot(final RootGrantCallback onGranted) {
        if (RootState.hasRoot) {
            onGranted.onGranted();
            return;
        }
        if (rootChecker != null) rootChecker.cancel();
        closeRootDialog();

        rootChecker = new RootChecker();
        View view = LayoutInflater.from(this).inflate(R.layout.dialog_root_check, null);
        ProgressBar pb = view.findViewById(R.id.root_check_progress);
        pb.setIndeterminateTintList(ColorStateList.valueOf(palette.primary));
        ((TextView) view.findViewById(R.id.root_check_text)).setTextColor(palette.onSurface);

        rootDialog = new AlertDialog.Builder(this, ThemeManager.dialogThemeRes(palette))
                .setView(view)
                .setNegativeButton(R.string.cancel, null)
                .setOnCancelListener(d -> onRootCheckCancelled())
                .create();
        rootDialog.setCanceledOnTouchOutside(false);
        rootDialog.show();
        ThemeManager.styleDialog(rootDialog, palette);
        rootDialog.getButton(AlertDialog.BUTTON_NEGATIVE)
                .setOnClickListener(v -> rootDialog.cancel());

        rootChecker.start(new RootChecker.Listener() {
            @Override
            public void onRootDetected() {
                RootState.hasRoot = true;
                closeRootDialog();
                rootChecker = null;
                if (isFinishing()) return;
                Toaster.show5s(DeveloperSettingsActivity.this, R.string.toast_root_detected);
                onGranted.onGranted();
            }

            @Override
            public void onRootNotFound() {
                RootState.hasRoot = false;
                closeRootDialog();
                rootChecker = null;
                if (isFinishing()) return;
                AlertDialog dlg = new AlertDialog.Builder(DeveloperSettingsActivity.this, ThemeManager.dialogThemeRes(palette))
                        .setTitle(R.string.root_not_found_title)
                        .setMessage(R.string.root_not_found_message)
                        .setPositiveButton(R.string.okay, null)
                        .create();
                dlg.show();
                ThemeManager.styleDialog(dlg, palette);
            }
        });
    }

    private void onRootCheckCancelled() {
        if (rootChecker != null) rootChecker.cancel();
        rootChecker = null;
        RootState.hasRoot = false;
        rootDialog = null;
        Toaster.show5s(this, R.string.toast_cancelled);
    }

    private void closeRootDialog() {
        if (rootDialog != null && rootDialog.isShowing()) rootDialog.dismiss();
        rootDialog = null;
    }

    @Override
    protected void onResume() {
        super.onResume();
        if (ThemeManager.isDarkMode(this) != palette.isDark) {
            recreate();
            return;
        }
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
        if (dev != null) dev.removeCallbacks(finishAfterToggle);
        if (rootChecker != null) rootChecker.cancel();
        closeRootDialog();
        ThemeManager.unregisterPowerSaveWatcher(this, powerSaveWatcher);
        super.onDestroy();
    }
}
