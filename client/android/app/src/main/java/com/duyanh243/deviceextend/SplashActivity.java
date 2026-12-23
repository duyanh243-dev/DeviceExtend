package com.duyanh243.deviceextend;

import android.app.Activity;
import android.content.Intent;
import android.content.res.Configuration;
import android.graphics.drawable.ColorDrawable;
import android.os.Build;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.view.View;
import android.view.Window;
import android.widget.ImageView;

public class SplashActivity extends Activity {
    private static final long SPLASH_DELAY_MS = 700;

    private final Handler handler = new Handler(Looper.getMainLooper());
    private final Runnable launchMain = () -> {
        if (isFinishing()) return;
        startActivity(new Intent(SplashActivity.this, MainActivity.class));
        overridePendingTransition(android.R.anim.fade_in, android.R.anim.fade_out);
        finish();
    };

    @Override
    @SuppressWarnings("deprecation")
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);

        boolean dark = false;
        if (Build.VERSION.SDK_INT >= 29) {
            int uiMode = getResources().getConfiguration().uiMode & Configuration.UI_MODE_NIGHT_MASK;
            dark = uiMode == Configuration.UI_MODE_NIGHT_YES;
        }

        int bgColor = dark ? 0xFF111318 : 0xFFF3F5FA;
        Window w = getWindow();
        if (w != null) {
            w.setBackgroundDrawable(new ColorDrawable(bgColor));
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
        ImageView logo = findViewById(R.id.splash_logo);
        logo.setImageResource(dark ? R.drawable.home_logo_dark : R.drawable.home_logo_light);

        handler.postDelayed(launchMain, SPLASH_DELAY_MS);
    }

    @Override
    protected void onDestroy() {
        handler.removeCallbacks(launchMain);
        super.onDestroy();
    }
}
