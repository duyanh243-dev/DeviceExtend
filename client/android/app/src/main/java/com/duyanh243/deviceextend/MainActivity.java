package com.duyanh243.deviceextend;

import android.app.Activity;
import android.app.AlertDialog;
import android.content.BroadcastReceiver;
import android.content.Intent;
import android.content.SharedPreferences;
import android.content.res.Configuration;
import android.graphics.Typeface;
import android.os.Bundle;
import android.text.InputFilter;
import android.text.InputType;
import android.util.DisplayMetrics;
import android.view.View;
import android.view.ViewGroup;
import android.view.inputmethod.EditorInfo;
import android.widget.Button;
import android.widget.EditText;
import android.widget.FrameLayout;
import android.widget.ImageButton;
import android.widget.ImageView;
import android.widget.LinearLayout;
import android.widget.TextView;
import android.widget.Toast;

import java.io.IOException;
import java.net.InetSocketAddress;
import java.net.Socket;
import java.util.List;

public class MainActivity extends Activity {
    static final String EXTRA_PLAY_SPLASH = "play_splash";
    private static final String PREFS = "deviceextend";
    private static final String KEY_IP = "last_ip";
    private static final int CONTROL_TIMEOUT_MS = 15000;

    private static final int COMPACT_LAND_MAX_HEIGHT_DP = 580;
    private static final int COMPACT_LAND_MIN_WIDTH_DP = 480;

    private ThemeManager.Palette palette;
    private BroadcastReceiver powerSaveWatcher;
    private View mainRoot;
    private View portraitHost;
    private View compactHost;
    private LinearLayout portraitContent;
    private LinearLayout leftSlot;
    private LinearLayout rightSlot;
    private LinearLayout leftPane;
    private LinearLayout rightPane;
    private ImageView homeLogo;
    private TextView mainTitle;
    private Button connectButton;
    private EditText ipInput;
    private LinearLayout serverList;
    private TextView searchingText;
    private Boolean compactLandscape;
    private RotationFadeController rotationFade;
    private SplashAnimator splashAnimator;
    private Discovery discovery;
    private AlertDialog connectingDialog;
    private AlertDialog pinDialog;
    private SharedPreferences prefs;
    private volatile Socket pending;
    private volatile Socket pendingControl;
    private volatile int attempt = 0;

    // ---- Lifecycle ----

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        palette = ThemeManager.applyActivityTheme(this);
        super.onCreate(savedInstanceState);
        setContentView(R.layout.activity_main);
        powerSaveWatcher = ThemeManager.registerPowerSaveWatcher(this, palette.isDark);

        prefs = getSharedPreferences(PREFS, MODE_PRIVATE);
        mainRoot = findViewById(R.id.main_root);
        portraitHost = findViewById(R.id.main_portrait_host);
        compactHost = findViewById(R.id.main_compact_host);
        portraitContent = findViewById(R.id.main_portrait_content);
        leftSlot = findViewById(R.id.main_left_slot);
        rightSlot = findViewById(R.id.main_right_slot);
        leftPane = findViewById(R.id.main_left_pane);
        rightPane = findViewById(R.id.main_right_pane);
        homeLogo = findViewById(R.id.home_logo);
        mainTitle = findViewById(R.id.main_title);
        ipInput = findViewById(R.id.ip_input);
        serverList = findViewById(R.id.server_list);
        searchingText = findViewById(R.id.searching_text);
        connectButton = findViewById(R.id.connect_button);
        ImageButton settingsButton = findViewById(R.id.settings_button);

        applyPalette(connectButton, settingsButton);
        updateResponsiveLayout(mainRoot.getWidth(), mainRoot.getHeight());
        mainRoot.addOnLayoutChangeListener((v, l, t, r, b, ol, ot, or, ob) -> {
            if (r - l != or - ol || b - t != ob - ot) {
                mainRoot.post(() -> updateResponsiveLayout(mainRoot.getWidth(), mainRoot.getHeight()));
            }
        });

        ipInput.setText(prefs.getString(KEY_IP, ""));
        connectButton.setOnClickListener(v -> connectFromField());
        settingsButton.setOnClickListener(v ->
                startActivity(new Intent(this, SettingsActivity.class)));
        ipInput.setOnEditorActionListener((v, actionId, event) -> {
            if (actionId == EditorInfo.IME_ACTION_GO) {
                connectFromField();
                return true;
            }
            return false;
        });

        discovery = new Discovery(this, this::showServers);
        discovery.setLastIp(prefs.getString(KEY_IP, ""));
        rotationFade = new RotationFadeController(this, RotationFadeController.Mode.SYSTEM_FOLLOW);

        if (savedInstanceState == null && getIntent().getBooleanExtra(EXTRA_PLAY_SPLASH, false)) {
            getIntent().removeExtra(EXTRA_PLAY_SPLASH);
            splashAnimator = new SplashAnimator(this, mainRoot, palette);
            splashAnimator.start();
        }
    }

    @Override
    public void onConfigurationChanged(Configuration newConfig) {
        super.onConfigurationChanged(newConfig);
        if (rotationFade != null) rotationFade.onConfigurationChanged(newConfig);
        updateResponsiveLayout(mainRoot.getWidth(), mainRoot.getHeight());
    }

    private void updateResponsiveLayout(int widthPx, int heightPx) {
        if (mainRoot == null) return;
        float d = getResources().getDisplayMetrics().density;
        if (widthPx <= 0 || heightPx <= 0) {
            DisplayMetrics dm = getResources().getDisplayMetrics();
            widthPx = dm.widthPixels;
            heightPx = dm.heightPixels;
        }
        float widthDp = widthPx / d;
        float heightDp = heightPx / d;
        boolean compact = widthPx > heightPx
                && heightDp < COMPACT_LAND_MAX_HEIGHT_DP
                && widthDp >= COMPACT_LAND_MIN_WIDTH_DP;
        if (compactLandscape != null && compactLandscape == compact) return;
        compactLandscape = compact;

        detachFromParent(leftPane);
        detachFromParent(rightPane);

        if (compact) {
            portraitHost.setVisibility(View.GONE);
            compactHost.setVisibility(View.VISIBLE);
            leftSlot.addView(leftPane, new LinearLayout.LayoutParams(
                    ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));
            rightSlot.addView(rightPane, new LinearLayout.LayoutParams(
                    ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));

            int logoPx = Math.round((heightDp < 380 ? 68f : 80f) * d);
            LinearLayout.LayoutParams logoLp = (LinearLayout.LayoutParams) homeLogo.getLayoutParams();
            logoLp.width = logoPx;
            logoLp.height = logoPx;
            logoLp.bottomMargin = Math.round(10f * d);
            homeLogo.setLayoutParams(logoLp);

            mainTitle.setTextSize(21f);
            LinearLayout.LayoutParams titleLp = (LinearLayout.LayoutParams) mainTitle.getLayoutParams();
            titleLp.bottomMargin = Math.round(16f * d);
            mainTitle.setLayoutParams(titleLp);

            LinearLayout.LayoutParams ipLp = (LinearLayout.LayoutParams) ipInput.getLayoutParams();
            ipLp.width = ViewGroup.LayoutParams.MATCH_PARENT;
            ipLp.height = Math.round(48f * d);
            ipInput.setLayoutParams(ipLp);

            LinearLayout.LayoutParams btnLp = (LinearLayout.LayoutParams) connectButton.getLayoutParams();
            btnLp.width = ViewGroup.LayoutParams.MATCH_PARENT;
            btnLp.height = Math.round(46f * d);
            btnLp.topMargin = Math.round(12f * d);
            connectButton.setLayoutParams(btnLp);

            LinearLayout.LayoutParams searchLp = (LinearLayout.LayoutParams) searchingText.getLayoutParams();
            searchLp.width = ViewGroup.LayoutParams.MATCH_PARENT;
            searchLp.topMargin = 0;
            searchingText.setLayoutParams(searchLp);

            LinearLayout.LayoutParams listLp = (LinearLayout.LayoutParams) serverList.getLayoutParams();
            listLp.width = ViewGroup.LayoutParams.MATCH_PARENT;
            listLp.topMargin = 0;
            serverList.setLayoutParams(listLp);
        } else {
            compactHost.setVisibility(View.GONE);
            portraitHost.setVisibility(View.VISIBLE);
            portraitContent.addView(leftPane, new LinearLayout.LayoutParams(
                    ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));
            portraitContent.addView(rightPane, new LinearLayout.LayoutParams(
                    ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));

            int logoPx = Math.round(96f * d);
            LinearLayout.LayoutParams logoLp = (LinearLayout.LayoutParams) homeLogo.getLayoutParams();
            logoLp.width = logoPx;
            logoLp.height = logoPx;
            logoLp.bottomMargin = Math.round(16f * d);
            homeLogo.setLayoutParams(logoLp);

            mainTitle.setTextSize(24f);
            LinearLayout.LayoutParams titleLp = (LinearLayout.LayoutParams) mainTitle.getLayoutParams();
            titleLp.bottomMargin = Math.round(28f * d);
            mainTitle.setLayoutParams(titleLp);

            int maxAvail = Math.max(Math.round(240f * d), widthPx - Math.round(48f * d));
            int fixedW = Math.min(Math.round(320f * d), maxAvail);
            LinearLayout.LayoutParams ipLp = (LinearLayout.LayoutParams) ipInput.getLayoutParams();
            ipLp.width = fixedW;
            ipLp.height = Math.round(56f * d);
            ipInput.setLayoutParams(ipLp);

            LinearLayout.LayoutParams btnLp = (LinearLayout.LayoutParams) connectButton.getLayoutParams();
            btnLp.width = fixedW;
            btnLp.height = Math.round(50f * d);
            btnLp.topMargin = Math.round(16f * d);
            connectButton.setLayoutParams(btnLp);

            LinearLayout.LayoutParams searchLp = (LinearLayout.LayoutParams) searchingText.getLayoutParams();
            searchLp.width = fixedW;
            searchLp.topMargin = Math.round(28f * d);
            searchingText.setLayoutParams(searchLp);

            LinearLayout.LayoutParams listLp = (LinearLayout.LayoutParams) serverList.getLayoutParams();
            listLp.width = fixedW;
            listLp.topMargin = Math.round(24f * d);
            serverList.setLayoutParams(listLp);
        }
    }

    private static void detachFromParent(View v) {
        if (v != null && v.getParent() instanceof ViewGroup) {
            ((ViewGroup) v.getParent()).removeView(v);
        }
    }

    private void applyPalette(Button connectButton, ImageButton settingsButton) {
        float d = getResources().getDisplayMetrics().density;
        findViewById(R.id.main_root).setBackgroundColor(palette.background);
        ((ImageView) findViewById(R.id.home_logo)).setImageResource(
                palette.isDark ? R.drawable.home_logo_dark : R.drawable.home_logo_light);
        ((TextView) findViewById(R.id.main_title)).setTextColor(palette.onSurface);
        ipInput.setBackground(ThemeManager.inputBg(palette, d));
        ipInput.setTextColor(palette.onSurface);
        ipInput.setHintTextColor(palette.outline);
        connectButton.setBackground(ThemeManager.pillButtonBg(palette, d));
        connectButton.setTextColor(palette.onPrimary);
        searchingText.setTextColor(palette.outline);
        settingsButton.setBackground(ThemeManager.tonalIconButtonBg(palette, d));
        ThemeManager.tintIcon(settingsButton, palette.onSurface);
    }

    @Override
    protected void onResume() {
        super.onResume();
        if (ThemeManager.isDarkMode(this) != palette.isDark) {
            recreate();
            return;
        }
        MousePointer.restoreDefault(this, findViewById(android.R.id.content));
        if (rotationFade != null) rotationFade.onResume();
        showServers(null);
        discovery.setLastIp(prefs.getString(KEY_IP, ""));
        discovery.start();
    }

    @Override
    protected void onPause() {
        if (rotationFade != null) rotationFade.onPause();
        discovery.stop();
        super.onPause();
    }

    @Override
    protected void onDestroy() {
        if (splashAnimator != null) {
            splashAnimator.cancel();
            splashAnimator = null;
        }
        if (rotationFade != null) rotationFade.onDestroy();
        discovery.stop();
        attempt++;
        ConnectionUtil.closeAsync(pendingControl);
        ConnectionUtil.closeAsync(pending);
        pendingControl = null;
        pending = null;
        ThemeManager.unregisterPowerSaveWatcher(this, powerSaveWatcher);
        dismissPinDialog();
        dismissDialog();
        super.onDestroy();
    }

    // ---- Discovered servers ----

    private void showServers(List<Discovery.Server> servers) {
        serverList.removeAllViews();
        if (servers != null) {
            for (final Discovery.Server s : servers) serverList.addView(serverRow(s));
        }
        searchingText.setVisibility(serverList.getChildCount() == 0 ? View.VISIBLE : View.GONE);
    }

    private View serverRow(final Discovery.Server s) {
        float d = getResources().getDisplayMetrics().density;
        LinearLayout row = new LinearLayout(this);
        row.setOrientation(LinearLayout.VERTICAL);
        row.setFocusable(true);
        row.setClickable(true);
        int padH = Math.round(16 * d);
        int padV = Math.round(12 * d);
        row.setPadding(padH, padV, padH, padV);
        row.setBackground(ThemeManager.serverRowBg(palette, d));

        TextView name = new TextView(this);
        name.setText(s.name.isEmpty() ? "PC" : s.name);
        name.setTextColor(palette.onSurface);
        name.setTextSize(16);
        name.setTypeface(Typeface.create("sans-serif-medium", Typeface.NORMAL));
        row.addView(name);

        TextView ip = new TextView(this);
        ip.setText(s.ip);
        ip.setTextColor(palette.onSurfaceVariant);
        ip.setTextSize(13);
        ip.setPadding(0, Math.round(2 * d), 0, 0);
        row.addView(ip);

        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        lp.bottomMargin = Math.round(10 * d);
        row.setLayoutParams(lp);
        row.setOnClickListener(v -> {
            ipInput.setText(s.ip);
            startConnect(s.ip);
        });
        return row;
    }

    // ---- Connecting ----

    private void connectFromField() {
        String host = ipInput.getText().toString().trim();
        if (host.isEmpty()) {
            Toast.makeText(this, R.string.error_empty_ip, Toast.LENGTH_SHORT).show();
            return;
        }
        startConnect(host);
    }

    private void startConnect(final String host) {
        prefs.edit().putString(KEY_IP, host).apply();
        discovery.setLastIp(host);

        final boolean h264 = AppSettings.isH264(this);
        final boolean autoRes = AppSettings.isAutoRes(this);
        DisplayMetrics dm = new DisplayMetrics();
        getWindowManager().getDefaultDisplay().getRealMetrics(dm);
        final boolean portrait = autoRes && AppSettings.isAutoRotate(this) && dm.heightPixels > dm.widthPixels;
        final int longSide = Math.max(dm.widthPixels, dm.heightPixels) & ~1;
        final int shortSide = Math.min(dm.widthPixels, dm.heightPixels) & ~1;
        int rawW = autoRes ? (portrait ? shortSide : longSide) : 0;
        int rawH = autoRes ? (portrait ? longSide : shortSide) : 0;
        if (autoRes && h264) {
            int[] safe = H264Decoder.clampResolution(rawW, rawH);
            rawW = safe[0];
            rawH = safe[1];
        }
        final int devW = rawW;
        final int devH = rawH;
        final int controlPort = getResources().getInteger(R.integer.control_port);
        final int streamPort = h264 ? getResources().getInteger(R.integer.h264_port) : Connection.MONITOR_PORT;

        final int id = ++attempt;
        final String deviceId = AppSettings.getDeviceId(this);
        final String deviceName = AppSettings.getDeviceName(this);
        final String pin = AppSettings.getPin();

        dismissPinDialog();
        dismissDialog();
        connectingDialog = new AlertDialog.Builder(this, ThemeManager.dialogThemeRes(palette))
                .setMessage(R.string.connecting)
                .setNegativeButton(R.string.cancel, (d, w) -> cancelConnect())
                .setOnCancelListener(d -> cancelConnect())
                .create();
        connectingDialog.setCanceledOnTouchOutside(false);
        connectingDialog.show();
        ThemeManager.styleDialog(connectingDialog, palette);

        new Thread(() -> {
            ControlClient.HandshakeResult res = ControlClient.handshakeAndNegotiate(
                    host, controlPort, deviceId, deviceName, pin, devW, devH,
                    new ControlClient.Listener() {
                        @Override
                        public void onSocketOpened(Socket socket) {
                            if (id == attempt) {
                                pendingControl = socket;
                            } else {
                                ConnectionUtil.closeAsync(socket);
                            }
                        }

                        @Override
                        public void onWaitingApproval() {
                            runOnUiThread(() -> {
                                if (id == attempt && connectingDialog != null && connectingDialog.isShowing()) {
                                    connectingDialog.setMessage(getString(R.string.waiting_approval));
                                }
                            });
                        }

                        @Override
                        public boolean isCancelled() {
                            return id != attempt || isFinishing();
                        }
                    });

            if (res.status == ControlClient.Status.CANCELLED || id != attempt) {
                ConnectionUtil.closeAsync(res.socket);
                return;
            }
            if (res.status == ControlClient.Status.PIN_REQUIRED) {
                runOnUiThread(() -> {
                    if (id != attempt || isFinishing()) return;
                    dismissDialog();
                    showPinDialog(host, false);
                });
                return;
            }
            if (res.status == ControlClient.Status.DENIED) {
                runOnUiThread(() -> onDenied(id, host, res.denyReason));
                return;
            }
            if (res.status != ControlClient.Status.OK || res.socket == null) {
                runOnUiThread(() -> onFailed(id));
                return;
            }

            Socket control = res.socket;
            pendingControl = control;
            Socket s = new Socket();
            pending = s;
            try {
                s.connect(new InetSocketAddress(host, streamPort), 5000);
                s.setTcpNoDelay(true);
                runOnUiThread(() -> onConnected(s, control, id, h264, portrait));
            } catch (IOException | IllegalArgumentException e) {
                ConnectionUtil.closeAsync(s);
                ConnectionUtil.closeAsync(control);
                runOnUiThread(() -> onFailed(id));
            }
        }, "connect").start();
    }

    private void cancelConnect() {
        attempt++;
        ConnectionUtil.closeAsync(pendingControl);
        ConnectionUtil.closeAsync(pending);
        pendingControl = null;
        pending = null;
    }

    private void onDenied(int id, String host, String reason) {
        if (id != attempt || isFinishing()) return;
        pendingControl = null;
        pending = null;
        dismissDialog();
        String r = reason != null ? reason.trim() : "";
        if ("PIN".equalsIgnoreCase(r)) {
            showPinDialog(host, true);
            return;
        }
        String msg;
        if ("AUTH_REQUIRED".equalsIgnoreCase(r)) {
            msg = getString(R.string.deny_auth_required);
        } else if ("LOCKED".equalsIgnoreCase(r)) {
            msg = getString(R.string.deny_locked);
        } else if ("USER".equalsIgnoreCase(r)) {
            msg = getString(R.string.deny_user);
        } else if ("TIMEOUT".equalsIgnoreCase(r)) {
            msg = getString(R.string.deny_timeout);
        } else if ("NO_UI".equalsIgnoreCase(r)) {
            msg = getString(R.string.deny_no_ui);
        } else {
            msg = r.isEmpty()
                    ? getString(R.string.deny_generic)
                    : getString(R.string.deny_generic) + " (" + r + ")";
        }
        Toast.makeText(this, msg, Toast.LENGTH_LONG).show();
    }

    private void showPinDialog(final String host, boolean wrongPin) {
        dismissPinDialog();
        float d = getResources().getDisplayMetrics().density;
        FrameLayout box = new FrameLayout(this);
        int padH = Math.round(24 * d);
        int padTop = Math.round(8 * d);
        box.setPadding(padH, padTop, padH, 0);

        final EditText input = new EditText(this);
        input.setSingleLine(true);
        input.setInputType(InputType.TYPE_CLASS_NUMBER | InputType.TYPE_NUMBER_VARIATION_PASSWORD);
        input.setFilters(new InputFilter[] { new InputFilter.LengthFilter(AppSettings.MAX_PIN_LEN) });
        input.setHint(R.string.pin_hint);
        input.setText(wrongPin ? "" : AppSettings.getPin());
        input.setTextColor(palette.onSurface);
        input.setHintTextColor(palette.outline);
        input.setBackground(ThemeManager.inputBg(palette, d));
        int inPad = Math.round(14 * d);
        input.setPadding(inPad, inPad, inPad, inPad);
        box.addView(input, new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));

        pinDialog = new AlertDialog.Builder(this, ThemeManager.dialogThemeRes(palette))
                .setTitle(R.string.pin_dialog_title)
                .setMessage(wrongPin ? R.string.deny_pin : R.string.pin_dialog_message)
                .setView(box)
                .setPositiveButton(R.string.connect, null)
                .setNegativeButton(R.string.cancel, (d1, w) -> dismissPinDialog())
                .create();
        pinDialog.show();
        ThemeManager.styleDialog(pinDialog, palette);
        pinDialog.getButton(AlertDialog.BUTTON_POSITIVE).setOnClickListener(v -> {
            String entered = input.getText().toString().trim();
            if (!AppSettings.isValidPin(entered)) {
                Toast.makeText(this, R.string.pin_invalid, Toast.LENGTH_SHORT).show();
                return;
            }
            AppSettings.setPin(entered);
            dismissPinDialog();
            startConnect(host);
        });
    }

    private void onConnected(Socket s, Socket control, int id, boolean h264, boolean portrait) {
        if (id != attempt || isFinishing()) {
            ConnectionUtil.closeAsync(s);
            ConnectionUtil.closeAsync(control);
            return;
        }
        pending = null;
        pendingControl = null;
        dismissPinDialog();
        dismissDialog();
        Connection.socket = s;
        Connection.control = control;
        Connection.h264 = h264;
        Connection.portrait = portrait;
        startActivity(new Intent(this, StreamActivity.class));
    }

    private void onFailed(int id) {
        if (id != attempt || isFinishing()) return;
        pendingControl = null;
        pending = null;
        dismissDialog();
        Toast.makeText(this, R.string.error_connect_failed, Toast.LENGTH_LONG).show();
    }

    private void dismissDialog() {
        if (connectingDialog != null && connectingDialog.isShowing()) {
            connectingDialog.dismiss();
        }
        connectingDialog = null;
    }

    private void dismissPinDialog() {
        if (pinDialog != null && pinDialog.isShowing()) {
            pinDialog.dismiss();
        }
        pinDialog = null;
    }
}
