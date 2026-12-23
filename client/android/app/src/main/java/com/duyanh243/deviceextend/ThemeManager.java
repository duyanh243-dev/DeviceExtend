package com.duyanh243.deviceextend;

import android.app.Activity;
import android.app.AlertDialog;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.content.res.ColorStateList;
import android.content.res.Configuration;
import android.graphics.Color;
import android.graphics.PorterDuff;
import android.graphics.drawable.ColorDrawable;
import android.graphics.drawable.Drawable;
import android.graphics.drawable.GradientDrawable;
import android.graphics.drawable.RippleDrawable;
import android.graphics.drawable.StateListDrawable;
import android.os.Build;
import android.os.PowerManager;
import android.view.View;
import android.view.ViewGroup;
import android.view.Window;
import android.widget.Button;
import android.widget.CheckedTextView;
import android.widget.ImageView;
import android.widget.ListView;

final class ThemeManager {

    static final class Palette {
        final boolean isDark;
        final int background;
        final int surfaceContainer;
        final int surfaceContainerHigh;
        final int surfaceContainerHighest;
        final int primary;
        final int onPrimary;
        final int primaryContainer;
        final int onPrimaryContainer;
        final int onSurface;
        final int onSurfaceVariant;
        final int outline;
        final int outlineVariant;
        final int divider;
        final int ripple;
        final int hover;
        final int focus;
        final int primaryRipple;
        final int primaryHover;
        final int switchTrackOff;
        final int switchBorderOff;
        final int switchThumbOff;

        Palette(boolean isDark,
                int background,
                int surfaceContainer,
                int surfaceContainerHigh,
                int surfaceContainerHighest,
                int primary,
                int onPrimary,
                int primaryContainer,
                int onPrimaryContainer,
                int onSurface,
                int onSurfaceVariant,
                int outline,
                int outlineVariant,
                int divider,
                int switchTrackOff,
                int switchBorderOff,
                int switchThumbOff) {
            this.isDark = isDark;
            this.background = background;
            this.surfaceContainer = surfaceContainer;
            this.surfaceContainerHigh = surfaceContainerHigh;
            this.surfaceContainerHighest = surfaceContainerHighest;
            this.primary = primary;
            this.onPrimary = onPrimary;
            this.primaryContainer = primaryContainer;
            this.onPrimaryContainer = onPrimaryContainer;
            this.onSurface = onSurface;
            this.onSurfaceVariant = onSurfaceVariant;
            this.outline = outline;
            this.outlineVariant = outlineVariant;
            this.divider = divider;
            this.switchTrackOff = switchTrackOff;
            this.switchBorderOff = switchBorderOff;
            this.switchThumbOff = switchThumbOff;

            int base = onSurface;
            this.ripple = withAlpha(base, isDark ? 0x26 : 0x1A);
            this.hover = withAlpha(base, isDark ? 0x14 : 0x0F);
            this.focus = withAlpha(base, isDark ? 0x1C : 0x14);
            this.primaryRipple = withAlpha(primary, isDark ? 0x2E : 0x24);
            this.primaryHover = withAlpha(primary, isDark ? 0x18 : 0x12);
        }
    }

    private ThemeManager() {}

    static boolean isDarkMode(Context c) {
        int mode = AppSettings.getThemeMode(c);
        if (mode == AppSettings.THEME_LIGHT) return false;
        if (mode == AppSettings.THEME_DARK) return true;
        if (Build.VERSION.SDK_INT >= 29) {
            int uiMode = c.getResources().getConfiguration().uiMode & Configuration.UI_MODE_NIGHT_MASK;
            return uiMode == Configuration.UI_MODE_NIGHT_YES;
        }
        PowerManager pm = (PowerManager) c.getSystemService(Context.POWER_SERVICE);
        return pm != null && pm.isPowerSaveMode();
    }

    static int themeLabelRes(int mode) {
        if (mode == AppSettings.THEME_LIGHT) return R.string.theme_light;
        if (mode == AppSettings.THEME_DARK) return R.string.theme_dark;
        return R.string.theme_system;
    }

    static Palette getPalette(Context c) {
        boolean dark = isDarkMode(c);
        if (dark) {
            int primary = systemColor(c, "system_accent1_200", 0xFF6CD3F3);
            int onPrimary = systemColor(c, "system_accent1_800", 0xFF003544);
            int primaryContainer = systemColor(c, "system_accent1_700", 0xFF004E62);
            int onPrimaryContainer = systemColor(c, "system_accent1_100", 0xFFBEEFFF);
            return new Palette(
                    true,
                    0xFF111318,
                    0xFF1E2025,
                    0xFF282A30,
                    0xFF33353C,
                    primary,
                    onPrimary,
                    primaryContainer,
                    onPrimaryContainer,
                    0xFFE3E2E6,
                    0xFFC4C6CF,
                    0xFF8E9099,
                    0xFF44474E,
                    0xFF33353C,
                    0xFF33353C,
                    0xFF8E9099,
                    0xFF8E9099
            );
        } else {
            int primary = systemColor(c, "system_accent1_600", 0xFF006684);
            int onPrimary = systemColor(c, "system_accent1_0", 0xFFFFFFFF);
            int primaryContainer = systemColor(c, "system_accent1_100", 0xFFBEEFFF);
            int onPrimaryContainer = systemColor(c, "system_accent1_900", 0xFF001F2A);
            return new Palette(
                    false,
                    0xFFF3F5FA,
                    0xFFFFFFFF,
                    0xFFE9ECF3,
                    0xFFDDE1EA,
                    primary,
                    onPrimary,
                    primaryContainer,
                    onPrimaryContainer,
                    0xFF191C20,
                    0xFF44474F,
                    0xFF74777F,
                    0xFFC4C6CF,
                    0xFFE1E3EC,
                    0xFFE5E8F0,
                    0xFF74777F,
                    0xFF74777F
            );
        }
    }

    @SuppressWarnings("deprecation")
    private static int systemColor(Context c, String name, int fallback) {
        if (Build.VERSION.SDK_INT < 31) return fallback;
        try {
            int id = c.getResources().getIdentifier(name, "color", "android");
            if (id != 0) {
                return c.getResources().getColor(id);
            }
        } catch (RuntimeException ignored) {
        }
        return fallback;
    }

    @SuppressWarnings("deprecation")
    static Palette applyActivityTheme(Activity a) {
        Palette p = getPalette(a);
        a.setTheme(p.isDark ? R.style.AppTheme : R.style.AppThemeLight);
        Window w = a.getWindow();
        if (w != null) {
            w.setBackgroundDrawable(new ColorDrawable(p.background));
            w.setStatusBarColor(p.background);
            int navColor = (Build.VERSION.SDK_INT >= 26 || p.isDark) ? p.background : 0xFF111318;
            w.setNavigationBarColor(navColor);
            View decor = w.getDecorView();
            if (decor != null) {
                int flags = decor.getSystemUiVisibility();
                if (Build.VERSION.SDK_INT >= 23) {
                    if (p.isDark) flags &= ~View.SYSTEM_UI_FLAG_LIGHT_STATUS_BAR;
                    else flags |= View.SYSTEM_UI_FLAG_LIGHT_STATUS_BAR;
                }
                if (Build.VERSION.SDK_INT >= 26) {
                    if (p.isDark) flags &= ~View.SYSTEM_UI_FLAG_LIGHT_NAVIGATION_BAR;
                    else flags |= View.SYSTEM_UI_FLAG_LIGHT_NAVIGATION_BAR;
                }
                decor.setSystemUiVisibility(flags);
            }
        }
        return p;
    }

    static BroadcastReceiver registerPowerSaveWatcher(final Activity a, final boolean currentDark) {
        if (Build.VERSION.SDK_INT >= 29) return null;
        BroadcastReceiver receiver = new BroadcastReceiver() {
            @Override
            public void onReceive(Context context, Intent intent) {
                if (AppSettings.getThemeMode(a) == AppSettings.THEME_SYSTEM
                        && isDarkMode(a) != currentDark
                        && !a.isFinishing()) {
                    a.recreate();
                }
            }
        };
        a.registerReceiver(receiver, new IntentFilter(PowerManager.ACTION_POWER_SAVE_MODE_CHANGED));
        return receiver;
    }

    static void unregisterPowerSaveWatcher(Activity a, BroadcastReceiver receiver) {
        if (receiver == null) return;
        try {
            a.unregisterReceiver(receiver);
        } catch (IllegalArgumentException ignored) {
        }
    }

    static int withAlpha(int color, int alpha) {
        return (color & 0x00FFFFFF) | ((alpha & 0xFF) << 24);
    }

    static void tintIcon(ImageView view, int color) {
        if (view != null) {
            view.setColorFilter(color, PorterDuff.Mode.SRC_IN);
        }
    }

    static void applySwitchColors(M3SwitchView sw, Palette p) {
        if (sw != null) {
            sw.applyColors(p.primary, p.switchTrackOff, p.switchBorderOff, p.onPrimary, p.switchThumbOff);
        }
    }

    static int dialogThemeRes(Palette p) {
        return p.isDark ? R.style.M3AlertDialog : R.style.M3AlertDialogLight;
    }

    static void styleDialog(AlertDialog dialog, Palette p) {
        if (dialog == null) return;
        Window w = dialog.getWindow();
        if (w != null) {
            float d = dialog.getContext().getResources().getDisplayMetrics().density;
            w.setBackgroundDrawable(dialogBg(p, d));
        }
        int[] btns = { AlertDialog.BUTTON_POSITIVE, AlertDialog.BUTTON_NEGATIVE, AlertDialog.BUTTON_NEUTRAL };
        for (int which : btns) {
            Button b = dialog.getButton(which);
            if (b != null) {
                b.setTextColor(p.primary);
                b.setAllCaps(false);
            }
        }
        ListView lv = dialog.getListView();
        if (lv != null) {
            final ColorStateList radioTint = new ColorStateList(
                    new int[][] {
                            new int[] { android.R.attr.state_checked },
                            new int[] {}
                    },
                    new int[] { p.primary, p.onSurfaceVariant }
            );
            lv.setOnHierarchyChangeListener(new ViewGroup.OnHierarchyChangeListener() {
                @Override
                public void onChildViewAdded(View parent, View child) {
                    if (child instanceof CheckedTextView) {
                        CheckedTextView ctv = (CheckedTextView) child;
                        ctv.setCheckMarkTintList(radioTint);
                        ctv.setTextColor(p.onSurface);
                    }
                }

                @Override
                public void onChildViewRemoved(View parent, View child) {}
            });
            for (int i = 0; i < lv.getChildCount(); i++) {
                View child = lv.getChildAt(i);
                if (child instanceof CheckedTextView) {
                    CheckedTextView ctv = (CheckedTextView) child;
                    ctv.setCheckMarkTintList(radioTint);
                    ctv.setTextColor(p.onSurface);
                }
            }
        }
    }

    static GradientDrawable cardBg(Palette p, float d) {
        GradientDrawable g = new GradientDrawable();
        g.setColor(p.surfaceContainer);
        g.setCornerRadius(20f * d);
        return g;
    }

    static Drawable mainSwitchBarBg(Palette p, float d, boolean active) {
        float r = 28f * d;
        int base = active ? p.primaryContainer : p.surfaceContainerHigh;
        int rippleColor = active ? withAlpha(p.onPrimaryContainer, 0x26) : p.ripple;
        int hoverColor = active ? withAlpha(p.onPrimaryContainer, 0x14) : p.hover;
        int focusColor = active ? withAlpha(p.onPrimaryContainer, 0x1C) : p.focus;
        GradientDrawable mask = roundedRect(Color.WHITE, r, r, r, r, 0, 0);
        StateListDrawable content = new StateListDrawable();
        content.addState(new int[] { android.R.attr.state_hovered }, roundedRect(blend(base, hoverColor), r, r, r, r, 0, 0));
        content.addState(new int[] { android.R.attr.state_focused }, roundedRect(blend(base, focusColor), r, r, r, r, 0, 0));
        content.addState(new int[] {}, roundedRect(base, r, r, r, r, 0, 0));
        return new RippleDrawable(ColorStateList.valueOf(rippleColor), content, mask);
    }

    static GradientDrawable dialogBg(Palette p, float d) {
        GradientDrawable g = new GradientDrawable();
        g.setColor(p.surfaceContainerHigh);
        g.setCornerRadius(28f * d);
        return g;
    }

    static GradientDrawable badgeBg(Palette p, float d) {
        GradientDrawable g = new GradientDrawable();
        g.setColor(p.surfaceContainerHigh);
        g.setStroke(Math.max(1, Math.round(d)), p.outlineVariant);
        g.setCornerRadius(100f * d);
        return g;
    }

    static Drawable circleButtonBg(Palette p) {
        GradientDrawable mask = new GradientDrawable();
        mask.setShape(GradientDrawable.OVAL);
        mask.setColor(Color.WHITE);

        StateListDrawable content = new StateListDrawable();
        content.addState(new int[] { android.R.attr.state_pressed }, oval(p.ripple));
        content.addState(new int[] { android.R.attr.state_hovered }, oval(p.hover));
        content.addState(new int[] { android.R.attr.state_focused }, oval(p.focus));
        content.addState(new int[] {}, oval(Color.TRANSPARENT));

        return new RippleDrawable(ColorStateList.valueOf(p.ripple), content, mask);
    }

    static Drawable tonalIconButtonBg(Palette p, float d) {
        float r = 16f * d;
        GradientDrawable mask = roundedRect(Color.WHITE, r, r, r, r, 0, 0);
        StateListDrawable content = new StateListDrawable();
        content.addState(new int[] { android.R.attr.state_hovered }, roundedRect(blend(p.surfaceContainerHigh, p.hover), r, r, r, r, 0, 0));
        content.addState(new int[] { android.R.attr.state_focused }, roundedRect(blend(p.surfaceContainerHigh, p.focus), r, r, r, r, 0, 0));
        content.addState(new int[] {}, roundedRect(p.surfaceContainerHigh, r, r, r, r, 0, 0));
        return new RippleDrawable(ColorStateList.valueOf(p.ripple), content, mask);
    }

    static Drawable pillButtonBg(Palette p, float d) {
        float r = 25f * d;
        GradientDrawable mask = roundedRect(Color.WHITE, r, r, r, r, 0, 0);
        StateListDrawable content = new StateListDrawable();
        content.addState(new int[] { android.R.attr.state_hovered }, roundedRect(blend(p.primary, withAlpha(p.onPrimary, 0x1F)), r, r, r, r, 0, 0));
        content.addState(new int[] { android.R.attr.state_focused }, roundedRect(blend(p.primary, withAlpha(p.onPrimary, 0x26)), r, r, r, r, 0, 0));
        content.addState(new int[] {}, roundedRect(p.primary, r, r, r, r, 0, 0));
        return new RippleDrawable(ColorStateList.valueOf(withAlpha(p.onPrimary, 0x33)), content, mask);
    }

    static Drawable inputBg(Palette p, float d) {
        float r = 16f * d;
        int strokeNormal = Math.max(1, Math.round(d));
        int strokeFocus = Math.max(2, Math.round(2f * d));
        StateListDrawable sl = new StateListDrawable();
        sl.addState(new int[] { android.R.attr.state_focused },
                roundedRect(p.surfaceContainerHigh, r, r, r, r, strokeFocus, p.primary));
        sl.addState(new int[] {},
                roundedRect(p.surfaceContainer, r, r, r, r, strokeNormal, p.outlineVariant));
        return sl;
    }

    static Drawable serverRowBg(Palette p, float d) {
        float r = 16f * d;
        int stroke = Math.max(1, Math.round(d));
        GradientDrawable mask = roundedRect(Color.WHITE, r, r, r, r, 0, 0);
        StateListDrawable sl = new StateListDrawable();
        sl.addState(new int[] { android.R.attr.state_focused },
                roundedRect(p.surfaceContainerHigh, r, r, r, r, stroke, p.primary));
        sl.addState(new int[] { android.R.attr.state_hovered },
                roundedRect(p.surfaceContainerHigh, r, r, r, r, stroke, p.outlineVariant));
        sl.addState(new int[] { android.R.attr.state_pressed },
                roundedRect(p.surfaceContainerHigh, r, r, r, r, stroke, p.outlineVariant));
        sl.addState(new int[] {},
                roundedRect(p.surfaceContainer, r, r, r, r, stroke, p.outlineVariant));
        return new RippleDrawable(ColorStateList.valueOf(p.primaryRipple), sl, mask);
    }

    static Drawable rowBg(Palette p, float d, float topRadiusDp, float bottomRadiusDp) {
        float tr = topRadiusDp * d;
        float br = bottomRadiusDp * d;
        GradientDrawable mask = roundedRect(Color.WHITE, tr, tr, br, br, 0, 0);
        StateListDrawable content = new StateListDrawable();
        content.addState(new int[] { android.R.attr.state_hovered }, roundedRect(p.hover, tr, tr, br, br, 0, 0));
        content.addState(new int[] { android.R.attr.state_focused }, roundedRect(p.focus, tr, tr, br, br, 0, 0));
        content.addState(new int[] {}, roundedRect(Color.TRANSPARENT, tr, tr, br, br, 0, 0));
        return new RippleDrawable(ColorStateList.valueOf(p.ripple), content, mask);
    }

    static Drawable linkRipple(Palette p, float d) {
        float r = 8f * d;
        GradientDrawable mask = roundedRect(Color.WHITE, r, r, r, r, 0, 0);
        StateListDrawable content = new StateListDrawable();
        content.addState(new int[] { android.R.attr.state_hovered }, roundedRect(p.primaryHover, r, r, r, r, 0, 0));
        content.addState(new int[] { android.R.attr.state_focused }, roundedRect(p.primaryHover, r, r, r, r, 0, 0));
        content.addState(new int[] {}, roundedRect(Color.TRANSPARENT, r, r, r, r, 0, 0));
        return new RippleDrawable(ColorStateList.valueOf(p.primaryRipple), content, mask);
    }

    private static GradientDrawable oval(int color) {
        GradientDrawable g = new GradientDrawable();
        g.setShape(GradientDrawable.OVAL);
        g.setColor(color);
        return g;
    }

    private static GradientDrawable roundedRect(int color, float tl, float tr, float br, float bl,
                                                int strokeWidth, int strokeColor) {
        GradientDrawable g = new GradientDrawable();
        g.setShape(GradientDrawable.RECTANGLE);
        g.setColor(color);
        g.setCornerRadii(new float[] { tl, tl, tr, tr, br, br, bl, bl });
        if (strokeWidth > 0) g.setStroke(strokeWidth, strokeColor);
        return g;
    }

    private static int blend(int base, int overlay) {
        float a = Color.alpha(overlay) / 255f;
        int r = Math.round(Color.red(base) * (1f - a) + Color.red(overlay) * a);
        int g = Math.round(Color.green(base) * (1f - a) + Color.green(overlay) * a);
        int b = Math.round(Color.blue(base) * (1f - a) + Color.blue(overlay) * a);
        return Color.rgb(r, g, b);
    }
}
