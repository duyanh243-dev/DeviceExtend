package com.duyanh243.deviceextend;

import android.app.Activity;
import android.graphics.drawable.GradientDrawable;
import android.os.Handler;
import android.os.Looper;
import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.view.animation.AccelerateInterpolator;
import android.view.animation.DecelerateInterpolator;
import android.widget.FrameLayout;
import android.widget.TextView;

/**
 * In-app bottom toast banner with smooth fade-in and fade-out animations
 * (reliable across Android 6.0+ ROMs where system Toast animations vary).
 */
final class FadeToast {
    private static final int TAG_KEY = 0x5F465453;
    private static final long FADE_IN_MS = 220L;
    private static final long HOLD_MS = 2400L;
    private static final long FADE_OUT_MS = 320L;

    private static final Handler MAIN = new Handler(Looper.getMainLooper());
    private static Runnable pendingHide;

    private FadeToast() {}

    static void show(Activity activity, ThemeManager.Palette palette, CharSequence message) {
        if (activity == null || activity.isFinishing() || message == null) return;
        ViewGroup root = activity.findViewById(android.R.id.content);
        if (!(root instanceof FrameLayout)) return;
        FrameLayout container = (FrameLayout) root;

        float d = activity.getResources().getDisplayMetrics().density;
        TextView view = findOrCreate(container, activity, d);
        view.setText(message);

        GradientDrawable bg = new GradientDrawable();
        bg.setCornerRadius(100f * d);
        if (palette != null && palette.isDark) {
            bg.setColor(0xF2282A30);
            bg.setStroke(Math.max(1, Math.round(d)), 0xFF44474E);
            view.setTextColor(0xFFE3E2E6);
        } else {
            bg.setColor(0xEB191C20);
            bg.setStroke(Math.max(1, Math.round(d)), 0x33191C20);
            view.setTextColor(0xFFF3F5FA);
        }
        view.setBackground(bg);

        if (pendingHide != null) {
            MAIN.removeCallbacks(pendingHide);
            pendingHide = null;
        }
        view.animate().cancel();
        view.bringToFront();

        if (view.getVisibility() != View.VISIBLE) {
            view.setAlpha(0f);
            view.setTranslationY(10f * d);
            view.setVisibility(View.VISIBLE);
        }

        view.animate()
                .alpha(1f)
                .translationY(0f)
                .setDuration(FADE_IN_MS)
                .setInterpolator(new DecelerateInterpolator())
                .withEndAction(() -> {
                    final TextView target = view;
                    pendingHide = () -> target.animate()
                            .alpha(0f)
                            .translationY(6f * d)
                            .setDuration(FADE_OUT_MS)
                            .setInterpolator(new AccelerateInterpolator())
                            .withEndAction(() -> target.setVisibility(View.GONE))
                            .start();
                    MAIN.postDelayed(pendingHide, HOLD_MS);
                })
                .start();
    }

    static void clear(Activity activity) {
        if (activity == null) return;
        ViewGroup root = activity.findViewById(android.R.id.content);
        if (!(root instanceof FrameLayout)) return;
        FrameLayout container = (FrameLayout) root;
        for (int i = container.getChildCount() - 1; i >= 0; i--) {
            View child = container.getChildAt(i);
            if (child instanceof TextView && Integer.valueOf(TAG_KEY).equals(child.getTag())) {
                if (pendingHide != null) {
                    MAIN.removeCallbacks(pendingHide);
                    pendingHide = null;
                }
                child.animate().cancel();
                child.setVisibility(View.GONE);
                break;
            }
        }
    }

    private static TextView findOrCreate(FrameLayout container, Activity activity, float d) {
        for (int i = container.getChildCount() - 1; i >= 0; i--) {
            View child = container.getChildAt(i);
            if (child instanceof TextView && Integer.valueOf(TAG_KEY).equals(child.getTag())) {
                return (TextView) child;
            }
        }
        TextView tv = new TextView(activity);
        tv.setTag(TAG_KEY);
        tv.setTextSize(13f);
        tv.setGravity(Gravity.CENTER);
        tv.setClickable(false);
        tv.setFocusable(false);
        tv.setVisibility(View.GONE);
        int padH = Math.round(18f * d);
        int padV = Math.round(10f * d);
        tv.setPadding(padH, padV, padH, padV);
        if (android.os.Build.VERSION.SDK_INT >= 21) {
            tv.setElevation(8f * d);
        }
        FrameLayout.LayoutParams lp = new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT,
                ViewGroup.LayoutParams.WRAP_CONTENT,
                Gravity.BOTTOM | Gravity.CENTER_HORIZONTAL
        );
        lp.bottomMargin = Math.round(28f * d);
        lp.leftMargin = Math.round(24f * d);
        lp.rightMargin = Math.round(24f * d);
        container.addView(tv, lp);
        return tv;
    }
}
