package com.duyanh243.deviceextend;

import android.os.Process;

import java.io.BufferedReader;
import java.io.IOException;
import java.io.InputStream;
import java.io.InputStreamReader;
import java.io.OutputStream;
import java.net.InetSocketAddress;
import java.net.Socket;
import java.util.ArrayDeque;

abstract class LineClient {
    interface FailListener {
        void onFailed();
    }

    private final Object lock = new Object();
    private final ArrayDeque<String> events = new ArrayDeque<>();
    private boolean lastWasMoves;
    private volatile boolean running = true;
    private volatile boolean ready = false;
    private volatile Socket socket;

    final void start(final String host, final int port, final FailListener fail) {
        new Thread(() -> {
            Process.setThreadPriority(Process.THREAD_PRIORITY_URGENT_DISPLAY);
            Socket s = new Socket();
            socket = s;
            try {
                s.connect(new InetSocketAddress(host, port), 3000);
                s.setTcpNoDelay(true);
                OutputStream out = s.getOutputStream();
                if (wantsReplies()) {
                    final InputStream is = s.getInputStream();
                    new Thread(() -> readReplies(is), "line-client-rx").start();
                }
                ready = true;
                StringBuilder sb = new StringBuilder();
                while (running) {
                    sb.setLength(0);
                    synchronized (lock) {
                        while (events.isEmpty() && running) lock.wait();
                        if (!running) break;
                        for (String e : events) sb.append(e);
                        events.clear();
                        lastWasMoves = false;
                    }
                    out.write(sb.toString().getBytes("US-ASCII"));
                    out.flush();
                }
            } catch (IOException | InterruptedException e) {
                if (running && fail != null) fail.onFailed();
            } finally {
                ready = false;
                try { s.close(); } catch (IOException ignored) { }
            }
        }, "line-client").start();
    }

    boolean wantsReplies() {
        return false;
    }

    void onLine(String line) {}

    private void readReplies(InputStream is) {
        try {
            BufferedReader r = new BufferedReader(new InputStreamReader(is, "US-ASCII"));
            String line;
            while (running && (line = r.readLine()) != null) onLine(line.trim());
        } catch (IOException ignored) {
        }
    }

    final void post(String line, String coalescePrefix) {
        if (!ready) return;
        synchronized (lock) {
            if (coalescePrefix != null && !events.isEmpty() && events.peekLast().startsWith(coalescePrefix)) {
                events.removeLast();
            }
            events.addLast(line);
            lastWasMoves = false;
            lock.notify();
        }
    }

    final void postMoves(String line) {
        if (!ready) return;
        synchronized (lock) {
            if (lastWasMoves && !events.isEmpty()) events.removeLast();
            events.addLast(line);
            lastWasMoves = true;
            lock.notify();
        }
    }

    final void close() {
        running = false;
        synchronized (lock) {
            lock.notifyAll();
        }
        final Socket s = socket;
        if (s != null) {
            new Thread(() -> {
                try { s.close(); } catch (IOException ignored) { }
            }).start();
        }
    }
}
