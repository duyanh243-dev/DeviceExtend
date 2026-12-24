package com.duyanh243.deviceextend;

import android.media.MediaCodec;
import android.media.MediaCodecInfo;
import android.media.MediaCodecList;
import android.media.MediaFormat;
import android.os.Build;
import android.os.SystemClock;
import android.view.Surface;

import java.io.IOException;
import java.nio.ByteBuffer;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;

final class H264Decoder {
    interface SizeListener {
        void onSize(int width, int height);
    }

    interface ErrorListener {
        void onFatalError();
    }

    interface FrameListener {
        void onFrameRendered(int width, int height);
    }

    private static final String MIME = "video/avc";
    private static final int INPUT_TIMEOUT_US = 8000;
    private static final int OUTPUT_TIMEOUT_US = 10000;
    private static final int MAX_CACHED_KEY_BYTES = 2 * 1024 * 1024;
    private static final int STALL_FRAMES = 45;
    private static final long STALL_MS = 2500;
    private static final byte[] START_CODE = { 0, 0, 0, 1 };

    private static final int TIER_HW_LOW_LATENCY = 0;
    private static final int TIER_HW_SAFE = 1;
    private static final int TIER_SW_SAFE = 2;

    private final Object lock = new Object();
    private final SizeListener sizeListener;
    private final ErrorListener errorListener;
    private final FrameListener frameListener;
    private Surface surface;
    private MediaCodec codec;
    private Thread outThread;
    private volatile boolean outRunning;
    private volatile boolean codecFailed;
    private volatile int outW, outH;
    private volatile boolean notifyNextFrame = false;
    private byte[] sps;
    private byte[] pps;
    private byte[] lastKeyAu;
    private int lastKeyVclBytes;
    private byte[] lastKeySps;
    private byte[] lastKeyPps;
    private boolean needKey = true;
    private boolean needLargerInput = false;
    private int minTier = TIER_HW_LOW_LATENCY;
    private int activeTier = -1;
    private int submittedSinceStart = 0;
    private long startedAtMs = 0;
    private volatile int renderedSinceStart = 0;
    private volatile int renderedCount = 0;
    private volatile int dropped = 0;
    private boolean fatalNotified = false;

    H264Decoder(SizeListener listener) {
        this(listener, null, null);
    }

    H264Decoder(SizeListener listener, ErrorListener errorListener) {
        this(listener, errorListener, null);
    }

    H264Decoder(SizeListener listener, ErrorListener errorListener, FrameListener frameListener) {
        this.sizeListener = listener;
        this.errorListener = errorListener;
        this.frameListener = frameListener;
    }

    // ---- Resolution helper for auto-resolution sync ----

    static int[] clampResolution(int w, int h) {
        int ew = Math.max(16, w & ~1);
        int eh = Math.max(16, h & ~1);
        try {
            List<MediaCodecInfo> hwDecoders = findAvcDecoders(false);
            if (hwDecoders.isEmpty()) return new int[] { ew, eh };

            long bestArea = 0;
            MediaCodecInfo.VideoCapabilities bestCaps = null;
            for (MediaCodecInfo info : hwDecoders) {
                MediaCodecInfo.VideoCapabilities caps = safeVideoCaps(info);
                if (caps == null) continue;
                try {
                    if (caps.isSizeSupported(ew, eh)) {
                        return new int[] { ew, eh };
                    }
                } catch (RuntimeException ignored) {
                }
                int maxW = caps.getSupportedWidths().getUpper();
                int maxH = caps.getSupportedHeights().getUpper();
                long area = (long) maxW * maxH;
                if (area > bestArea) {
                    bestArea = area;
                    bestCaps = caps;
                }
            }

            if (bestCaps == null) return new int[] { ew, eh };
            // Scale down proportionally while keeping even dimensions until the HW decoder accepts it.
            int maxW = bestCaps.getSupportedWidths().getUpper();
            int maxH = bestCaps.getSupportedHeights().getUpper();
            float scale = Math.min(1f, Math.min(maxW / (float) ew, maxH / (float) eh));
            for (int step = 0; step < 12; step++) {
                int sw = Math.max(16, Math.round(ew * scale) & ~1);
                int sh = Math.max(16, Math.round(eh * scale) & ~1);
                try {
                    if (bestCaps.isSizeSupported(sw, sh)) {
                        return new int[] { sw, sh };
                    }
                } catch (RuntimeException ignored) {
                }
                scale *= 0.9f;
            }
        } catch (RuntimeException ignored) {
        }
        return new int[] { ew, eh };
    }

    private static boolean isSoftwareDecoder(MediaCodecInfo info) {
        if (Build.VERSION.SDK_INT >= 29) {
            try {
                if (info.isSoftwareOnly()) return true;
                if (info.isHardwareAccelerated()) return false;
            } catch (RuntimeException ignored) {
            }
        }
        String name = info.getName().toLowerCase();
        return name.startsWith("omx.google.")
                || name.startsWith("c2.android.")
                || name.startsWith("omx.ffmpeg.")
                || name.contains(".sw.");
    }

    private static List<MediaCodecInfo> findAvcDecoders(boolean software) {
        List<MediaCodecInfo> out = new ArrayList<>();
        try {
            MediaCodecList list = new MediaCodecList(MediaCodecList.ALL_CODECS);
            for (MediaCodecInfo info : list.getCodecInfos()) {
                if (info.isEncoder()) continue;
                boolean supportsAvc = false;
                for (String type : info.getSupportedTypes()) {
                    if (MIME.equalsIgnoreCase(type)) {
                        supportsAvc = true;
                        break;
                    }
                }
                if (!supportsAvc) continue;
                if (isSoftwareDecoder(info) == software) {
                    out.add(info);
                }
            }
        } catch (RuntimeException ignored) {
        }
        return out;
    }

    private static MediaCodecInfo.VideoCapabilities safeVideoCaps(MediaCodecInfo info) {
        try {
            MediaCodecInfo.CodecCapabilities cc = info.getCapabilitiesForType(MIME);
            return cc != null ? cc.getVideoCapabilities() : null;
        } catch (RuntimeException e) {
            return null;
        }
    }

    // ---- Surface and lifecycle ----

    void setSurface(Surface s) {
        Surface valid = (s != null && s.isValid()) ? s : null;
        synchronized (lock) {
            if (surface == valid) return;
            stopLocked();
            surface = valid;
            if (valid != null) {
                startLocked(true);
            }
        }
    }

    void release() {
        synchronized (lock) {
            stopLocked();
            surface = null;
            lastKeyAu = null;
            lastKeySps = null;
            lastKeyPps = null;
            lastKeyVclBytes = 0;
        }
    }

    int takeDropped() {
        int d = dropped;
        dropped = 0;
        return d;
    }

    int takeRendered() {
        int r = renderedCount;
        renderedCount = 0;
        return r;
    }

    String getModeLabel() {
        int t = activeTier;
        if (t == TIER_HW_LOW_LATENCY) return "HW-LL";
        if (t == TIER_HW_SAFE) return "HW";
        if (t == TIER_SW_SAFE) return "SW";
        return "OFF";
    }

    private MediaFormat buildFormat(int w, int h, String codecName, int tier, boolean setMaxInput) {
        MediaFormat f = MediaFormat.createVideoFormat(MIME, w, h);
        f.setByteBuffer("csd-0", ByteBuffer.wrap(withStartCode(sps)));
        f.setByteBuffer("csd-1", ByteBuffer.wrap(withStartCode(pps)));
        if (setMaxInput) {
            int maxInput = Math.max(512 * 1024, Math.min(4 * 1024 * 1024, w * h));
            f.setInteger(MediaFormat.KEY_MAX_INPUT_SIZE, maxInput);
        }
        if (tier == TIER_HW_LOW_LATENCY) {
            if (Build.VERSION.SDK_INT >= 23) {
                f.setInteger(MediaFormat.KEY_PRIORITY, 0);
                f.setInteger(MediaFormat.KEY_OPERATING_RATE, 60);
            }
            if (Build.VERSION.SDK_INT >= 30) {
                f.setInteger(MediaFormat.KEY_LOW_LATENCY, 1);
            }
            if (codecName != null) {
                String lower = codecName.toLowerCase();
                if (lower.contains("qcom") || lower.contains("qti")) {
                    f.setInteger("vendor.qti-ext-dec-low-latency.enable", 1);
                } else if (lower.contains("exynos")) {
                    f.setInteger("vendor.rtc-ext-dec-low-latency.enable", 1);
                }
            }
        }
        return f;
    }

    private MediaCodec tryOpenCodec(String name, int w, int h, int tier, boolean setMaxInput) {
        MediaCodec c = null;
        try {
            c = (name != null) ? MediaCodec.createByCodecName(name) : MediaCodec.createDecoderByType(MIME);
            MediaFormat f = buildFormat(w, h, c.getName(), tier, setMaxInput);
            c.configure(f, surface, null, 0);
            c.start();
            return c;
        } catch (IOException | RuntimeException e) {
            if (c != null) {
                try { c.release(); } catch (RuntimeException ignored) { }
            }
            return null;
        }
    }

    private void startLocked(boolean replayCachedKey) {
        if (codec != null || surface == null || !surface.isValid() || sps == null || pps == null) return;
        int[] size = SpsParser.parseSize(sps);
        int w = size != null ? (size[0] & ~1) : 1280;
        int h = size != null ? (size[1] & ~1) : 720;
        if (w < 16) w = 1280;
        if (h < 16) h = 720;

        List<MediaCodecInfo> hwList = findAvcDecoders(false);
        List<MediaCodecInfo> swList = findAvcDecoders(true);

        MediaCodec opened = null;
        int chosenTier = -1;

        for (int tier = minTier; tier <= TIER_SW_SAFE && opened == null; tier++) {
            boolean wantSw = (tier == TIER_SW_SAFE);
            List<MediaCodecInfo> candidates = wantSw ? swList : hwList;

            for (MediaCodecInfo info : candidates) {
                if (!wantSw) {
                    MediaCodecInfo.VideoCapabilities caps = safeVideoCaps(info);
                    if (caps != null) {
                        try {
                            if (!caps.isSizeSupported(w, h)) continue;
                        } catch (RuntimeException ignored) {
                        }
                    }
                }
                opened = tryOpenCodec(info.getName(), w, h, tier, needLargerInput);
                if (opened == null && needLargerInput) {
                    // Some decoders reject custom KEY_MAX_INPUT_SIZE; retry without it.
                    opened = tryOpenCodec(info.getName(), w, h, tier, false);
                }
                if (opened != null) {
                    chosenTier = tier;
                    break;
                }
            }

            // If no explicit HW candidate matched isSizeSupported, still try default decoder once on HW_SAFE.
            if (opened == null && tier == TIER_HW_SAFE) {
                opened = tryOpenCodec(null, w, h, TIER_HW_SAFE, needLargerInput);
                if (opened != null) chosenTier = TIER_HW_SAFE;
            }
        }

        if (opened == null) {
            activeTier = -1;
            if (!fatalNotified && errorListener != null) {
                fatalNotified = true;
                errorListener.onFatalError();
            }
            return;
        }

        codec = opened;
        activeTier = chosenTier;
        codecFailed = false;
        needKey = true;
        submittedSinceStart = 0;
        renderedSinceStart = 0;
        startedAtMs = SystemClock.uptimeMillis();
        outW = w;
        outH = h;
        notifyNextFrame = (frameListener != null);
        outRunning = true;
        final MediaCodec mine = opened;
        outThread = new Thread(() -> drain(mine), "h264-out");
        outThread.start();
        if (sizeListener != null) sizeListener.onSize(w, h);

        // If an IDR arrived before the Surface was ready or during fallback restart, render it immediately.
        if (replayCachedKey && lastKeyAu != null && lastKeyVclBytes > 0
                && Arrays.equals(lastKeySps, sps) && Arrays.equals(lastKeyPps, pps)) {
            queueAccessUnitLocked(lastKeyAu, lastKeyAu.length, true, lastKeyVclBytes);
        }
    }

    private void stopLocked() {
        MediaCodec c = codec;
        if (c == null) return;
        codec = null;
        activeTier = -1;
        outRunning = false;
        Thread t = outThread;
        outThread = null;
        if (t != null) {
            try { t.join(500); } catch (InterruptedException ignored) { }
        }
        try { c.stop(); } catch (RuntimeException ignored) { }
        try { c.release(); } catch (RuntimeException ignored) { }
    }

    private void escalateTierLocked() {
        int failedTier = activeTier >= 0 ? activeTier : minTier;
        stopLocked();
        if (failedTier < TIER_SW_SAFE) {
            minTier = failedTier + 1;
        } else {
            minTier = TIER_SW_SAFE;
        }
        needKey = true;
    }

    private static byte[] withStartCode(byte[] nal) {
        byte[] out = new byte[4 + nal.length];
        System.arraycopy(START_CODE, 0, out, 0, 4);
        System.arraycopy(nal, 0, out, 4, nal.length);
        return out;
    }

    // ---- Access units ----

    void submit(byte[] d, int len) {
        synchronized (lock) {
            int pos = 0;
            int vclBytes = 0;
            boolean key = false;
            boolean spsChanged = false;
            boolean ppsChanged = false;
            byte[] newSps = sps;
            byte[] newPps = pps;

            while (pos + 4 <= len) {
                int n = ((d[pos] & 0xFF) << 24) | ((d[pos + 1] & 0xFF) << 16)
                        | ((d[pos + 2] & 0xFF) << 8) | (d[pos + 3] & 0xFF);
                pos += 4;
                if (n <= 0 || pos + n > len) break;
                int type = d[pos] & 0x1F;
                if (type == 7) {
                    if (!sameBytes(newSps, d, pos, n)) {
                        newSps = Arrays.copyOfRange(d, pos, pos + n);
                        spsChanged = true;
                    }
                } else if (type == 8) {
                    if (!sameBytes(newPps, d, pos, n)) {
                        newPps = Arrays.copyOfRange(d, pos, pos + n);
                        ppsChanged = true;
                    }
                } else if (type == 1 || type == 5) {
                    vclBytes += 4 + n;
                    if (type == 5) key = true;
                }
                pos += n;
            }

            if (spsChanged || ppsChanged) {
                stopLocked();
                sps = newSps;
                pps = newPps;
                fatalNotified = false;
                needLargerInput = false;
                if (!key) {
                    lastKeyAu = null;
                    lastKeySps = null;
                    lastKeyPps = null;
                    lastKeyVclBytes = 0;
                }
            }

            // Always cache the latest IDR even if Surface isn't created yet.
            if (key && vclBytes > 0 && sps != null && pps != null && len <= MAX_CACHED_KEY_BYTES) {
                lastKeyAu = Arrays.copyOf(d, len);
                lastKeyVclBytes = vclBytes;
                lastKeySps = sps;
                lastKeyPps = pps;
            }

            // Recover if the output thread hit a CodecException/IllegalStateException.
            if (codec != null && codecFailed) {
                escalateTierLocked();
            }

            // Recover if a hardware decoder silently outputs zero frames (common black-screen quirk).
            if (codec != null && activeTier < TIER_SW_SAFE
                    && renderedSinceStart == 0
                    && submittedSinceStart >= STALL_FRAMES
                    && (SystemClock.uptimeMillis() - startedAtMs) >= STALL_MS) {
                escalateTierLocked();
            }

            if (codec == null) startLocked(!key);
            if (codec == null || vclBytes == 0) return;
            if (needKey && !key) {
                dropped++;
                return;
            }
            queueAccessUnitLocked(d, len, key, vclBytes);
        }
    }

    private void queueAccessUnitLocked(byte[] d, int len, boolean key, int vclBytes) {
        if (codec == null || vclBytes == 0) return;
        try {
            int idx = codec.dequeueInputBuffer(INPUT_TIMEOUT_US);
            if (idx < 0) {
                needKey = true;
                dropped++;
                return;
            }
            ByteBuffer in = codec.getInputBuffer(idx);
            if (in == null) {
                codec.queueInputBuffer(idx, 0, 0, 0, 0);
                needKey = true;
                dropped++;
                return;
            }

            int csdBytes = (key && sps != null && pps != null) ? (8 + sps.length + pps.length) : 0;
            boolean prependCsd = csdBytes > 0 && in.capacity() >= csdBytes + vclBytes;
            int totalBytes = vclBytes + (prependCsd ? csdBytes : 0);

            if (in.capacity() < vclBytes) {
                codec.queueInputBuffer(idx, 0, 0, 0, 0);
                needKey = true;
                dropped++;
                if (!needLargerInput) {
                    needLargerInput = true;
                    stopLocked();
                } else {
                    escalateTierLocked();
                }
                return;
            }

            in.clear();
            if (prependCsd) {
                in.put(START_CODE);
                in.put(sps);
                in.put(START_CODE);
                in.put(pps);
            }
            int p = 0;
            while (p + 4 <= len) {
                int n = ((d[p] & 0xFF) << 24) | ((d[p + 1] & 0xFF) << 16)
                        | ((d[p + 2] & 0xFF) << 8) | (d[p + 3] & 0xFF);
                p += 4;
                if (n <= 0 || p + n > len) break;
                int type = d[p] & 0x1F;
                if (type == 1 || type == 5) {
                    in.put(START_CODE);
                    in.put(d, p, n);
                }
                p += n;
            }
            int flags = key ? MediaCodec.BUFFER_FLAG_KEY_FRAME : 0;
            codec.queueInputBuffer(idx, 0, totalBytes, System.nanoTime() / 1000, flags);
            submittedSinceStart++;
            if (key) needKey = false;
        } catch (RuntimeException e) {
            escalateTierLocked();
        }
    }

    private static boolean sameBytes(byte[] a, byte[] d, int off, int n) {
        if (a == null || a.length != n) return false;
        for (int i = 0; i < n; i++) {
            if (a[i] != d[off + i]) return false;
        }
        return true;
    }

    // ---- Output ----

    private void drain(MediaCodec c) {
        MediaCodec.BufferInfo info = new MediaCodec.BufferInfo();
        try {
            while (outRunning) {
                int idx = c.dequeueOutputBuffer(info, OUTPUT_TIMEOUT_US);
                if (idx == MediaCodec.INFO_OUTPUT_FORMAT_CHANGED) {
                    reportSize(c.getOutputFormat());
                    continue;
                }
                if (idx < 0) continue;
                int next;
                while ((next = c.dequeueOutputBuffer(info, 0)) >= 0) {
                    c.releaseOutputBuffer(idx, false);
                    dropped++;
                    idx = next;
                }
                c.releaseOutputBuffer(idx, true);
                renderedSinceStart++;
                renderedCount++;
                if (notifyNextFrame && frameListener != null && outW > 0 && outH > 0) {
                    notifyNextFrame = false;
                    frameListener.onFrameRendered(outW, outH);
                }
                if (next == MediaCodec.INFO_OUTPUT_FORMAT_CHANGED) reportSize(c.getOutputFormat());
            }
        } catch (RuntimeException e) {
            if (outRunning && codec == c) {
                codecFailed = true;
            }
        }
    }

    private void reportSize(MediaFormat f) {
        try {
            int w = f.getInteger(MediaFormat.KEY_WIDTH);
            int h = f.getInteger(MediaFormat.KEY_HEIGHT);
            if (f.containsKey("crop-left") && f.containsKey("crop-right")
                    && f.containsKey("crop-top") && f.containsKey("crop-bottom")) {
                int cw = f.getInteger("crop-right") - f.getInteger("crop-left") + 1;
                int ch = f.getInteger("crop-bottom") - f.getInteger("crop-top") + 1;
                if (cw > 0 && ch > 0) {
                    w = cw;
                    h = ch;
                }
            }
            if (w > 0 && h > 0) {
                outW = w;
                outH = h;
                if (frameListener != null) notifyNextFrame = true;
                if (sizeListener != null) sizeListener.onSize(w, h);
            }
        } catch (RuntimeException ignored) {
        }
    }
}
