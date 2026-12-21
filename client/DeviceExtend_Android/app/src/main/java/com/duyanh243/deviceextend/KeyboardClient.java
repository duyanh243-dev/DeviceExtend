package com.duyanh243.deviceextend;

import java.util.ArrayList;
import java.util.HashSet;

final class KeyboardClient extends LineClient {
    private final HashSet<Integer> held = new HashSet<>();

    void key(int vk, boolean down) {
        synchronized (held) {
            if (down) held.add(vk);
            else held.remove(vk);
            post((down ? "D," : "U,") + vk + "\n", null);
        }
    }

    boolean isHeld(int vk) {
        synchronized (held) {
            return held.contains(vk);
        }
    }

    void releaseAll() {
        synchronized (held) {
            for (int vk : new ArrayList<>(held)) {
                post("U," + vk + "\n", null);
            }
            held.clear();
        }
    }
}
