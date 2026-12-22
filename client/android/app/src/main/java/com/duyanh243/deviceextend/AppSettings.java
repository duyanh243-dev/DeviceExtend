package com.duyanh243.deviceextend;

import android.content.Context;
import android.content.SharedPreferences;
import android.os.Build;

import java.security.SecureRandom;

final class AppSettings {
    static final int THEME_SYSTEM = 0;
    static final int THEME_LIGHT = 1;
    static final int THEME_DARK = 2;

    static final int MAX_DEVICE_NAME_LEN = 40;
    static final int MIN_PIN_LEN = 4;
    static final int MAX_PIN_LEN = 8;

    private static final String PREFS = "deviceextend";
    private static final String KEY_HIDE_MOUSE_ICON = "hide_mouse_icon";
    private static final String KEY_ROOT_KEYBOARD = "root_keyboard";
    private static final String KEY_DIVERSE_MOUSE = "diverse_mouse";
    private static final String KEY_DIVERSE_ROOT = "diverse_root";
    private static final String KEY_USE_H264 = "use_h264";
    private static final String KEY_TOUCH_MODE = "use_touch";
    private static final String KEY_AUDIO = "audio_on";
    private static final String KEY_AUTO_RES = "auto_res";
    private static final String KEY_AUTO_ROTATE = "auto_rotate";
    private static final String KEY_DEV_MODE = "dev_mode";
    private static final String KEY_THEME_MODE = "theme_mode";
    private static final String KEY_DEVICE_ID = "device_id";

    private static volatile String sessionPin = "";

    private AppSettings() {}

    private static SharedPreferences prefs(Context c) {
        return c.getApplicationContext().getSharedPreferences(PREFS, Context.MODE_PRIVATE);
    }

    static synchronized String getDeviceId(Context c) {
        SharedPreferences p = prefs(c);
        String id = p.getString(KEY_DEVICE_ID, null);
        if (isValidDeviceId(id)) return id;
        byte[] buf = new byte[16];
        new SecureRandom().nextBytes(buf);
        StringBuilder sb = new StringBuilder(32);
        for (byte b : buf) {
            int v = b & 0xFF;
            sb.append(Character.forDigit(v >>> 4, 16));
            sb.append(Character.forDigit(v & 0x0F, 16));
        }
        String created = sb.toString();
        p.edit().putString(KEY_DEVICE_ID, created).apply();
        return created;
    }

    private static boolean isValidDeviceId(String id) {
        if (id == null || id.length() < 16 || id.length() > 64) return false;
        for (int i = 0; i < id.length(); i++) {
            char ch = id.charAt(i);
            boolean ok = (ch >= 'a' && ch <= 'z') || (ch >= 'A' && ch <= 'Z')
                    || (ch >= '0' && ch <= '9') || ch == '_' || ch == '-';
            if (!ok) return false;
        }
        return true;
    }

    static String sanitizeDeviceName(String raw) {
        if (raw == null) return "";
        StringBuilder sb = new StringBuilder();
        for (int i = 0; i < raw.length(); i++) {
            char ch = raw.charAt(i);
            if (ch == ',' || ch < 32 || ch == 127) continue;
            sb.append(ch);
            if (sb.length() >= MAX_DEVICE_NAME_LEN) break;
        }
        return sb.toString().trim();
    }

    static String defaultDeviceName() {
        String manufacturer = Build.MANUFACTURER != null ? Build.MANUFACTURER.trim() : "";
        String model = Build.MODEL != null ? Build.MODEL.trim() : "";
        String combined;
        if (model.isEmpty()) {
            combined = manufacturer.isEmpty() ? "Android" : manufacturer;
        } else if (!manufacturer.isEmpty()
                && !model.toLowerCase(java.util.Locale.US).startsWith(manufacturer.toLowerCase(java.util.Locale.US))) {
            combined = manufacturer + " " + model;
        } else {
            combined = model;
        }
        String clean = sanitizeDeviceName(combined);
        return clean.isEmpty() ? "Android" : clean;
    }

    static String getDeviceName(Context c) {
        return defaultDeviceName();
    }

    static String getPin() {
        return sessionPin;
    }

    static void setPin(String pin) {
        sessionPin = pin != null ? pin.trim() : "";
    }

    static boolean isValidPin(String pin) {
        if (pin == null || pin.length() < MIN_PIN_LEN || pin.length() > MAX_PIN_LEN) return false;
        for (int i = 0; i < pin.length(); i++) {
            char ch = pin.charAt(i);
            if (ch < '0' || ch > '9') return false;
        }
        return true;
    }

    static boolean isHideMouseIcon(Context c) {
        return prefs(c).getBoolean(KEY_HIDE_MOUSE_ICON, false);
    }

    static void setHideMouseIcon(Context c, boolean hide) {
        prefs(c).edit().putBoolean(KEY_HIDE_MOUSE_ICON, hide).apply();
    }

    static boolean isRootKeyboard(Context c) {
        return prefs(c).getBoolean(KEY_ROOT_KEYBOARD, false);
    }

    static void setRootKeyboard(Context c, boolean root) {
        prefs(c).edit().putBoolean(KEY_ROOT_KEYBOARD, root).apply();
    }

    static boolean isDiverseMouse(Context c) {
        return prefs(c).getBoolean(KEY_DIVERSE_MOUSE, false);
    }

    static void setDiverseMouse(Context c, boolean on) {
        prefs(c).edit().putBoolean(KEY_DIVERSE_MOUSE, on).apply();
    }

    static boolean isDiverseRoot(Context c) {
        return prefs(c).getBoolean(KEY_DIVERSE_ROOT, false);
    }

    static void setDiverseRoot(Context c, boolean root) {
        prefs(c).edit().putBoolean(KEY_DIVERSE_ROOT, root).apply();
    }

    static boolean isH264(Context c) {
        return prefs(c).getBoolean(KEY_USE_H264, true);
    }

    static void setH264(Context c, boolean on) {
        prefs(c).edit().putBoolean(KEY_USE_H264, on).apply();
    }

    static boolean isTouchMode(Context c) {
        return prefs(c).getBoolean(KEY_TOUCH_MODE, true);
    }

    static void setTouchMode(Context c, boolean on) {
        prefs(c).edit().putBoolean(KEY_TOUCH_MODE, on).apply();
    }

    static boolean isAudio(Context c) {
        return prefs(c).getBoolean(KEY_AUDIO, true);
    }

    static void setAudio(Context c, boolean on) {
        prefs(c).edit().putBoolean(KEY_AUDIO, on).apply();
    }

    static boolean isAutoRes(Context c) {
        return prefs(c).getBoolean(KEY_AUTO_RES, true);
    }

    static void setAutoRes(Context c, boolean on) {
        prefs(c).edit().putBoolean(KEY_AUTO_RES, on).apply();
    }

    static boolean isAutoRotate(Context c) {
        return prefs(c).getBoolean(KEY_AUTO_ROTATE, true);
    }

    static void setAutoRotate(Context c, boolean on) {
        prefs(c).edit().putBoolean(KEY_AUTO_ROTATE, on).apply();
    }

    static boolean isDevMode(Context c) {
        return prefs(c).getBoolean(KEY_DEV_MODE, false);
    }

    static void setDevMode(Context c, boolean on) {
        prefs(c).edit().putBoolean(KEY_DEV_MODE, on).apply();
    }

    static int getThemeMode(Context c) {
        return prefs(c).getInt(KEY_THEME_MODE, THEME_SYSTEM);
    }

    static void setThemeMode(Context c, int mode) {
        prefs(c).edit().putInt(KEY_THEME_MODE, mode).apply();
    }
}
