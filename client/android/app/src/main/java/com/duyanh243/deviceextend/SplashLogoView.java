package com.duyanh243.deviceextend;

import android.content.Context;
import android.graphics.Canvas;
import android.graphics.LinearGradient;
import android.graphics.Paint;
import android.graphics.RectF;
import android.graphics.Shader;
import android.view.View;

/**
 * Vector Canvas renderer for the DeviceExtend logo (desktop monitor + overlapping
 * smartphone) used in the Stage 2 splash animation so both pieces can rise up
 * and fade in independently at any screen density.
 */
final class SplashLogoView extends View {
    private static final float RISE_DP = 26f;

    private final Paint bezelPaint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint screenPaint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint cutoutPaint = new Paint(Paint.ANTI_ALIAS_FLAG);

    private final RectF monitorBezel = new RectF();
    private final RectF monitorScreen = new RectF();
    private final RectF standNeck = new RectF();
    private final RectF standBase = new RectF();
    private final RectF phoneCutout = new RectF();
    private final RectF phoneBezel = new RectF();
    private final RectF phoneScreen = new RectF();
    private final RectF layerBounds = new RectF();

    private final float density;
    private float monitorProgress = 0f;
    private float phoneProgress = 0f;
    private int cachedW = 0;
    private int cachedH = 0;

    SplashLogoView(Context context, boolean dark, int bgColor) {
        super(context);
        density = context.getResources().getDisplayMetrics().density;
        bezelPaint.setStyle(Paint.Style.FILL);
        bezelPaint.setColor(dark ? 0xFFEAEFF7 : 0xFF42526B);

        cutoutPaint.setStyle(Paint.Style.FILL);
        cutoutPaint.setColor(bgColor);

        screenPaint.setStyle(Paint.Style.FILL);
    }

    void setMonitorProgress(float progress) {
        float clamped = Math.max(0f, Math.min(1f, progress));
        if (clamped != monitorProgress) {
            monitorProgress = clamped;
            invalidate();
        }
    }

    void setPhoneProgress(float progress) {
        float clamped = Math.max(0f, Math.min(1f, progress));
        if (clamped != phoneProgress) {
            phoneProgress = clamped;
            invalidate();
        }
    }

    @Override
    protected void onDraw(Canvas canvas) {
        int w = getWidth();
        int h = getHeight();
        if (w <= 0 || h <= 0) return;

        float size = Math.min(w, h);
        float ox = (w - size) * 0.5f;
        float oy = (h - size) * 0.5f;
        float u = size / 100f;

        if (w != cachedW || h != cachedH) {
            cachedW = w;
            cachedH = h;
            screenPaint.setShader(new LinearGradient(
                    ox + 8f * u, oy + 20f * u,
                    ox + 92f * u, oy + 80f * u,
                    0xFF00B8D4, 0xFF1677E8,
                    Shader.TileMode.CLAMP));

            monitorBezel.set(ox + 6f * u, oy + 18f * u, ox + 84f * u, oy + 66f * u);
            monitorScreen.set(ox + 8.5f * u, oy + 20.5f * u, ox + 81.5f * u, oy + 63.5f * u);
            standNeck.set(ox + 40.5f * u, oy + 65.5f * u, ox + 49.5f * u, oy + 76.5f * u);
            standBase.set(ox + 27f * u, oy + 76f * u, ox + 63f * u, oy + 80.6f * u);

            phoneCutout.set(ox + 65.6f * u, oy + 37.6f * u, ox + 95.4f * u, oy + 82.9f * u);
            phoneBezel.set(ox + 67f * u, oy + 39f * u, ox + 94f * u, oy + 81.5f * u);
            phoneScreen.set(ox + 69.1f * u, oy + 41.1f * u, ox + 91.9f * u, oy + 79.4f * u);
        }

        float risePx = RISE_DP * density;
        layerBounds.set(0f, 0f, w, h);

        // 1. Desktop monitor (appears first, rising from below + fading in)
        if (monitorProgress > 0.001f) {
            float dy = (1f - monitorProgress) * risePx;
            int alpha = Math.round(monitorProgress * 255f);
            int save = (alpha < 255) ? canvas.saveLayerAlpha(layerBounds, alpha) : canvas.save();
            canvas.translate(0f, dy);
            canvas.drawRect(standNeck, bezelPaint);
            canvas.drawRoundRect(standBase, 2.3f * u, 2.3f * u, bezelPaint);
            canvas.drawRoundRect(monitorBezel, 6.2f * u, 6.2f * u, bezelPaint);
            canvas.drawRoundRect(monitorScreen, 3.9f * u, 3.9f * u, screenPaint);
            canvas.restoreToCount(save);
        }

        // 2. Smartphone (appears second, rising from below + fading in over lower-right)
        if (phoneProgress > 0.001f) {
            float dy = (1f - phoneProgress) * risePx;
            int alpha = Math.round(phoneProgress * 255f);
            int save = (alpha < 255) ? canvas.saveLayerAlpha(layerBounds, alpha) : canvas.save();
            canvas.translate(0f, dy);
            canvas.drawRoundRect(phoneCutout, 5.3f * u, 5.3f * u, cutoutPaint);
            canvas.drawRoundRect(phoneBezel, 4.2f * u, 4.2f * u, bezelPaint);
            canvas.drawRoundRect(phoneScreen, 2.4f * u, 2.4f * u, screenPaint);
            canvas.restoreToCount(save);
        }
    }
}
