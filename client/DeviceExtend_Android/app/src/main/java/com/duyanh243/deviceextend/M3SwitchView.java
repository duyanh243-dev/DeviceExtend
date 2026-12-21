package com.duyanh243.deviceextend;

import android.animation.ValueAnimator;
import android.content.Context;
import android.graphics.Canvas;
import android.graphics.Color;
import android.graphics.Paint;
import android.graphics.RectF;
import android.util.AttributeSet;
import android.view.View;
import android.view.animation.AccelerateDecelerateInterpolator;
import android.widget.Checkable;

public class M3SwitchView extends View implements Checkable {
    private static final float WIDTH_DP = 52f;
    private static final float HEIGHT_DP = 32f;
    private static final float BORDER_DP = 2f;
    private static final float THUMB_OFF_DP = 16f;
    private static final float THUMB_ON_DP = 24f;

    private final Paint trackPaint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint borderPaint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint thumbPaint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final RectF trackRect = new RectF();
    private final float density;

    private int trackOnColor = 0xFF6CD3F3;
    private int trackOffColor = 0xFF33353C;
    private int borderOffColor = 0xFF8E9099;
    private int thumbOnColor = 0xFF003544;
    private int thumbOffColor = 0xFF8E9099;

    private boolean checked = false;
    private float progress = 0f;
    private ValueAnimator animator;

    public M3SwitchView(Context context) {
        this(context, null);
    }

    public M3SwitchView(Context context, AttributeSet attrs) {
        this(context, attrs, 0);
    }

    public M3SwitchView(Context context, AttributeSet attrs, int defStyleAttr) {
        super(context, attrs, defStyleAttr);
        density = context.getResources().getDisplayMetrics().density;
        trackPaint.setStyle(Paint.Style.FILL);
        borderPaint.setStyle(Paint.Style.STROKE);
        borderPaint.setStrokeWidth(BORDER_DP * density);
        thumbPaint.setStyle(Paint.Style.FILL);
    }

    public void applyColors(int trackOn, int trackOff, int borderOff, int thumbOn, int thumbOff) {
        this.trackOnColor = trackOn;
        this.trackOffColor = trackOff;
        this.borderOffColor = borderOff;
        this.thumbOnColor = thumbOn;
        this.thumbOffColor = thumbOff;
        invalidate();
    }

    @Override
    protected void onMeasure(int widthMeasureSpec, int heightMeasureSpec) {
        int desiredW = Math.round(WIDTH_DP * density) + getPaddingLeft() + getPaddingRight();
        int desiredH = Math.round(HEIGHT_DP * density) + getPaddingTop() + getPaddingBottom();
        setMeasuredDimension(
                resolveSize(desiredW, widthMeasureSpec),
                resolveSize(desiredH, heightMeasureSpec)
        );
    }

    @Override
    protected void onDraw(Canvas canvas) {
        super.onDraw(canvas);
        float w = WIDTH_DP * density;
        float h = HEIGHT_DP * density;
        float left = (getWidth() - w) * 0.5f;
        float top = (getHeight() - h) * 0.5f;
        float r = h * 0.5f;

        trackRect.set(left, top, left + w, top + h);
        trackPaint.setColor(lerpColor(trackOffColor, trackOnColor, progress));
        canvas.drawRoundRect(trackRect, r, r, trackPaint);

        if (progress < 1f) {
            float inset = (BORDER_DP * 0.5f) * density;
            trackRect.set(left + inset, top + inset, left + w - inset, top + h - inset);
            borderPaint.setColor(withAlpha(borderOffColor, Math.round(Color.alpha(borderOffColor) * (1f - progress))));
            canvas.drawRoundRect(trackRect, r - inset, r - inset, borderPaint);
        }

        float thumbRadius = ((THUMB_OFF_DP + (THUMB_ON_DP - THUMB_OFF_DP) * progress) * 0.5f) * density;
        float startCx = left + (HEIGHT_DP * 0.5f) * density;
        float endCx = left + (WIDTH_DP - HEIGHT_DP * 0.5f) * density;
        float cx = startCx + (endCx - startCx) * progress;
        float cy = top + h * 0.5f;

        thumbPaint.setColor(lerpColor(thumbOffColor, thumbOnColor, progress));
        canvas.drawCircle(cx, cy, thumbRadius, thumbPaint);
    }

    @Override
    public void setChecked(boolean checked) {
        setChecked(checked, false);
    }

    public void setChecked(boolean checked, boolean animate) {
        this.checked = checked;
        float target = checked ? 1f : 0f;
        if (animator != null) {
            animator.cancel();
            animator = null;
        }
        if (!animate) {
            progress = target;
            invalidate();
            return;
        }
        animator = ValueAnimator.ofFloat(progress, target);
        animator.setDuration(180);
        animator.setInterpolator(new AccelerateDecelerateInterpolator());
        animator.addUpdateListener(a -> {
            progress = (Float) a.getAnimatedValue();
            invalidate();
        });
        animator.start();
    }

    @Override
    public boolean isChecked() {
        return checked;
    }

    @Override
    public void toggle() {
        setChecked(!checked, true);
    }

    @Override
    protected void onDetachedFromWindow() {
        if (animator != null) {
            animator.cancel();
            animator = null;
        }
        super.onDetachedFromWindow();
    }

    private static int withAlpha(int color, int alpha) {
        return (color & 0x00FFFFFF) | ((Math.max(0, Math.min(255, alpha))) << 24);
    }

    private static int lerpColor(int from, int to, float t) {
        float inv = 1f - t;
        int a = Math.round(Color.alpha(from) * inv + Color.alpha(to) * t);
        int r = Math.round(Color.red(from) * inv + Color.red(to) * t);
        int g = Math.round(Color.green(from) * inv + Color.green(to) * t);
        int b = Math.round(Color.blue(from) * inv + Color.blue(to) * t);
        return Color.argb(a, r, g, b);
    }
}
