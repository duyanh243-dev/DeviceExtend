package com.duyanh243.deviceextend;

import android.animation.Animator;
import android.animation.AnimatorListenerAdapter;
import android.animation.ValueAnimator;
import android.app.Activity;
import android.content.res.Configuration;
import android.os.Build;
import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.view.Window;
import android.view.animation.LinearInterpolator;
import android.widget.FrameLayout;
import android.widget.ImageView;

/**
 * Runs the 2.0s Stage 2 splash animation directly on top of MainActivity:
 *   0-260ms   : static DeviceExtend wordmark fades out
 *   160-640ms : desktop monitor rises from below and fades in
 *   480-960ms : smartphone rises from below and fades in
 *   960-1500ms: hold on full assembled logo
 *   1500-2000ms: splash fades out while Home fades in simultaneously
 */
final class SplashAnimator {
    private static final long TOTAL_MS = 2000L;

    private final Activity activity;
    private final View homeContent;
    private final ThemeManager.Palette homePalette;
    private FrameLayout overlay;
    private ValueAnimator animator;
    private boolean finished = false;
    private boolean barsRestored = false;

    SplashAnimator(Activity activity, View homeContent, ThemeManager.Palette homePalette) {
        this.activity = activity;
        this.homeContent = homeContent;
        this.homePalette = homePalette;
    }

    static boolean isSystemSplashDark(Activity activity) {
        if (Build.VERSION.SDK_INT >= 29) {
            int uiMode = activity.getResources().getConfiguration().uiMode
                    & Configuration.UI_MODE_NIGHT_MASK;
            return uiMode == Configuration.UI_MODE_NIGHT_YES;
        }
        return false;
    }

    void start() {
        ViewGroup root = activity.findViewById(android.R.id.content);
        if (!(root instanceof FrameLayout)) return;

        final boolean dark = isSystemSplashDark(activity);
        final int bgColor = dark ? 0xFF111318 : 0xFFF3F5FA;
        final float d = activity.getResources().getDisplayMetrics().density;

        applyBars(bgColor, dark);
        homeContent.setAlpha(0f);

        FrameLayout layer = new FrameLayout(activity);
        layer.setBackgroundColor(bgColor);
        layer.setClickable(true);
        layer.setFocusable(true);
        if (Build.VERSION.SDK_INT >= 21) {
            layer.setElevation(120f * d);
        }

        // Exact same wordmark & dimensions as Stage 1 windowBackground for zero jump
        ImageView wordmark = new ImageView(activity);
        wordmark.setImageResource(dark ? R.drawable.splash_wordmark_dark : R.drawable.splash_wordmark_light);
        wordmark.setScaleType(ImageView.ScaleType.FIT_CENTER);
        layer.addView(wordmark, new FrameLayout.LayoutParams(
                Math.round(280f * d), Math.round(56f * d), Gravity.CENTER));

        SplashLogoView logo = new SplashLogoView(activity, dark, bgColor);
        layer.addView(logo, new FrameLayout.LayoutParams(
                Math.round(140f * d), Math.round(140f * d), Gravity.CENTER));

        ((FrameLayout) root).addView(layer, new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));
        overlay = layer;

        animator = ValueAnimator.ofFloat(0f, 1f);
        animator.setDuration(TOTAL_MS);
        animator.setInterpolator(new LinearInterpolator());
        animator.addUpdateListener(anim -> {
            float t = (float) anim.getAnimatedValue();
            float ms = t * TOTAL_MS;

            // 0-260ms: fade out Stage 1 wordmark
            float wmOut = clamp01(ms / 260f);
            wordmark.setAlpha(1f - easeInOut(wmOut));

            // 160-640ms: monitor rises from bottom & fades in
            float monP = easeOutCubic(clamp01((ms - 160f) / 480f));
            logo.setMonitorProgress(monP);

            // 480-960ms: phone rises from bottom & fades in
            float phoneP = easeOutCubic(clamp01((ms - 480f) / 480f));
            logo.setPhoneProgress(phoneP);

            // 1500-2000ms: crossfade splash out & Home in simultaneously
            if (ms >= 1500f) {
                if (!barsRestored) {
                    barsRestored = true;
                    applyBars(homePalette.background, homePalette.isDark);
                }
                float fade = easeInOut(clamp01((ms - 1500f) / 500f));
                layer.setAlpha(1f - fade);
                homeContent.setAlpha(fade);
            }
        });
        animator.addListener(new AnimatorListenerAdapter() {
            @Override
            public void onAnimationEnd(Animator animation) {
                cleanup();
            }

            @Override
            public void onAnimationCancel(Animator animation) {
                cleanup();
            }
        });
        animator.start();
    }

    void cancel() {
        if (animator != null) {
            animator.cancel();
            animator = null;
        }
        cleanup();
    }

    private void cleanup() {
        if (finished) return;
        finished = true;
        if (!barsRestored) {
            barsRestored = true;
            applyBars(homePalette.background, homePalette.isDark);
        }
        homeContent.setAlpha(1f);
        if (overlay != null && overlay.getParent() instanceof ViewGroup) {
            ((ViewGroup) overlay.getParent()).removeView(overlay);
        }
        overlay = null;
        animator = null;
    }

    @SuppressWarnings("deprecation")
    private void applyBars(int bgColor, boolean dark) {
        Window w = activity.getWindow();
        if (w == null) return;
        w.setStatusBarColor(bgColor);
        int navColor = (Build.VERSION.SDK_INT >= 26 || dark) ? bgColor : 0xFF111318;
        w.setNavigationBarColor(navColor);
        View decor = w.getDecorView();
        if (decor != null) {
            int flags = decor.getSystemUiVisibility();
            if (Build.VERSION.SDK_INT >= 23) {
                if (dark) flags &= ~View.SYSTEM_UI_FLAG_LIGHT_STATUS_BAR;
                else flags |= View.SYSTEM_UI_FLAG_LIGHT_STATUS_BAR;
            }
            if (Build.VERSION.SDK_INT >= 26) {
                if (dark) flags &= ~View.SYSTEM_UI_FLAG_LIGHT_NAVIGATION_BAR;
                else flags |= View.SYSTEM_UI_FLAG_LIGHT_NAVIGATION_BAR;
            }
            decor.setSystemUiVisibility(flags);
        }
    }

    private static float clamp01(float v) {
        return v < 0f ? 0f : (v > 1f ? 1f : v);
    }

    private static float easeOutCubic(float t) {
        float inv = 1f - t;
        return 1f - inv * inv * inv;
    }

    private static float easeInOut(float t) {
        return t * t * (3f - 2f * t);
    }
}
