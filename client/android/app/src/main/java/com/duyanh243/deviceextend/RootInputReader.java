package com.duyanh243.deviceextend;

import java.io.FileInputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;

final class RootInputReader {
    interface Listener {
        void onKey(int code, int value);

        void onDied();
    }

    interface RelListener {
        void onRelMove(int dx, int dy);
    }

    private static final int EV_SYN = 0x00;
    private static final int EV_KEY = 0x01;
    private static final int EV_REL = 0x02;
    private static final int REL_X = 0x00;
    private static final int REL_Y = 0x01;

    private static final int INPUT_EVENT_SIZE_OVERRIDE = 0;

    private final Listener listener;
    private volatile boolean running = true;
    private volatile Process process;
    private volatile OutputStream shellIn;
    private volatile RelListener relListener;
    private int relX, relY;

    RootInputReader(Listener listener) {
        this.listener = listener;
    }

    void setRelListener(RelListener l) {
        relListener = l;
    }

    void start() {
        new Thread(() -> {
            try {
                final int size = eventSize();
                Process p = Runtime.getRuntime().exec("su");
                process = p;
                if (!running) {
                    p.destroy();
                    return;
                }
                OutputStream os = p.getOutputStream();
                shellIn = os;

                os.write(("P=\"\"; for f in /dev/input/event*; do /system/bin/cat \"$f\" 2>/dev/null & P=\"$P $!\"; done\n")
                        .getBytes("US-ASCII"));
                os.flush();

                InputStream in = p.getInputStream();
                byte[] buf = new byte[8192];
                int have = 0;
                while (running) {
                    int n = in.read(buf, have, buf.length - have);
                    if (n < 0) break;
                    have += n;
                    int pos = 0;
                    while (have - pos >= size) {
                        handleRecord(buf, pos, size);
                        pos += size;
                    }
                    if (pos > 0) {
                        System.arraycopy(buf, pos, buf, 0, have - pos);
                        have -= pos;
                    }
                }
            } catch (IOException ignored) {
            }
            if (running) {
                running = false;
                listener.onDied();
            }
            shutdownShell();
        }, "root-input").start();
    }

    void stop() {
        running = false;
        shutdownShell();
    }

    private void shutdownShell() {
        final Process p = process;
        final OutputStream os = shellIn;
        if (p == null) return;
        new Thread(() -> {
            try {
                if (os != null) {
                    os.write("kill $P\nexit\n".getBytes("US-ASCII"));
                    os.flush();
                }
                Thread.sleep(200);
            } catch (IOException | InterruptedException ignored) {
            }
            p.destroy();
        }).start();
    }

    private static int eventSize() {
        if (INPUT_EVENT_SIZE_OVERRIDE != 0) return INPUT_EVENT_SIZE_OVERRIDE;

        try (FileInputStream in = new FileInputStream("/system/bin/cat")) {
            byte[] h = new byte[5];
            if (in.read(h) == 5 && h[0] == 0x7f && h[1] == 'E' && h[2] == 'L' && h[3] == 'F') {
                return h[4] == 2 ? 24 : 16;
            }
        } catch (IOException ignored) {
        }
        if (android.os.Build.VERSION.SDK_INT >= 23) {
            return android.os.Process.is64Bit() ? 24 : 16;
        }
        return 16;
    }

    private void handleRecord(byte[] b, int pos, int size) {
        int o = pos + size - 8;
        int type = (b[o] & 0xFF) | ((b[o + 1] & 0xFF) << 8);
        if (type == EV_REL || type == EV_SYN) {
            int rcode = (b[o + 2] & 0xFF) | ((b[o + 3] & 0xFF) << 8);
            int rvalue = (b[o + 4] & 0xFF) | ((b[o + 5] & 0xFF) << 8)
                    | ((b[o + 6] & 0xFF) << 16) | ((b[o + 7] & 0xFF) << 24);
            if (type == EV_REL) {
                if (rcode == REL_X) relX += rvalue;
                else if (rcode == REL_Y) relY += rvalue;
            } else if (relX != 0 || relY != 0) {
                RelListener rl = relListener;
                int dx = relX, dy = relY;
                relX = 0;
                relY = 0;
                if (rl != null) rl.onRelMove(dx, dy);
            }
            return;
        }
        if (type != EV_KEY) return;
        int code = (b[o + 2] & 0xFF) | ((b[o + 3] & 0xFF) << 8);
        int value = (b[o + 4] & 0xFF) | ((b[o + 5] & 0xFF) << 8)
                | ((b[o + 6] & 0xFF) << 16) | ((b[o + 7] & 0xFF) << 24);
        listener.onKey(code, value);
    }
}
