package com.duyanh243.deviceextend;

import android.app.Activity;
import android.content.Intent;
import android.os.Build;
import android.os.Bundle;
import android.view.View;
import android.view.Window;
import android.widget.ImageView;

/**
 * Stage 1 instant static splash launcher: displays centered "DeviceExtend" text
 * via SplashTheme windowBackground (follows system dark mode on Android 10+,
 * light by default on Android 9 and below), then immediately hands off without
 * transition flicker to MainActivity for Stage 2's 2.0s logo animation.
 */
public class SplashActivity extends Activity {
    @Override
    @SuppressWarnings("deprecation")
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);

        boolean dark = SplashAnimator.isSystemSplashDark(this);
        int bgColor = dark ? 0xFF111318 : 0xFFF3F5FA;
        Window w = getWindow();
        if (w != null) {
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

        setContentView(R.layout.activity_splash);
        findViewById(R.id.splash_root).setBackgroundColor(bgColor);
        ImageView wordmark = findViewById(R.id.splash_wordmark);
        wordmark.setImageResource(dark ? R.drawable.splash_wordmark_dark : R.drawable.splash_wordmark_light);

        Intent intent = new Intent(this, MainActivity.class);
        intent.putExtra(MainActivity.EXTRA_PLAY_SPLASH, true);
        startActivity(intent);
        overridePendingTransition(0, 0);
        finish();
    }
}
