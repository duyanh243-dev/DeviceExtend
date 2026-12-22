package com.duyanh243.deviceextend;

import android.content.Context;
import android.util.AttributeSet;
import android.widget.ScrollView;

public class SnappyScrollView extends ScrollView {
    public SnappyScrollView(Context context) {
        super(context);
    }

    public SnappyScrollView(Context context, AttributeSet attrs) {
        super(context, attrs);
    }

    public SnappyScrollView(Context context, AttributeSet attrs, int defStyleAttr) {
        super(context, attrs, defStyleAttr);
    }

    @Override
    public boolean shouldDelayChildPressedState() {
        return false;
    }
}
