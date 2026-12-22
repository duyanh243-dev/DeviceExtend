package com.duyanh243.deviceextend;

import android.os.SystemClock;

final class RootMouseButton {
    static volatile long lastBackLikeButtonUptime = 0;

    private static final int BTN_RIGHT = 0x111;
    private static final int BTN_SIDE = 0x113;
    private static final int BTN_EXTRA = 0x114;

    private final InputClient input;
    private boolean enabled = false;
    private boolean rightHeld = false;

    RootMouseButton(InputClient input) {
        this.input = input;
    }

    void onKey(int code, int value) {
        if (value == 2) return;
        if ((code == BTN_RIGHT || code == BTN_SIDE || code == BTN_EXTRA) && value != 0) {
            lastBackLikeButtonUptime = SystemClock.uptimeMillis();
        }
        if (code == BTN_RIGHT) onRight(value != 0);
    }

    synchronized void setEnabled(boolean on) {
        if (!on && rightHeld) {
            rightHeld = false;
            input.button('R', false);
        }
        enabled = on;
    }

    private synchronized void onRight(boolean down) {
        if (down) {
            if (!enabled || rightHeld) return;
            rightHeld = true;
            input.button('R', true);
        } else {
            if (!rightHeld) return;
            rightHeld = false;
            input.button('R', false);
        }
    }
}
