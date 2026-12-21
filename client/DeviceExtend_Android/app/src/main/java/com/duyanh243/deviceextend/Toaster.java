package com.duyanh243.deviceextend;

import android.content.Context;
import android.os.Handler;
import android.os.Looper;
import android.widget.Toast;

final class Toaster {
    private static final Handler MAIN = new Handler(Looper.getMainLooper());
    private static final int LONG_MS = 3500;

    private Toaster() {}

    static void show5s(Context context, int resId) {
        show(context, resId, 5000);
    }

    static void show(Context context, int resId, int totalMs) {
        showChain(context.getApplicationContext(), resId, totalMs);
    }

    private static void showChain(final Context app, final int resId, final int remainingMs) {
        final Toast toast = Toast.makeText(app, resId, Toast.LENGTH_LONG);
        toast.show();
        if (remainingMs <= LONG_MS) {
            MAIN.postDelayed(toast::cancel, remainingMs);
        } else {
            MAIN.postDelayed(() -> {
                toast.cancel();
                showChain(app, resId, remainingMs - LONG_MS);
            }, LONG_MS);
        }
    }
}
