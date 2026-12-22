package com.duyanh243.deviceextend;

import java.util.ArrayList;
import java.util.HashSet;

final class RootKeyboard {
    private final KeyboardClient keyboard;
    private boolean enabled = false;
    private final HashSet<Integer> held = new HashSet<>();

    RootKeyboard(KeyboardClient keyboard) {
        this.keyboard = keyboard;
    }

    synchronized void onKey(int code, int value) {
        int vk = KeyMap.fromLinux(code);
        if (vk == 0) return;
        if (value != 0) {
            if (!enabled) return;
            if (value == 2 && !held.contains(vk)) return;
            held.add(vk);
            keyboard.key(vk, true);
        } else if (held.remove(vk)) {
            keyboard.key(vk, false);
        }
    }

    synchronized void setEnabled(boolean on) {
        if (!on) {
            for (int vk : new ArrayList<>(held)) keyboard.key(vk, false);
            held.clear();
        }
        enabled = on;
    }
}
