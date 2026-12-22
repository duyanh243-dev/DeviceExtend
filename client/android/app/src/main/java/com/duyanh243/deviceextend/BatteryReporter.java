package com.duyanh243.deviceextend;

import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.os.BatteryManager;
import android.os.Handler;
import android.os.Looper;

final class BatteryReporter {
    private static final long REPORT_INTERVAL_MS = 30000L;

    interface Callback {
        void onBatteryUpdate(int percent, int charging);
    }

    private final Context appContext;
    private final Callback callback;
    private final Handler handler = new Handler(Looper.getMainLooper());
    private boolean started = false;
    private int lastPercent = Integer.MIN_VALUE;
    private int lastCharging = Integer.MIN_VALUE;

    private final BroadcastReceiver receiver = new BroadcastReceiver() {
        @Override
        public void onReceive(Context context, Intent intent) {
            emitFromIntent(intent, false);
        }
    };

    private final Runnable periodicTick = new Runnable() {
        @Override
        public void run() {
            if (!started) return;
            Intent intent = appContext.registerReceiver(null, new IntentFilter(Intent.ACTION_BATTERY_CHANGED));
            emitFromIntent(intent, true);
            handler.postDelayed(this, REPORT_INTERVAL_MS);
        }
    };

    BatteryReporter(Context context, Callback callback) {
        this.appContext = context.getApplicationContext();
        this.callback = callback;
    }

    void start() {
        if (started) return;
        started = true;
        IntentFilter filter = new IntentFilter(Intent.ACTION_BATTERY_CHANGED);
        Intent initial = appContext.registerReceiver(receiver, filter);
        emitFromIntent(initial, true);
        handler.postDelayed(periodicTick, REPORT_INTERVAL_MS);
    }

    void stop() {
        if (!started) return;
        started = false;
        handler.removeCallbacks(periodicTick);
        try {
            appContext.unregisterReceiver(receiver);
        } catch (IllegalArgumentException ignored) {
        }
    }

    private void emitFromIntent(Intent intent, boolean force) {
        if (!started || intent == null) return;
        if (!intent.getBooleanExtra(BatteryManager.EXTRA_PRESENT, true)) {
            // No battery hardware (e.g., Android TV / box) -> do not send anything.
            return;
        }
        int level = intent.getIntExtra(BatteryManager.EXTRA_LEVEL, -1);
        int scale = intent.getIntExtra(BatteryManager.EXTRA_SCALE, -1);
        int percent = (level >= 0 && scale > 0)
                ? Math.max(0, Math.min(100, (level * 100) / scale))
                : -1;

        int status = intent.getIntExtra(BatteryManager.EXTRA_STATUS, -1);
        int plugged = intent.getIntExtra(BatteryManager.EXTRA_PLUGGED, 0);
        int charging = (status == BatteryManager.BATTERY_STATUS_CHARGING
                || status == BatteryManager.BATTERY_STATUS_FULL
                || plugged != 0) ? 1 : 0;

        if (!force && percent == lastPercent && charging == lastCharging) return;
        lastPercent = percent;
        lastCharging = charging;
        callback.onBatteryUpdate(percent, charging);
    }
}
