package com.duyanh243.deviceextend;

import android.view.KeyEvent;

final class KeyMap {
    static final int VK_BACK = 0x08;
    static final int VK_RETURN = 0x0D;
    static final int VK_SPACE = 0x20;
    static final int VK_LSHIFT = 0xA0;
    static final int VK_RSHIFT = 0xA1;
    static final int VK_LCONTROL = 0xA2;
    static final int VK_RCONTROL = 0xA3;

    private KeyMap() {}

    static int fromAndroid(int keyCode) {
        if (keyCode >= KeyEvent.KEYCODE_A && keyCode <= KeyEvent.KEYCODE_Z) {
            return 'A' + (keyCode - KeyEvent.KEYCODE_A);
        }
        switch (keyCode) {
            case KeyEvent.KEYCODE_SPACE:        return VK_SPACE;
            case KeyEvent.KEYCODE_DEL:          return VK_BACK;
            case KeyEvent.KEYCODE_ENTER:
            case KeyEvent.KEYCODE_NUMPAD_ENTER: return VK_RETURN;
            case KeyEvent.KEYCODE_SHIFT_LEFT:   return VK_LSHIFT;
            case KeyEvent.KEYCODE_SHIFT_RIGHT:  return VK_RSHIFT;
            case KeyEvent.KEYCODE_CTRL_LEFT:    return VK_LCONTROL;
            case KeyEvent.KEYCODE_CTRL_RIGHT:   return VK_RCONTROL;
            default:                            return 0;
        }
    }

    static int fromLinux(int code) {
        if (code >= 16 && code <= 25) return "QWERTYUIOP".charAt(code - 16);
        if (code >= 30 && code <= 38) return "ASDFGHJKL".charAt(code - 30);
        if (code >= 44 && code <= 50) return "ZXCVBNM".charAt(code - 44);
        switch (code) {
            case 57: return VK_SPACE;
            case 14: return VK_BACK;
            case 28:
            case 96: return VK_RETURN;
            case 42: return VK_LSHIFT;
            case 54: return VK_RSHIFT;
            case 29: return VK_LCONTROL;
            case 97: return VK_RCONTROL;
            default: return 0;
        }
    }
}
