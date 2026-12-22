package com.duyanh243.deviceextend;

import android.media.AudioAttributes;
import android.media.AudioFormat;
import android.media.AudioManager;
import android.media.AudioTrack;
import android.os.Build;
import android.os.SystemClock;

import java.io.IOException;
import java.io.InputStream;
import java.net.InetSocketAddress;
import java.net.Socket;
import java.util.Arrays;
import java.util.concurrent.atomic.AtomicInteger;

final class AudioPlayer {
    interface FailListener {
        void onFailed();
    }

    private static final int CHUNK_MS = 20;
    private static final int PREBUFFER_MS = 40;
    private static final int MAX_FILL_MS = 160;
    private static final int TRIM_TO_MS = 60;
    private static final int READ_BYTES = 8192;

    private volatile boolean running;
    private volatile Socket socket;
    private volatile AudioRing ring;
    private volatile int rate;
    private volatile int frameBytes;
    private volatile int worstGapMs;
    private final AtomicInteger underruns = new AtomicInteger();
    private final AtomicInteger trims = new AtomicInteger();

    // ---- Control ----

    void start(final String host, final int port, final FailListener fail) {
        if (running) return;
        running = true;
        new Thread(() -> run(host, port, fail), "audio-net").start();
    }

    void stop() {
        running = false;
        final Socket s = socket;
        if (s != null) ConnectionUtil.closeAsync(s);
    }

    String takeStats() {
        AudioRing r = ring;
        int bufMs = 0;
        if (r != null && frameBytes > 0 && rate > 0) bufMs = (int) ((long) r.count() / frameBytes * 1000 / rate);
        String t = "aud und " + underruns.getAndSet(0) + " trim " + trims.getAndSet(0)
                + " buf " + bufMs + "ms gap " + worstGapMs + "ms";
        worstGapMs = 0;
        return t;
    }

    // ---- Receiving ----

    private void run(String host, int port, FailListener fail) {
        Socket s = new Socket();
        socket = s;
        AudioTrack track = null;
        Thread player = null;
        boolean streaming = false;
        try {
            s.connect(new InetSocketAddress(host, port), 3000);
            s.setTcpNoDelay(true);
            InputStream in = s.getInputStream();
            byte[] hdr = new byte[8];
            ConnectionUtil.readFully(in, hdr, 8);
            int sampleRate = (hdr[0] & 0xFF) | ((hdr[1] & 0xFF) << 8) | ((hdr[2] & 0xFF) << 16) | ((hdr[3] & 0xFF) << 24);
            int channels = (hdr[4] & 0xFF) | ((hdr[5] & 0xFF) << 8);
            int bits = (hdr[6] & 0xFF) | ((hdr[7] & 0xFF) << 8);
            if (bits != 16 || (channels != 1 && channels != 2) || sampleRate < 8000 || sampleRate > 96000) {
                throw new IOException("bad audio header");
            }
            rate = sampleRate;
            frameBytes = channels * 2;
            final int chunkBytes = sampleRate * CHUNK_MS / 1000 * frameBytes;
            final int prebufBytes = sampleRate * PREBUFFER_MS / 1000 * frameBytes;
            final int maxFill = sampleRate * MAX_FILL_MS / 1000 * frameBytes;
            final int trimTo = sampleRate * TRIM_TO_MS / 1000 * frameBytes;
            final AudioRing r = new AudioRing(sampleRate * 2 * frameBytes);
            ring = r;
            track = createTrack(sampleRate, channels, chunkBytes * 3);
            final AudioTrack t = track;
            if (t.getState() != AudioTrack.STATE_INITIALIZED) throw new IOException("audio track failed");
            streaming = true;
            player = new Thread(() -> playLoop(t, r, chunkBytes, prebufBytes), "audio-play");
            player.start();

            byte[] buf = new byte[READ_BYTES + 8];
            int carry = 0;
            long lastRx = SystemClock.uptimeMillis();
            while (running) {
                int n = in.read(buf, carry, READ_BYTES);
                if (n < 0) break;
                long now = SystemClock.uptimeMillis();
                int gap = (int) (now - lastRx);
                if (gap > worstGapMs) worstGapMs = gap;
                lastRx = now;
                int total = carry + n;
                int usable = total / frameBytes * frameBytes;
                if (usable > 0) {
                    r.write(buf, 0, usable);
                    if (r.trim(maxFill, trimTo) > 0) trims.incrementAndGet();
                }
                carry = total - usable;
                if (carry > 0) System.arraycopy(buf, usable, buf, 0, carry);
            }
        } catch (IOException | RuntimeException e) {
            if (running && !streaming && fail != null) fail.onFailed();
        } finally {
            running = false;
            ConnectionUtil.closeAsync(s);
            if (player != null) {
                try { player.join(500); } catch (InterruptedException ignored) { }
            }
            if (track != null) {
                try { track.stop(); } catch (IllegalStateException ignored) { }
                track.release();
            }
            ring = null;
        }
    }

    // ---- Playback ----

    private void playLoop(AudioTrack t, AudioRing r, int chunkBytes, int prebufBytes) {
        byte[] chunk = new byte[chunkBytes];
        boolean playing = false;
        try {
            t.play();
            while (running) {
                if (!playing && r.count() >= prebufBytes) playing = true;
                int got = playing ? r.read(chunk, 0, chunkBytes) : 0;
                if (got < chunkBytes) {
                    if (playing) {
                        underruns.incrementAndGet();
                        playing = false;
                    }
                    Arrays.fill(chunk, got, chunkBytes, (byte) 0);
                }
                if (t.write(chunk, 0, chunkBytes) < 0) break;
            }
        } catch (IllegalStateException ignored) {
        }
    }

    private static AudioTrack createTrack(int sampleRate, int channels, int wantedBytes) {
        int mask = channels == 1 ? AudioFormat.CHANNEL_OUT_MONO : AudioFormat.CHANNEL_OUT_STEREO;
        int min = AudioTrack.getMinBufferSize(sampleRate, mask, AudioFormat.ENCODING_PCM_16BIT);
        int size = Math.max(min > 0 ? min : 0, wantedBytes);
        if (Build.VERSION.SDK_INT >= 26) {
            try {
                return new AudioTrack.Builder()
                        .setAudioAttributes(new AudioAttributes.Builder()
                                .setUsage(AudioAttributes.USAGE_MEDIA)
                                .setContentType(AudioAttributes.CONTENT_TYPE_MUSIC)
                                .build())
                        .setAudioFormat(new AudioFormat.Builder()
                                .setSampleRate(sampleRate)
                                .setEncoding(AudioFormat.ENCODING_PCM_16BIT)
                                .setChannelMask(mask)
                                .build())
                        .setBufferSizeInBytes(size)
                        .setTransferMode(AudioTrack.MODE_STREAM)
                        .setPerformanceMode(AudioTrack.PERFORMANCE_MODE_LOW_LATENCY)
                        .build();
            } catch (RuntimeException ignored) {
            }
        }
        return new AudioTrack(AudioManager.STREAM_MUSIC, sampleRate, mask,
                AudioFormat.ENCODING_PCM_16BIT, size, AudioTrack.MODE_STREAM);
    }
}
