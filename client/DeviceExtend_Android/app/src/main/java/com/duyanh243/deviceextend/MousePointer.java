package com.duyanh243.deviceextend;

import android.content.Context;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.os.Build;
import android.view.PointerIcon;
import android.view.View;

final class MousePointer {
    private static final int POINTER_SIZE_DP = 28;
    private static final float POINTER_HOTSPOT_RATIO = 24f / 1024f;

    private MousePointer() {}

    static void applyForStream(Context ctx, View v) {
        if (Build.VERSION.SDK_INT < 24) return;
        try {
            if (AppSettings.isHideMouseIcon(ctx)) {
                v.setPointerIcon(PointerIcon.getSystemIcon(ctx, PointerIcon.TYPE_NULL));
                return;
            }
            Bitmap src = BitmapFactory.decodeResource(ctx.getResources(), R.drawable.mouse_ico);
            int size = Math.round(POINTER_SIZE_DP * ctx.getResources().getDisplayMetrics().density);
            Bitmap icon = Bitmap.createScaledBitmap(src, size, size, true);
            int hotspot = Math.round(size * POINTER_HOTSPOT_RATIO);
            v.setPointerIcon(PointerIcon.create(icon, hotspot, hotspot));
        } catch (Exception e) {
            restoreDefault(ctx, v);
        }
    }

    static void restoreDefault(Context ctx, View v) {
        if (Build.VERSION.SDK_INT < 24 || v == null) return;
        try {
            v.setPointerIcon(PointerIcon.getSystemIcon(ctx, PointerIcon.TYPE_ARROW));
        } catch (Exception ignored) {
        }
    }
}
