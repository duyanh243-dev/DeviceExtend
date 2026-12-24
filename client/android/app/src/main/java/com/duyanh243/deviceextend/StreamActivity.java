package com.duyanh243.deviceextend;

import android.app.Activity;
import android.app.AlertDialog;
import android.content.pm.ActivityInfo;
import android.content.pm.PackageManager;
import android.content.res.Configuration;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.graphics.Canvas;
import android.graphics.Color;
import android.graphics.Paint;
import android.graphics.Rect;
import android.graphics.drawable.GradientDrawable;
import android.os.Build;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.os.SystemClock;
import android.util.SparseIntArray;
import android.view.Gravity;
import android.view.InputDevice;
import android.view.KeyEvent;
import android.view.MotionEvent;
import android.view.SurfaceHolder;
import android.view.SurfaceView;
import android.view.View;
import android.view.ViewConfiguration;
import android.view.WindowManager;
import android.widget.FrameLayout;
import android.widget.ImageButton;
import android.widget.TextView;
import android.widget.Toast;

import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.Socket;
import java.net.SocketTimeoutException;
import java.util.Locale;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.atomic.AtomicBoolean;
import java.util.concurrent.atomic.AtomicInteger;
import java.util.concurrent.atomic.AtomicLong;

public class StreamActivity extends Activity {
    private static final int MAX_FRAME_SIZE = 8 * 1024 * 1024;
    private static final int READ_TIMEOUT_MS = 15000;
    private static final int MAX_SKIPPED = 5;
    private static final int WHEEL_DELTA = 120;
    private static final int BACK_SUPPRESS_MS = 400;
    private static final boolean DEBUG_DELTA_OVERLAY = true;
    private static final int LONG_PRESS_MS = 500;
    private static final float DRAG_START_DP = 10f;
    private static final float SCROLL_START_DP = 12f;
    private static final float SCROLL_GAIN = 4f;
    private static final long TWO_FINGER_TAP_MS = 400;
    private static final int MAX_TOUCHES = 10;

    private final Handler ui = new Handler(Looper.getMainLooper());
    private final ExecutorService netExec = Executors.newSingleThreadExecutor();

    private FrameLayout stage;
    private SurfaceView surfaceView;
    private Socket socket;
    private Socket control;
    private boolean h264;
    private volatile boolean running = true;
    private AlertDialog disconnectDialog;
    private H264Decoder decoder;
    private AudioPlayer audio;
    private volatile int frameW, frameH;
    private volatile int renderedFrameW, renderedFrameH;
    private ImageButton menuButton;
    private boolean menuMoved;
    private float menuFracX, menuFracY;
    private float menuDownX, menuDownY, menuStartX, menuStartY;
    private boolean menuDragging;
    private volatile boolean videoPaused;
    private volatile long lastCmdAt;
    private boolean autoRotate;
    private boolean sentPortrait;
    private final Runnable syncOrientationTask = this::syncOrientation;
    private final ExecutorService ctlExec = Executors.newSingleThreadExecutor();
    private final Object controlWriteLock = new Object();
    private final Object resLock = new Object();
    private boolean resPending = false;
    private boolean resOk = false;
    private final AtomicBoolean exiting = new AtomicBoolean(false);
    private BatteryReporter batteryReporter;
    private RotationFadeController rotationFade;

    // ---- Input state ----

    private InputClient input;
    private KeyboardClient keyboard;
    private TouchClient touch;
    private RootInputReader rootReader;
    private volatile RootMouseButton rootMouseButton;
    private RootKeyboard rootKeyboard;
    private volatile boolean rootRight = false;
    private volatile boolean keyboardViaRoot = false;
    private volatile boolean diverse = false;
    private volatile boolean diverseViaRoot = false;
    private volatile boolean mouseLocked = false;
    private TextView deltaText;
    private final Object relLock = new Object();
    private long rootSumX, rootSumY, axisSumX, axisSumY;
    private int lastRootDx, lastRootDy, lastAxisDx, lastAxisDy;
    private long lastDeltaShown = 0;
    private int remoteW, remoteH;
    private int lastButtons = 0;
    private int lastX = -1, lastY = -1;
    private final int[] point = new int[2];

    // ---- Touch state ----

    private boolean touchMode;
    private float density = 1f;
    private final SparseIntArray touchSlots = new SparseIntArray();
    private boolean gestActive, leftDown, longFired, scrolling;
    private int gestPointerId = -1;
    private float startX, startY, lastCx, lastCy, twoDist, accX, accY;
    private long twoStart;
    private final Runnable longPress = new Runnable() {
        @Override
        public void run() {
            if (!gestActive || leftDown || scrolling) return;
            longFired = true;
            input.button('R', true);
            input.button('R', false);
        }
    };

    // ---- Developer overlay ----

    private TextView statsText;
    private final AtomicInteger rxCount = new AtomicInteger();
    private final AtomicInteger gapMax = new AtomicInteger();
    private final AtomicLong rxBytes = new AtomicLong();
    private int worstGap, slowSeconds, totalSeconds;
    private final Runnable statsTick = new Runnable() {
        @Override
        public void run() {
            if (!running) return;
            int rx = rxCount.getAndSet(0);
            String t;
            if (h264) {
                int gap = gapMax.getAndSet(0);
                double mbps = rxBytes.getAndSet(0) * 8.0 / 1e6;
                int dropped = decoder != null ? decoder.takeDropped() : 0;
                int rendered = decoder != null ? decoder.takeRendered() : 0;
                String mode = decoder != null ? decoder.getModeLabel() : "OFF";
                if (gap > worstGap) worstGap = gap;
                totalSeconds++;
                if (rx < 50) slowSeconds++;
                t = String.format(Locale.US, "rx %d  dec %d (%s)  %.1f Mbps\ngap %d ms  drop %d\nworst gap %d ms  slow %d/%ds",
                        rx, rendered, mode, mbps, gap, dropped, worstGap, slowSeconds, totalSeconds);
            } else {
                t = "rx " + rx + " fps";
            }
            if (audio != null) t += "\n" + audio.takeStats();
            statsText.setText(t);
            ui.postDelayed(this, 1000);
        }
    };

    // ---- Lifecycle ----

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);

        socket = Connection.socket;
        Connection.socket = null;
        control = Connection.control;
        Connection.control = null;
        h264 = Connection.h264;
        if (socket == null) {
            ConnectionUtil.closeAsync(control);
            finish();
            return;
        }

        getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        density = getResources().getDisplayMetrics().density;
        autoRotate = AppSettings.isAutoRotate(this) && AppSettings.isAutoRes(this) && control != null;
        sentPortrait = autoRotate && Connection.portrait;
        setRequestedOrientation(AppSettings.isAutoRotate(this) && AppSettings.isAutoRes(this)
                ? ActivityInfo.SCREEN_ORIENTATION_FULL_SENSOR
                : ActivityInfo.SCREEN_ORIENTATION_SENSOR_LANDSCAPE);
        remoteW = getResources().getInteger(R.integer.remote_display_width);
        remoteH = getResources().getInteger(R.integer.remote_display_height);
        frameW = remoteW;
        frameH = remoteH;

        surfaceView = new SurfaceView(this);
        stage = new FrameLayout(this);
        stage.setBackgroundColor(Color.BLACK);
        stage.addView(surfaceView, new FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT, FrameLayout.LayoutParams.MATCH_PARENT, Gravity.CENTER));
        deltaText = new TextView(this);
        deltaText.setTextColor(Color.YELLOW);
        deltaText.setBackground(pillSurface(0xB3111318, 8 * density, 0));
        int overlayPadH = Math.round(8 * density);
        int overlayPadV = Math.round(4 * density);
        deltaText.setPadding(overlayPadH, overlayPadV, overlayPadH, overlayPadV);
        deltaText.setTextSize(12);
        deltaText.setVisibility(View.GONE);
        stage.addView(deltaText, new FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.WRAP_CONTENT, FrameLayout.LayoutParams.WRAP_CONTENT,
                Gravity.TOP | Gravity.LEFT));
        ((FrameLayout.LayoutParams) deltaText.getLayoutParams()).topMargin = Math.round(60 * density);
        ((FrameLayout.LayoutParams) deltaText.getLayoutParams()).leftMargin = Math.round(8 * density);
        setupMenuButton();

        if (AppSettings.isDevMode(this)) {
            statsText = new TextView(this);
            statsText.setTextColor(0xFF66FF66);
            statsText.setBackground(pillSurface(0xB3111318, 8 * density, 0));
            statsText.setPadding(overlayPadH, overlayPadV, overlayPadH, overlayPadV);
            statsText.setTextSize(12);
            statsText.setGravity(Gravity.RIGHT);
            stage.addView(statsText, new FrameLayout.LayoutParams(
                    FrameLayout.LayoutParams.WRAP_CONTENT, FrameLayout.LayoutParams.WRAP_CONTENT,
                    Gravity.TOP | Gravity.RIGHT));
            ((FrameLayout.LayoutParams) statsText.getLayoutParams()).topMargin = Math.round(8 * density);
            ((FrameLayout.LayoutParams) statsText.getLayoutParams()).rightMargin = Math.round(8 * density);
            ui.postDelayed(statsTick, 1000);
        }

        if (h264) {
            decoder = new H264Decoder(
                    (w, h) -> {
                        frameW = w;
                        frameH = h;
                        runOnUiThread(() -> {
                            fitSurface();
                            if (rotationFade != null) rotationFade.notifyContentReady();
                        });
                    },
                    () -> runOnUiThread(() -> {
                        if (!isFinishing()) Toaster.show5s(this, R.string.error_h264_failed);
                    }),
                    (w, h) -> {
                        renderedFrameW = w;
                        renderedFrameH = h;
                        runOnUiThread(() -> {
                            if (rotationFade != null) rotationFade.notifyContentReady();
                        });
                    });
            surfaceView.getHolder().addCallback(new SurfaceHolder.Callback() {
                @Override
                public void surfaceCreated(SurfaceHolder holder) {
                    decoder.setSurface(holder.getSurface());
                }

                @Override
                public void surfaceChanged(SurfaceHolder holder, int format, int width, int height) {
                    decoder.setSurface(holder.getSurface());
                }

                @Override
                public void surfaceDestroyed(SurfaceHolder holder) {
                    decoder.setSurface(null);
                }
            });
            stage.addOnLayoutChangeListener((v, l, t, r, b, ol, ot, or, ob) -> fitSurface(r - l, b - t));
        }
        stage.addOnLayoutChangeListener((v, l, t, r, b, ol, ot, or, ob) -> {
            positionMenuButton();
            scheduleSyncOrientation();
        });
        setContentView(stage);
        boolean allowAllOrientations = AppSettings.isAutoRotate(this) && AppSettings.isAutoRes(this);
        rotationFade = new RotationFadeController(
                this,
                allowAllOrientations
                        ? RotationFadeController.Mode.FULL_ALL
                        : RotationFadeController.Mode.LANDSCAPE_ONLY);
        rotationFade.setReadyCheck(
                this::isStreamReadyAfterRotation,
                (autoRotate && control != null) ? 3500L : 450L);
        setupInput();
        startControlServices();

        new Thread(h264 ? this::readLoopH264 : this::readLoopJpeg, "stream").start();

        if (AppSettings.isAudio(this)) {
            audio = new AudioPlayer();
            audio.start(socket.getInetAddress().getHostAddress(), getResources().getInteger(R.integer.audio_port),
                    () -> runOnUiThread(() -> {
                        if (!isFinishing()) Toaster.show5s(this, R.string.error_audio_connect_failed);
                    }));
        }

        if (!RootState.hasRoot) {
            Toaster.show5s(this, R.string.toast_input_no_root);
        }
    }

    private void fitSurface() {
        fitSurface(stage.getWidth(), stage.getHeight());
    }

    private void fitSurface(int w, int h) {
        int fw = frameW, fh = frameH;
        if (w <= 0 || h <= 0 || fw <= 0 || fh <= 0) return;
        float scale = Math.min(w / (float) fw, h / (float) fh);
        int sw = Math.max(1, Math.round(fw * scale));
        int sh = Math.max(1, Math.round(fh * scale));
        FrameLayout.LayoutParams lp = (FrameLayout.LayoutParams) surfaceView.getLayoutParams();
        if (lp.width != sw || lp.height != sh) {
            lp.width = sw;
            lp.height = sh;
            lp.gravity = Gravity.CENTER;
            surfaceView.setLayoutParams(lp);
        }
    }

    private boolean isSurfaceFitted() {
        int w = stage.getWidth(), h = stage.getHeight();
        if (w <= 0 || h <= 0 || surfaceView == null) return false;
        if (!h264) {
            return Math.abs(surfaceView.getWidth() - w) <= 2
                    && Math.abs(surfaceView.getHeight() - h) <= 2
                    && !surfaceView.isLayoutRequested();
        }
        int fw = frameW, fh = frameH;
        if (fw <= 0 || fh <= 0) return false;
        float scale = Math.min(w / (float) fw, h / (float) fh);
        int expectW = Math.max(1, Math.round(fw * scale));
        int expectH = Math.max(1, Math.round(fh * scale));
        return Math.abs(surfaceView.getWidth() - expectW) <= 2
                && Math.abs(surfaceView.getHeight() - expectH) <= 2
                && !surfaceView.isLayoutRequested();
    }

    private boolean isStreamReadyAfterRotation() {
        int w = stage.getWidth(), h = stage.getHeight();
        if (w <= 0 || h <= 0 || surfaceView == null) return false;
        if (autoRotate && control != null && w != h) {
            boolean stagePortrait = h > w;
            int rw = renderedFrameW, rh = renderedFrameH;
            if (rw <= 0 || rh <= 0 || (rh > rw) != stagePortrait) return false;
        }
        return isSurfaceFitted();
    }

    // ---- Receiving video ----

    private void readLoopH264() {
        try {
            socket.setSoTimeout(READ_TIMEOUT_MS);
            InputStream in = socket.getInputStream();
            byte[] header = new byte[4];
            byte[] buf = new byte[256 * 1024];
            long last = SystemClock.uptimeMillis();
            while (running) {
                readFully(in, header, 4);
                int len = (header[0] & 0xFF) | ((header[1] & 0xFF) << 8)
                        | ((header[2] & 0xFF) << 16) | ((header[3] & 0xFF) << 24);
                if (len <= 0 || len > MAX_FRAME_SIZE) throw new IOException("Bad frame size");
                if (len > buf.length) buf = new byte[len];
                readFully(in, buf, len);
                rxCount.incrementAndGet();
                rxBytes.addAndGet(len + 4);
                long now = SystemClock.uptimeMillis();
                int gap = (int) (now - last);
                last = now;
                if (gap > gapMax.get()) gapMax.set(gap);
                decoder.submit(buf, len);
            }
        } catch (IOException e) {
            if (running) onConnectionLost();
        }
    }

    private void readLoopJpeg() {
        try {
            socket.setSoTimeout(READ_TIMEOUT_MS);
            InputStream in = socket.getInputStream();
            SurfaceHolder holder = surfaceView.getHolder();

            byte[] header = new byte[4];
            byte[] buf = new byte[256 * 1024];
            BitmapFactory.Options opts = new BitmapFactory.Options();
            opts.inMutable = true;
            opts.inPreferredConfig = Bitmap.Config.RGB_565;
            Bitmap reuse = null;
            int skipped = 0;
            Paint paint = new Paint(Paint.FILTER_BITMAP_FLAG);
            Rect dst = new Rect();

            while (running) {
                readFully(in, header, 4);
                int len = (header[0] & 0xFF) | ((header[1] & 0xFF) << 8)
                        | ((header[2] & 0xFF) << 16) | ((header[3] & 0xFF) << 24);
                if (len <= 0 || len > MAX_FRAME_SIZE) throw new IOException("Bad frame size");
                if (len > buf.length) buf = new byte[len];
                readFully(in, buf, len);
                rxCount.incrementAndGet();

                if (in.available() > len && skipped < MAX_SKIPPED) {
                    skipped++;
                    continue;
                }
                skipped = 0;

                Bitmap bmp = decode(buf, len, opts, reuse);
                if (bmp == null) continue;
                reuse = bmp;
                frameW = bmp.getWidth();
                frameH = bmp.getHeight();

                Canvas c = holder.lockCanvas();
                if (c != null) {
                    try {
                        int cw = c.getWidth(), ch = c.getHeight();
                        float scale = Math.min(cw / (float) bmp.getWidth(), ch / (float) bmp.getHeight());
                        int w = (int) (bmp.getWidth() * scale);
                        int h = (int) (bmp.getHeight() * scale);
                        int l = (cw - w) / 2, t = (ch - h) / 2;
                        dst.set(l, t, l + w, t + h);
                        c.drawColor(Color.BLACK);
                        c.drawBitmap(bmp, null, dst, paint);
                    } finally {
                        holder.unlockCanvasAndPost(c);
                        int bw = bmp.getWidth(), bh = bmp.getHeight();
                        if (renderedFrameW != bw || renderedFrameH != bh) {
                            renderedFrameW = bw;
                            renderedFrameH = bh;
                            runOnUiThread(() -> {
                                if (rotationFade != null) rotationFade.notifyContentReady();
                            });
                        }
                    }
                }
            }
        } catch (IOException e) {
            if (running) onConnectionLost();
        }
    }

    private static Bitmap decode(byte[] buf, int len, BitmapFactory.Options opts, Bitmap reuse) {
        opts.inBitmap = reuse;
        try {
            Bitmap b = BitmapFactory.decodeByteArray(buf, 0, len, opts);
            if (b != null || reuse == null) return b;
        } catch (IllegalArgumentException ignored) {
            if (reuse == null) return null;
        }
        opts.inBitmap = null;
        return BitmapFactory.decodeByteArray(buf, 0, len, opts);
    }

    private void readFully(InputStream in, byte[] b, int len) throws IOException {
        int off = 0;
        while (off < len) {
            try {
                int n = in.read(b, off, len - off);
                if (n < 0) throw new IOException("EOF");
                off += n;
            } catch (SocketTimeoutException e) {
                boolean grace = videoPaused || SystemClock.uptimeMillis() - lastCmdAt < READ_TIMEOUT_MS;
                if (!running || !grace) throw e;
            }
        }
    }

    private void sendVideoCommand(final char cmd) {
        lastCmdAt = SystemClock.uptimeMillis();
        videoPaused = cmd == 'P';
        try {
            netExec.execute(() -> {
                try {
                    OutputStream out = socket.getOutputStream();
                    out.write(cmd);
                    out.flush();
                } catch (IOException ignored) {
                }
            });
        } catch (RuntimeException ignored) {
        }
    }

    // ---- Input setup ----

    private void startPointerClients() {
        String host = socket.getInetAddress().getHostAddress();
        touchMode = AppSettings.isTouchMode(this)
                && getPackageManager().hasSystemFeature(PackageManager.FEATURE_TOUCHSCREEN);
        touch = null;
        input = new InputClient();
        input.start(host, getResources().getInteger(R.integer.input_port),
                () -> runOnUiThread(() -> {
                    if (!isFinishing()) {
                        Toaster.show5s(this, R.string.error_input_connect_failed);
                    }
                }));

        if (touchMode) {
            touch = new TouchClient();
            touch.start(host, getResources().getInteger(R.integer.touch_port),
                    () -> runOnUiThread(() -> {
                        if (!isFinishing()) {
                            Toaster.show5s(this, R.string.error_touch_connect_failed);
                        }
                    }));
        }

        if (diverse) {
            input.setLockListener(locked -> runOnUiThread(() -> {
                mouseLocked = locked;
                if (!locked) {
                    lastX = -1;
                    lastY = -1;
                }
                showDelta(true);
            }));
        }
    }

    private void restartPointerClients() {
        resetGesture();
        InputClient oldInput = input;
        TouchClient oldTouch = touch;
        if (oldInput != null) oldInput.close();
        if (oldTouch != null) oldTouch.close();
        touchSlots.clear();
        lastX = -1;
        lastY = -1;
        lastButtons = 0;
        startPointerClients();
        if (rootMouseButton != null) {
            rootMouseButton.setEnabled(false);
            rootMouseButton = new RootMouseButton(input);
            rootMouseButton.setEnabled(hasWindowFocus());
        }
    }

    private void setupInput() {
        String host = socket.getInetAddress().getHostAddress();
        diverse = AppSettings.isDevMode(this) && AppSettings.isDiverseMouse(this);
        diverseViaRoot = diverse && AppSettings.isDiverseRoot(this) && RootState.hasRoot;
        if (diverse) {
            if (DEBUG_DELTA_OVERLAY) deltaText.setVisibility(View.VISIBLE);
            showDelta(true);
        }
        startPointerClients();

        stage.setOnTouchListener((v, e) -> onPointerEvent(v, e));
        stage.setOnGenericMotionListener((v, e) -> onPointerEvent(v, e));
        MousePointer.applyForStream(this, stage);

        keyboard = new KeyboardClient();
        keyboard.start(host, getResources().getInteger(R.integer.keyboard_port),
                () -> runOnUiThread(() -> {
                    if (!isFinishing()) {
                        Toaster.show5s(this, R.string.error_keyboard_connect_failed);
                    }
                }));

        if (RootState.hasRoot) {
            rootRight = true;
            rootMouseButton = new RootMouseButton(input);
            if (AppSettings.isRootKeyboard(this)) {
                keyboardViaRoot = true;
                rootKeyboard = new RootKeyboard(keyboard);
            }
            final boolean wantRel = diverse;
            rootReader = new RootInputReader(new RootInputReader.Listener() {
                @Override
                public void onKey(int code, int value) {
                    rootMouseButton.onKey(code, value);
                    RootKeyboard rk = rootKeyboard;
                    if (rk != null) rk.onKey(code, value);
                }

                @Override
                public void onDied() {
                    rootRight = false;
                    keyboardViaRoot = false;
                    diverseViaRoot = false;
                }
            });
            if (wantRel) rootReader.setRelListener((dx, dy) -> onRelDelta(true, dx, dy));
            rootReader.start();
        }

        if (Build.VERSION.SDK_INT >= 30) {
            stage.requestUnbufferedDispatch(InputDevice.SOURCE_MOUSE);
            stage.requestUnbufferedDispatch(InputDevice.SOURCE_TOUCHSCREEN);
        }
    }

    // ---- Control channel (DISCONNECT / BATTERY / RES) ----

    private void startControlServices() {
        final Socket ctl = control;
        if (ctl == null) return;
        new Thread(() -> controlReadLoop(ctl), "control-read").start();
        batteryReporter = new BatteryReporter(this, (percent, charging) -> {
            if (!running || control == null) return;
            try {
                ctlExec.execute(() -> ControlClient.sendBattery(ctl, controlWriteLock, percent, charging));
            } catch (RuntimeException ignored) {
            }
        });
        batteryReporter.start();
    }

    private void controlReadLoop(Socket ctl) {
        try {
            InputStream in = ctl.getInputStream();
            while (running) {
                String line = ControlClient.readLine(in, 256);
                if (line == null) {
                    notifyResResult(false);
                    if (running) onConnectionLost();
                    return;
                }
                if (line.startsWith("OK")) {
                    notifyResResult(true);
                } else if (line.startsWith("DISCONNECT")) {
                    notifyResResult(false);
                    onDisconnectedByPc();
                    return;
                }
            }
        } catch (IOException e) {
            notifyResResult(false);
            if (running) onConnectionLost();
        }
    }

    private void notifyResResult(boolean ok) {
        synchronized (resLock) {
            resOk = ok;
            resPending = false;
            resLock.notifyAll();
        }
    }

    private boolean sendResAndWait(Socket ctl, int rw, int rh, long timeoutMs) {
        synchronized (resLock) {
            resPending = true;
            resOk = false;
        }
        if (!ControlClient.sendLine(ctl, controlWriteLock, "RES," + rw + "," + rh)) {
            notifyResResult(false);
            return false;
        }
        long deadline = SystemClock.uptimeMillis() + timeoutMs;
        synchronized (resLock) {
            while (resPending && running) {
                long rem = deadline - SystemClock.uptimeMillis();
                if (rem <= 0) {
                    resPending = false;
                    return false;
                }
                try {
                    resLock.wait(rem);
                } catch (InterruptedException e) {
                    resPending = false;
                    return false;
                }
            }
            return resOk;
        }
    }

    // ---- Auto-rotate sync ----

    private void scheduleSyncOrientation() {
        if (!autoRotate || !running || control == null) return;
        ui.removeCallbacks(syncOrientationTask);
        ui.postDelayed(syncOrientationTask, 200);
    }

    private void syncOrientation() {
        if (!autoRotate || !running || control == null) return;
        int w = stage.getWidth(), h = stage.getHeight();
        if (w <= 0 || h <= 0 || w == h) return;
        syncOrientationFor(h > w);
    }

    private void syncOrientationFor(final boolean portrait) {
        if (!autoRotate || !running || control == null) return;
        if (portrait == sentPortrait) return;
        sentPortrait = portrait;
        android.util.DisplayMetrics dm = new android.util.DisplayMetrics();
        getWindowManager().getDefaultDisplay().getRealMetrics(dm);
        int hi = Math.max(dm.widthPixels, dm.heightPixels) & ~1;
        int lo = Math.min(dm.widthPixels, dm.heightPixels) & ~1;
        int rawW = portrait ? lo : hi;
        int rawH = portrait ? hi : lo;
        if (h264) {
            int[] safe = H264Decoder.clampResolution(rawW, rawH);
            rawW = safe[0];
            rawH = safe[1];
        }
        final int rw = rawW, rh = rawH;
        final Socket ctl = control;
        try {
            ctlExec.execute(() -> {
                final boolean ok = sendResAndWait(ctl, rw, rh, 15000);
                runOnUiThread(() -> {
                    if (!running) return;
                    if (ok) {
                        restartPointerClients();
                    } else if (rotationFade != null) {
                        rotationFade.releaseHoldNow();
                    }
                });
            });
        } catch (RuntimeException ignored) {
        }
    }

    // ---- Mouse ----

    private boolean onPointerEvent(View v, MotionEvent e) {
        int src = e.getSource();
        if ((src & InputDevice.SOURCE_MOUSE) == InputDevice.SOURCE_MOUSE) {
            return handleMouse(e);
        }
        if ((src & InputDevice.SOURCE_TOUCHSCREEN) == InputDevice.SOURCE_TOUCHSCREEN) {
            if (Build.VERSION.SDK_INT < 30 && e.getActionMasked() == MotionEvent.ACTION_DOWN) {
                v.requestUnbufferedDispatch(e);
            }
            return touchMode ? sendTouchFrame(e) : touchpadGesture(e);
        }
        return false;
    }

    private boolean handleMouse(MotionEvent e) {
        int action = e.getActionMasked();
        if (diverse) {
            if (Build.VERSION.SDK_INT >= 24) {
                float dx = e.getAxisValue(MotionEvent.AXIS_RELATIVE_X);
                float dy = e.getAxisValue(MotionEvent.AXIS_RELATIVE_Y);
                for (int h = 0, n = e.getHistorySize(); h < n; h++) {
                    dx += e.getHistoricalAxisValue(MotionEvent.AXIS_RELATIVE_X, h);
                    dy += e.getHistoricalAxisValue(MotionEvent.AXIS_RELATIVE_Y, h);
                }
                onRelDelta(false, Math.round(dx), Math.round(dy));
            }
        }
        if (!(diverse && mouseLocked)) sendPosition(e.getX(), e.getY());

        if (action == MotionEvent.ACTION_SCROLL) {
            input.wheel(Math.round(e.getAxisValue(MotionEvent.AXIS_VSCROLL) * WHEEL_DELTA));
            input.hwheel(Math.round(e.getAxisValue(MotionEvent.AXIS_HSCROLL) * WHEEL_DELTA));
            return true;
        }

        int state = e.getButtonState();
        if (action == MotionEvent.ACTION_UP || action == MotionEvent.ACTION_CANCEL) state = 0;
        if (rootRight) state &= ~MotionEvent.BUTTON_SECONDARY;
        updateButtons(state);
        return true;
    }

    private void onRelDelta(boolean fromRoot, int dx, int dy) {
        if (!diverse || (dx == 0 && dy == 0)) return;
        if (mouseLocked && fromRoot == diverseViaRoot && input != null) input.relMove(dx, dy);
        if (!DEBUG_DELTA_OVERLAY) return;
        synchronized (relLock) {
            if (fromRoot) {
                rootSumX += dx; rootSumY += dy; lastRootDx = dx; lastRootDy = dy;
            } else {
                axisSumX += dx; axisSumY += dy; lastAxisDx = dx; lastAxisDy = dy;
            }
        }
        showDelta(false);
    }

    private void showDelta(boolean force) {
        if (!DEBUG_DELTA_OVERLAY || !diverse) return;
        long now = SystemClock.uptimeMillis();
        if (!force && now - lastDeltaShown < 100) return;
        lastDeltaShown = now;
        final String t;
        synchronized (relLock) {
            t = "LOCK=" + (mouseLocked ? 1 : 0) + "  sent by: " + (diverseViaRoot ? "ROOT" : "AXIS")
                    + "\nROOT d(" + lastRootDx + "," + lastRootDy + ") sum(" + rootSumX + "," + rootSumY + ")"
                    + "\nAXIS d(" + lastAxisDx + "," + lastAxisDy + ") sum(" + axisSumX + "," + axisSumY + ")";
        }
        runOnUiThread(() -> deltaText.setText(t));
    }

    private void updateButtons(int state) {
        state &= (MotionEvent.BUTTON_PRIMARY | MotionEvent.BUTTON_SECONDARY | MotionEvent.BUTTON_TERTIARY);
        int changed = state ^ lastButtons;
        if (changed == 0) return;
        sendButton(changed, state, MotionEvent.BUTTON_PRIMARY, 'L');
        sendButton(changed, state, MotionEvent.BUTTON_SECONDARY, 'R');
        sendButton(changed, state, MotionEvent.BUTTON_TERTIARY, 'M');
        lastButtons = state;
    }

    private void sendButton(int changed, int state, int mask, char name) {
        if ((changed & mask) != 0) input.button(name, (state & mask) != 0);
    }

    private boolean remotePoint(float px, float py, int[] out) {
        int w = stage.getWidth(), h = stage.getHeight();
        int fw = frameW, fh = frameH;
        if (w <= 0 || h <= 0 || fw <= 0 || fh <= 0) return false;
        float scale = Math.min(w / (float) fw, h / (float) fh);
        float imgW = fw * scale, imgH = fh * scale;
        float left = (w - imgW) / 2f, top = (h - imgH) / 2f;
        int x = Math.round((px - left) / imgW * (remoteW - 1));
        int y = Math.round((py - top) / imgH * (remoteH - 1));
        out[0] = Math.max(0, Math.min(remoteW - 1, x));
        out[1] = Math.max(0, Math.min(remoteH - 1, y));
        return true;
    }

    private void sendPosition(float px, float py) {
        if (!remotePoint(px, py, point)) return;
        if (point[0] == lastX && point[1] == lastY) return;
        lastX = point[0];
        lastY = point[1];
        input.move(lastX, lastY);
    }

    // ---- Touchscreen: multi-touch ----

    private int allocSlot() {
        for (int slot = 0; slot < MAX_TOUCHES; slot++) {
            boolean used = false;
            for (int i = 0; i < touchSlots.size(); i++) {
                if (touchSlots.valueAt(i) == slot) {
                    used = true;
                    break;
                }
            }
            if (!used) return slot;
        }
        return -1;
    }

    private boolean sendTouchFrame(MotionEvent e) {
        if (touch == null) return true;
        int action = e.getActionMasked();
        int actionIndex = e.getActionIndex();
        if (action == MotionEvent.ACTION_DOWN) touchSlots.clear();
        int count = e.getPointerCount();
        StringBuilder body = new StringBuilder();
        int[] finished = new int[count];
        int nFinished = 0, n = 0;
        boolean onlyMoves = true;
        for (int i = 0; i < count; i++) {
            int pid = e.getPointerId(i);
            int state;
            switch (action) {
                case MotionEvent.ACTION_DOWN:
                    state = 0;
                    break;
                case MotionEvent.ACTION_POINTER_DOWN:
                    state = i == actionIndex ? 0 : 1;
                    break;
                case MotionEvent.ACTION_POINTER_UP:
                    state = i == actionIndex ? 2 : 1;
                    break;
                case MotionEvent.ACTION_UP:
                case MotionEvent.ACTION_CANCEL:
                    state = 2;
                    break;
                default:
                    state = 1;
                    break;
            }
            int slot = touchSlots.get(pid, -1);
            if (slot < 0) {
                if (state == 2) continue;
                slot = allocSlot();
                if (slot < 0) continue;
                touchSlots.put(pid, slot);
                state = 0;
            }
            if (!remotePoint(e.getX(i), e.getY(i), point)) continue;
            body.append(',').append(slot).append(',').append(state)
                    .append(',').append(point[0]).append(',').append(point[1]);
            n++;
            if (state != 1) onlyMoves = false;
            if (state == 2) finished[nFinished++] = pid;
        }
        for (int k = 0; k < nFinished; k++) touchSlots.delete(finished[k]);
        if (n > 0) touch.frame("T," + n + body + "\n", onlyMoves);
        return true;
    }

    // ---- Touchscreen: touchpad mouse gestures ----

    private void cancelLongPress() {
        ui.removeCallbacks(longPress);
    }

    private void resetGesture() {
        cancelLongPress();
        if (leftDown && input != null) input.button('L', false);
        leftDown = false;
        longFired = false;
        scrolling = false;
        gestActive = false;
    }

    private void updateCenter(MotionEvent e, int skipIndex) {
        float sx = 0, sy = 0;
        int n = 0;
        for (int i = 0; i < e.getPointerCount(); i++) {
            if (i == skipIndex) continue;
            sx += e.getX(i);
            sy += e.getY(i);
            n++;
        }
        if (n > 0) {
            lastCx = sx / n;
            lastCy = sy / n;
        }
    }

    private boolean touchpadGesture(MotionEvent e) {
        switch (e.getActionMasked()) {
            case MotionEvent.ACTION_DOWN:
                resetGesture();
                gestActive = true;
                gestPointerId = e.getPointerId(0);
                startX = e.getX();
                startY = e.getY();
                sendPosition(startX, startY);
                ui.postDelayed(longPress, LONG_PRESS_MS);
                return true;
            case MotionEvent.ACTION_POINTER_DOWN:
                cancelLongPress();
                if (leftDown) {
                    input.button('L', false);
                    leftDown = false;
                }
                if (!scrolling) {
                    scrolling = true;
                    twoStart = e.getEventTime();
                    twoDist = 0;
                    accX = 0;
                    accY = 0;
                }
                updateCenter(e, -1);
                return true;
            case MotionEvent.ACTION_MOVE:
                if (scrolling) {
                    float oldX = lastCx, oldY = lastCy;
                    updateCenter(e, -1);
                    float dx = (lastCx - oldX) / density, dy = (lastCy - oldY) / density;
                    twoDist += Math.abs(dx) + Math.abs(dy);
                    if (twoDist < SCROLL_START_DP) return true;
                    accY += dy * SCROLL_GAIN;
                    accX -= dx * SCROLL_GAIN;
                    int wy = (int) accY, wx = (int) accX;
                    if (wy != 0) {
                        input.wheel(wy);
                        accY -= wy;
                    }
                    if (wx != 0) {
                        input.hwheel(wx);
                        accX -= wx;
                    }
                } else if (gestActive && !longFired) {
                    int idx = e.findPointerIndex(gestPointerId);
                    if (idx < 0) return true;
                    float px = e.getX(idx), py = e.getY(idx);
                    if (!leftDown) {
                        if (Math.hypot(px - startX, py - startY) < DRAG_START_DP * density) return true;
                        cancelLongPress();
                        input.button('L', true);
                        leftDown = true;
                    }
                    sendPosition(px, py);
                }
                return true;
            case MotionEvent.ACTION_POINTER_UP:
                if (scrolling) updateCenter(e, e.getActionIndex());
                return true;
            case MotionEvent.ACTION_UP:
                if (scrolling) {
                    if (twoDist < SCROLL_START_DP && e.getEventTime() - twoStart < TWO_FINGER_TAP_MS) {
                        input.button('R', true);
                        input.button('R', false);
                    }
                    resetGesture();
                } else if (gestActive) {
                    cancelLongPress();
                    if (!longFired) {
                        if (!leftDown) {
                            sendPosition(startX, startY);
                            input.button('L', true);
                            leftDown = true;
                        } else {
                            sendPosition(e.getX(), e.getY());
                        }
                        input.button('L', false);
                        leftDown = false;
                    }
                    longFired = false;
                    gestActive = false;
                }
                return true;
            case MotionEvent.ACTION_CANCEL:
                resetGesture();
                return true;
            default:
                return true;
        }
    }

    // ---- Keyboard and Back key ----

    @Override
    public boolean dispatchKeyEvent(KeyEvent event) {
        int keyCode = event.getKeyCode();
        if (keyCode == KeyEvent.KEYCODE_BACK && isBackFromMouse(event)) {
            return true;
        }

        int vk = KeyMap.fromAndroid(keyCode);
        if (vk != 0 && keyboard != null) {
            if (!keyboardViaRoot) {
                int action = event.getAction();
                if (action == KeyEvent.ACTION_DOWN) {
                    if (event.getRepeatCount() == 0 || keyboard.isHeld(vk)) keyboard.key(vk, true);
                } else if (action == KeyEvent.ACTION_UP) {
                    keyboard.key(vk, false);
                }
            }
            return true;
        }
        return super.dispatchKeyEvent(event);
    }

    private boolean isBackFromMouse(KeyEvent e) {
        if ((e.getSource() & InputDevice.SOURCE_MOUSE) == InputDevice.SOURCE_MOUSE) return true;
        InputDevice d = e.getDevice();
        if (d != null) {
            int s = d.getSources();
            if ((s & InputDevice.SOURCE_MOUSE) == InputDevice.SOURCE_MOUSE
                    && (s & InputDevice.SOURCE_KEYBOARD) != InputDevice.SOURCE_KEYBOARD) {
                return true;
            }
        }
        return rootRight
                && SystemClock.uptimeMillis() - RootMouseButton.lastBackLikeButtonUptime < BACK_SUPPRESS_MS;
    }

    // ---- Menu button ----

    private static GradientDrawable pillSurface(int color, float radiusPx, int strokeColor) {
        GradientDrawable g = new GradientDrawable();
        g.setColor(color);
        g.setCornerRadius(radiusPx);
        if (strokeColor != 0) g.setStroke(1, strokeColor);
        return g;
    }

    private void setupMenuButton() {
        int size = Math.round(48 * density);
        int pad = Math.round(10 * density);
        menuButton = new ImageButton(this);
        menuButton.setImageResource(R.drawable.menu_ico);
        menuButton.setScaleType(android.widget.ImageView.ScaleType.FIT_CENTER);
        menuButton.setBackground(pillSurface(0xB31E2025, size / 2f, 0x44C4C6CF));
        menuButton.setPadding(pad, pad, pad, pad);
        menuButton.setAlpha(0.85f);
        menuButton.setContentDescription(getString(R.string.disconnect_title));
        menuButton.setOnClickListener(v -> onBackPressed());
        final int slop = ViewConfiguration.get(this).getScaledTouchSlop();
        menuButton.setOnTouchListener((v, e) -> {
            switch (e.getActionMasked()) {
                case MotionEvent.ACTION_DOWN:
                    menuStartX = v.getX();
                    menuStartY = v.getY();
                    menuDownX = e.getRawX();
                    menuDownY = e.getRawY();
                    menuDragging = false;
                    v.setAlpha(1f);
                    return true;
                case MotionEvent.ACTION_MOVE: {
                    float dx = e.getRawX() - menuDownX, dy = e.getRawY() - menuDownY;
                    if (!menuDragging && Math.hypot(dx, dy) > slop) menuDragging = true;
                    if (menuDragging) placeMenuButton(menuStartX + dx, menuStartY + dy);
                    return true;
                }
                case MotionEvent.ACTION_UP:
                    v.setAlpha(0.85f);
                    if (menuDragging) {
                        menuMoved = true;
                        menuFracX = (v.getX() + v.getWidth() / 2f) / Math.max(1, stage.getWidth());
                        menuFracY = (v.getY() + v.getHeight() / 2f) / Math.max(1, stage.getHeight());
                    } else {
                        v.performClick();
                    }
                    return true;
                case MotionEvent.ACTION_CANCEL:
                    v.setAlpha(0.85f);
                    return true;
                default:
                    return true;
            }
        });
        stage.addView(menuButton, new FrameLayout.LayoutParams(size, size, Gravity.TOP | Gravity.LEFT));
    }

    private void placeMenuButton(float x, float y) {
        int w = stage.getWidth(), h = stage.getHeight();
        int size = menuButton.getLayoutParams().width;
        menuButton.setX(Math.max(0, Math.min(Math.max(0, w - size), x)));
        menuButton.setY(Math.max(0, Math.min(Math.max(0, h - size), y)));
    }

    private void positionMenuButton() {
        if (menuButton == null) return;
        int w = stage.getWidth(), h = stage.getHeight();
        if (w <= 0 || h <= 0) return;
        float half = menuButton.getLayoutParams().width / 2f;
        if (menuMoved) placeMenuButton(menuFracX * w - half, menuFracY * h - half);
        else placeMenuButton(8 * density, 8 * density);
    }

    // ---- Exit and window events ----

    private void onConnectionLost() {
        exitWithMessage(R.string.error_connection_lost);
    }

    private void onDisconnectedByPc() {
        exitWithMessage(R.string.error_disconnected_by_pc);
    }

    private void exitWithMessage(final int messageResId) {
        if (!exiting.compareAndSet(false, true)) return;
        running = false;
        runOnUiThread(() -> {
            if (isFinishing()) return;
            Toast.makeText(getApplicationContext(), messageResId, Toast.LENGTH_LONG).show();
            finish();
        });
    }

    @Override
    public void onBackPressed() {
        if (disconnectDialog != null && disconnectDialog.isShowing()) {
            disconnectDialog.dismiss();
            return;
        }
        ThemeManager.Palette p = ThemeManager.getPalette(this);
        disconnectDialog = new AlertDialog.Builder(this, ThemeManager.dialogThemeRes(p))
                .setTitle(R.string.disconnect_title)
                .setPositiveButton(R.string.dialog_yes, (d, w) -> finish())
                .setNegativeButton(R.string.dialog_no, (d, w) -> d.dismiss())
                .create();
        disconnectDialog.show();
        ThemeManager.styleDialog(disconnectDialog, p);
    }

    @Override
    public void onWindowFocusChanged(boolean hasFocus) {
        super.onWindowFocusChanged(hasFocus);
        if (rootMouseButton != null) rootMouseButton.setEnabled(hasFocus);
        if (rootKeyboard != null) rootKeyboard.setEnabled(hasFocus);
        if (!hasFocus && keyboard != null) keyboard.releaseAll();
        if (hasFocus) {
            getWindow().getDecorView().setSystemUiVisibility(
                    View.SYSTEM_UI_FLAG_LAYOUT_STABLE
                            | View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION
                            | View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN
                            | View.SYSTEM_UI_FLAG_HIDE_NAVIGATION
                            | View.SYSTEM_UI_FLAG_FULLSCREEN
                            | View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY);
        }
    }

    @Override
    public void onConfigurationChanged(Configuration newConfig) {
        super.onConfigurationChanged(newConfig);
        if (rotationFade != null) rotationFade.onConfigurationChanged(newConfig);
        if (newConfig.orientation == Configuration.ORIENTATION_PORTRAIT
                || newConfig.orientation == Configuration.ORIENTATION_LANDSCAPE) {
            ui.removeCallbacks(syncOrientationTask);
            syncOrientationFor(newConfig.orientation == Configuration.ORIENTATION_PORTRAIT);
        } else {
            scheduleSyncOrientation();
        }
    }

    @Override
    protected void onResume() {
        super.onResume();
        if (rotationFade != null) rotationFade.onResume();
        if (h264 && videoPaused && running) sendVideoCommand('R');
    }

    @Override
    protected void onPause() {
        if (rotationFade != null) rotationFade.onPause();
        if (surfaceView != null) MousePointer.restoreDefault(this, stage);
        if (keyboard != null) keyboard.releaseAll();
        resetGesture();
        if (h264 && running && socket != null && !videoPaused) sendVideoCommand('P');
        super.onPause();
    }

    @Override
    protected void onDestroy() {
        if (rotationFade != null) rotationFade.onDestroy();
        running = false;
        notifyResResult(false);
        if (batteryReporter != null) batteryReporter.stop();
        ui.removeCallbacksAndMessages(null);
        if (stage != null) MousePointer.restoreDefault(this, stage);
        if (rootMouseButton != null) rootMouseButton.setEnabled(false);
        if (rootKeyboard != null) rootKeyboard.setEnabled(false);
        if (rootReader != null) rootReader.stop();
        if (keyboard != null) {
            keyboard.releaseAll();
            keyboard.close();
        }
        if (input != null) input.close();
        if (touch != null) touch.close();
        if (audio != null) audio.stop();
        if (decoder != null) {
            final H264Decoder d = decoder;
            new Thread(d::release, "decoder-release").start();
        }
        netExec.shutdownNow();
        ctlExec.shutdownNow();
        if (disconnectDialog != null && disconnectDialog.isShowing()) disconnectDialog.dismiss();
        ConnectionUtil.closeAsync(control);
        ConnectionUtil.closeAsync(socket);
        super.onDestroy();
    }
}
