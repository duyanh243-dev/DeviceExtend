package com.duyanh243.deviceextend;

import android.app.Activity;
import android.content.pm.ActivityInfo;
import android.content.res.Configuration;
import android.graphics.Color;
import android.os.Build;
import android.os.Handler;
import android.os.Looper;
import android.provider.Settings;
import android.view.OrientationEventListener;
import android.view.Surface;
import android.view.View;
import android.view.ViewGroup;
import android.view.ViewTreeObserver;
import android.view.Window;
import android.view.WindowManager;
import android.view.animation.AccelerateInterpolator;
import android.view.animation.DecelerateInterpolator;
import android.widget.FrameLayout;

/**
 * Adds a smooth fade-to-black -> rotate & relayout underneath -> fade-back-in
 * transition across Android 6.0+ (API 23+).
 *
 * Waits for the window's actual rotated dimensions, completed measure/layout
 * passes, and consecutive stable animation frames before fading back in so the
 * user never sees the screen stretching or snapping into place.
 */
final class RotationFadeController {
    enum Mode {
        /** Follows system auto-rotate (portrait, landscape, reverse landscape). */
        SYSTEM_FOLLOW,
        /** Stream fullscreen with auto-rotate sync (all 4 orientations). */
        FULL_ALL,
        /** Stream fullscreen locked to landscape sides only. */
        LANDSCAPE_ONLY
    }

    interface ReadyCheck {
        boolean isReady();
    }

    private static final long DEBOUNCE_MS = 140L;
    private static final long FADE_OUT_MS = 180L;
    private static final long FADE_IN_MS = 240L;
    private static final long SETTLE_UI_MS = 80L;
    private static final long SETTLE_STREAM_MS = 200L;
    private static final long MAX_WAIT_FOR_LAYOUT_MS = 450L;
    private static final int REQUIRED_STABLE_FRAMES = 3;
    private static final int ANGLE_MARGIN = 25;

    private final Activity activity;
    private final Mode mode;
    private final Handler handler = new Handler(Looper.getMainLooper());
    private final long settleDelayMs;

    private View overlay;
    private ViewGroup observedRoot;
    private OrientationEventListener sensorListener;
    private ViewTreeObserver.OnGlobalLayoutListener layoutListener;
    private ReadyCheck readyCheck;
    private long customMaxWaitMs = MAX_WAIT_FOR_LAYOUT_MS;

    private boolean naturalPortrait = true;
    private int lastConfigRotation = -1;
    private int currentLockedRotation = -1;
    private int pendingSensorRotation = -1;

    private boolean active = false;
    private boolean transitioning = false;
    private boolean waitingForReveal = false;
    private boolean awaitingConfigChange = false;
    private int targetRotation = -1;
    private boolean expectDimensionFlip = false;
    private boolean expectLandscape = false;
    private int preRotateW = 0;
    private int preRotateH = 0;
    private int stableW = -1;
    private int stableH = -1;
    private int stableFrameCount = 0;
    private boolean frameProbeScheduled = false;

    private final Runnable debounceRotate = new Runnable() {
        @Override
        public void run() {
            if (!active || transitioning) return;
            int target = pendingSensorRotation;
            if (target < 0 || target == getDisplayRotation()) return;
            if (!canControlRotation() || !isTargetAllowed(target)) return;
            beginFadeAndRotate(target);
        }
    };

    private final Runnable safetyFadeIn = () -> {
        if (!active || !waitingForReveal) return;
        stopWaitingForLayout();
        scheduleFadeInAfterSettle();
    };

    private final Runnable startFadeInTask = this::fadeInNow;

    private final Runnable stabilityFrameCheck = new Runnable() {
        @Override
        public void run() {
            frameProbeScheduled = false;
            if (!active || !waitingForReveal) return;
            ViewGroup root = getContentRoot();
            if (root == null) {
                scheduleFadeInAfterSettle();
                return;
            }
            if (!isRotatedLayoutReady(root)) {
                stableFrameCount = 0;
                stableW = -1;
                stableH = -1;
                return;
            }
            int w = root.getWidth();
            int h = root.getHeight();
            if (w == stableW && h == stableH && !root.isLayoutRequested()) {
                stableFrameCount++;
                if (stableFrameCount >= REQUIRED_STABLE_FRAMES) {
                    stopWaitingForLayout();
                    scheduleFadeInAfterSettle();
                    return;
                }
            } else {
                stableW = w;
                stableH = h;
                stableFrameCount = 0;
            }
            requestNextStabilityFrame(root);
        }
    };

    RotationFadeController(Activity activity, Mode mode) {
        this.activity = activity;
        this.mode = mode;
        this.settleDelayMs = (mode == Mode.SYSTEM_FOLLOW) ? SETTLE_UI_MS : SETTLE_STREAM_MS;
        applyJumpcutHint();
        detectNaturalOrientation();
        lastConfigRotation = getDisplayRotation();
        initSensorListener();
    }

    void setReadyCheck(ReadyCheck check, long maxWaitMs) {
        this.readyCheck = check;
        this.customMaxWaitMs = maxWaitMs > 0 ? maxWaitMs : MAX_WAIT_FOR_LAYOUT_MS;
    }

    void notifyContentReady() {
        if (!active || !waitingForReveal) return;
        checkLayoutAndQueueStabilityFrame();
    }

    void releaseHoldNow() {
        if (!active || !waitingForReveal) return;
        stopWaitingForLayout();
        scheduleFadeInAfterSettle();
    }

    private void applyJumpcutHint() {
        Window w = activity.getWindow();
        if (w == null) return;
        WindowManager.LayoutParams lp = w.getAttributes();
        if (lp != null && lp.rotationAnimation != WindowManager.LayoutParams.ROTATION_ANIMATION_JUMPCUT) {
            lp.rotationAnimation = WindowManager.LayoutParams.ROTATION_ANIMATION_JUMPCUT;
            w.setAttributes(lp);
        }
    }

    private void detectNaturalOrientation() {
        int rot = getDisplayRotation();
        int orient = activity.getResources().getConfiguration().orientation;
        if ((rot == Surface.ROTATION_0 || rot == Surface.ROTATION_180) && orient == Configuration.ORIENTATION_LANDSCAPE) {
            naturalPortrait = false;
        } else if ((rot == Surface.ROTATION_90 || rot == Surface.ROTATION_270) && orient == Configuration.ORIENTATION_PORTRAIT) {
            naturalPortrait = false;
        } else {
            naturalPortrait = true;
        }
    }

    private void initSensorListener() {
        sensorListener = new OrientationEventListener(activity) {
            @Override
            public void onOrientationChanged(int degrees) {
                if (!active || degrees == OrientationEventListener.ORIENTATION_UNKNOWN) return;
                int target = degreesToSurfaceRotation(degrees);
                if (target < 0) {
                    pendingSensorRotation = -1;
                    handler.removeCallbacks(debounceRotate);
                    return;
                }
                if (target == getDisplayRotation() || !isTargetAllowed(target)) {
                    pendingSensorRotation = -1;
                    handler.removeCallbacks(debounceRotate);
                    return;
                }
                if (transitioning) return;
                if (!canControlRotation()) return;
                if (target != pendingSensorRotation) {
                    pendingSensorRotation = target;
                    handler.removeCallbacks(debounceRotate);
                    handler.postDelayed(debounceRotate, DEBOUNCE_MS);
                }
            }
        };
    }

    void onResume() {
        active = true;
        applyJumpcutHint();
        int currentRot = getDisplayRotation();
        lastConfigRotation = currentRot;
        ensureOverlay();

        if (canUseSensor()) {
            if (mode == Mode.LANDSCAPE_ONLY) {
                if (isLandscapeRotation(currentRot)) {
                    lockToRotation(currentRot);
                } else {
                    currentLockedRotation = -1;
                }
            } else {
                lockToRotation(currentRot);
            }
            sensorListener.enable();
        } else {
            currentLockedRotation = -1;
        }
    }

    void onPause() {
        active = false;
        pendingSensorRotation = -1;
        if (sensorListener != null) sensorListener.disable();
        stopWaitingForLayout();
        handler.removeCallbacks(debounceRotate);
        handler.removeCallbacks(startFadeInTask);
        transitioning = false;
        awaitingConfigChange = false;
        if (overlay != null) {
            overlay.animate().cancel();
            overlay.setAlpha(0f);
            overlay.setVisibility(View.GONE);
            overlay.setClickable(false);
        }
    }

    void onDestroy() {
        onPause();
        if (overlay != null && overlay.getParent() instanceof ViewGroup) {
            ((ViewGroup) overlay.getParent()).removeView(overlay);
        }
        overlay = null;
        sensorListener = null;
    }

    void onConfigurationChanged(Configuration newConfig) {
        int newRot = getDisplayRotation();
        if (transitioning && awaitingConfigChange) {
            awaitingConfigChange = false;
            lastConfigRotation = newRot;
            // Keep waiting until the actual view tree finishes resizing and stabilizes
            checkLayoutAndQueueStabilityFrame();
            return;
        }
        if (newRot != lastConfigRotation) {
            int oldRot = lastConfigRotation;
            lastConfigRotation = newRot;
            if (mode == Mode.LANDSCAPE_ONLY && canUseSensor() && isLandscapeRotation(newRot)) {
                currentLockedRotation = newRot;
                activity.setRequestedOrientation(surfaceRotationToActivityOrientation(newRot));
            }
            if (active && !transitioning) {
                revealFromBlack(oldRot, newRot);
            }
        }
    }

    private void beginFadeAndRotate(final int nextRot) {
        final View veil = ensureOverlay();
        if (veil == null) {
            lockToRotation(nextRot);
            return;
        }
        final int oldRot = getDisplayRotation();
        ViewGroup root = getContentRoot();
        preRotateW = root != null ? root.getWidth() : 0;
        preRotateH = root != null ? root.getHeight() : 0;
        targetRotation = nextRot;
        expectLandscape = isLandscapeRotation(nextRot);
        expectDimensionFlip = (isLandscapeRotation(oldRot) != expectLandscape);

        transitioning = true;
        awaitingConfigChange = false;
        waitingForReveal = false;
        pendingSensorRotation = -1;
        stopWaitingForLayout();
        handler.removeCallbacks(debounceRotate);
        handler.removeCallbacks(startFadeInTask);

        veil.animate().cancel();
        veil.bringToFront();
        veil.setClickable(true);
        if (veil.getVisibility() != View.VISIBLE) {
            veil.setAlpha(0f);
            veil.setVisibility(View.VISIBLE);
        }

        veil.animate()
                .alpha(1f)
                .setDuration(FADE_OUT_MS)
                .setInterpolator(new AccelerateInterpolator())
                .withEndAction(() -> {
                    if (!active || activity.isFinishing()) return;
                    applyJumpcutHint();
                    awaitingConfigChange = true;
                    beginWaitingForLayout();
                    lockToRotation(nextRot);
                })
                .start();
    }

    private void revealFromBlack(int oldRot, int newRot) {
        final View veil = ensureOverlay();
        if (veil == null) return;
        preRotateW = 0;
        preRotateH = 0;
        targetRotation = newRot;
        expectLandscape = isLandscapeRotation(newRot);
        expectDimensionFlip = (oldRot >= 0 && isLandscapeRotation(oldRot) != expectLandscape);

        transitioning = true;
        awaitingConfigChange = false;
        stopWaitingForLayout();
        handler.removeCallbacks(startFadeInTask);

        veil.animate().cancel();
        veil.bringToFront();
        veil.setClickable(true);
        veil.setAlpha(1f);
        veil.setVisibility(View.VISIBLE);
        beginWaitingForLayout();
        checkLayoutAndQueueStabilityFrame();
    }

    private void beginWaitingForLayout() {
        stopWaitingForLayout();
        waitingForReveal = true;
        stableW = -1;
        stableH = -1;
        stableFrameCount = 0;

        final ViewGroup root = getContentRoot();
        if (root != null) {
            observedRoot = root;
            layoutListener = () -> {
                if (!active || !waitingForReveal) return;
                checkLayoutAndQueueStabilityFrame();
            };
            root.getViewTreeObserver().addOnGlobalLayoutListener(layoutListener);
        }
        handler.postDelayed(safetyFadeIn, customMaxWaitMs);
    }

    private void checkLayoutAndQueueStabilityFrame() {
        if (!active || !waitingForReveal) return;
        ViewGroup root = getContentRoot();
        if (root == null) return;
        if (isRotatedLayoutReady(root)) {
            requestNextStabilityFrame(root);
        }
    }

    private void requestNextStabilityFrame(ViewGroup root) {
        if (frameProbeScheduled) return;
        frameProbeScheduled = true;
        if (Build.VERSION.SDK_INT >= 16) {
            root.postOnAnimation(stabilityFrameCheck);
        } else {
            handler.postDelayed(stabilityFrameCheck, 16L);
        }
    }

    private boolean isRotatedLayoutReady(ViewGroup root) {
        int w = root.getWidth();
        int h = root.getHeight();
        if (w <= 0 || h <= 0) return false;
        if (targetRotation >= 0 && getDisplayRotation() != targetRotation) return false;
        if (awaitingConfigChange) return false;
        if (expectDimensionFlip) {
            boolean matchesOrientation = expectLandscape ? (w > h) : (h > w);
            if (!matchesOrientation) return false;
            if (preRotateW > 0 && preRotateH > 0 && w == preRotateW && h == preRotateH) return false;
        }
        if (root.isLayoutRequested()) return false;
        if (readyCheck != null && !readyCheck.isReady()) return false;
        return true;
    }

    private void stopWaitingForLayout() {
        waitingForReveal = false;
        frameProbeScheduled = false;
        handler.removeCallbacks(safetyFadeIn);
        handler.removeCallbacks(stabilityFrameCheck);
        if (observedRoot != null) {
            observedRoot.removeCallbacks(stabilityFrameCheck);
            if (layoutListener != null && observedRoot.getViewTreeObserver().isAlive()) {
                observedRoot.getViewTreeObserver().removeOnGlobalLayoutListener(layoutListener);
            }
        }
        observedRoot = null;
        layoutListener = null;
    }

    private void scheduleFadeInAfterSettle() {
        handler.removeCallbacks(startFadeInTask);
        handler.postDelayed(startFadeInTask, settleDelayMs);
    }

    private void fadeInNow() {
        if (!active || activity.isFinishing()) return;
        final View veil = overlay;
        if (veil == null) {
            transitioning = false;
            return;
        }
        veil.animate().cancel();
        veil.animate()
                .alpha(0f)
                .setDuration(FADE_IN_MS)
                .setInterpolator(new DecelerateInterpolator())
                .withEndAction(() -> {
                    veil.setVisibility(View.GONE);
                    veil.setClickable(false);
                    transitioning = false;
                    awaitingConfigChange = false;
                    targetRotation = -1;
                    lastConfigRotation = getDisplayRotation();
                })
                .start();
    }

    private ViewGroup getContentRoot() {
        View v = activity.findViewById(android.R.id.content);
        return (v instanceof ViewGroup) ? (ViewGroup) v : null;
    }

    private View ensureOverlay() {
        if (overlay != null) return overlay;
        ViewGroup root = getContentRoot();
        if (!(root instanceof FrameLayout)) return null;
        View v = new View(activity);
        v.setBackgroundColor(Color.BLACK);
        v.setAlpha(0f);
        v.setVisibility(View.GONE);
        v.setClickable(false);
        v.setFocusable(false);
        if (Build.VERSION.SDK_INT >= 21) {
            float d = activity.getResources().getDisplayMetrics().density;
            v.setElevation(100f * d);
        }
        ((FrameLayout) root).addView(v, new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));
        overlay = v;
        return v;
    }

    private boolean canUseSensor() {
        if (sensorListener == null || !sensorListener.canDetectOrientation()) return false;
        if (Build.VERSION.SDK_INT >= 24 && activity.isInMultiWindowMode()) return false;
        return true;
    }

    private boolean canControlRotation() {
        if (!canUseSensor()) return false;
        if (mode == Mode.SYSTEM_FOLLOW) {
            return isSystemAutoRotateAllowed();
        }
        return true;
    }

    private boolean isSystemAutoRotateAllowed() {
        try {
            return Settings.System.getInt(
                    activity.getContentResolver(), Settings.System.ACCELEROMETER_ROTATION, 0) == 1;
        } catch (SecurityException ignored) {
            return true;
        }
    }

    private boolean isTargetAllowed(int surfaceRot) {
        if (mode == Mode.FULL_ALL) return true;
        if (mode == Mode.LANDSCAPE_ONLY) return isLandscapeRotation(surfaceRot);
        int orientation = surfaceRotationToActivityOrientation(surfaceRot);
        return orientation != ActivityInfo.SCREEN_ORIENTATION_REVERSE_PORTRAIT;
    }

    private boolean isLandscapeRotation(int surfaceRot) {
        int orientation = surfaceRotationToActivityOrientation(surfaceRot);
        return orientation == ActivityInfo.SCREEN_ORIENTATION_LANDSCAPE
                || orientation == ActivityInfo.SCREEN_ORIENTATION_REVERSE_LANDSCAPE;
    }

    private void lockToRotation(int surfaceRot) {
        if (surfaceRot < 0) return;
        int requested = surfaceRotationToActivityOrientation(surfaceRot);
        if (currentLockedRotation != surfaceRot) {
            currentLockedRotation = surfaceRot;
            activity.setRequestedOrientation(requested);
        }
    }

    private int getDisplayRotation() {
        WindowManager wm = activity.getWindowManager();
        if (wm == null || wm.getDefaultDisplay() == null) return Surface.ROTATION_0;
        return wm.getDefaultDisplay().getRotation();
    }

    private static int degreesToSurfaceRotation(int deg) {
        if (deg >= 360 - ANGLE_MARGIN || deg <= ANGLE_MARGIN) return Surface.ROTATION_0;
        if (deg >= 90 - ANGLE_MARGIN && deg <= 90 + ANGLE_MARGIN) return Surface.ROTATION_270;
        if (deg >= 180 - ANGLE_MARGIN && deg <= 180 + ANGLE_MARGIN) return Surface.ROTATION_180;
        if (deg >= 270 - ANGLE_MARGIN && deg <= 270 + ANGLE_MARGIN) return Surface.ROTATION_90;
        return -1;
    }

    private int surfaceRotationToActivityOrientation(int surfaceRot) {
        if (naturalPortrait) {
            switch (surfaceRot) {
                case Surface.ROTATION_90:
                    return ActivityInfo.SCREEN_ORIENTATION_LANDSCAPE;
                case Surface.ROTATION_180:
                    return ActivityInfo.SCREEN_ORIENTATION_REVERSE_PORTRAIT;
                case Surface.ROTATION_270:
                    return ActivityInfo.SCREEN_ORIENTATION_REVERSE_LANDSCAPE;
                case Surface.ROTATION_0:
                default:
                    return ActivityInfo.SCREEN_ORIENTATION_PORTRAIT;
            }
        } else {
            switch (surfaceRot) {
                case Surface.ROTATION_90:
                    return ActivityInfo.SCREEN_ORIENTATION_REVERSE_PORTRAIT;
                case Surface.ROTATION_180:
                    return ActivityInfo.SCREEN_ORIENTATION_REVERSE_LANDSCAPE;
                case Surface.ROTATION_270:
                    return ActivityInfo.SCREEN_ORIENTATION_PORTRAIT;
                case Surface.ROTATION_0:
                default:
                    return ActivityInfo.SCREEN_ORIENTATION_LANDSCAPE;
            }
        }
    }
}
