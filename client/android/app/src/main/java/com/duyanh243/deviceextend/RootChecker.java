package com.duyanh243.deviceextend;

import android.os.Handler;
import android.os.Looper;

import java.io.BufferedReader;
import java.io.DataOutputStream;
import java.io.InputStreamReader;
import java.util.concurrent.atomic.AtomicBoolean;

final class RootChecker {
    static final int TIMEOUT_MS = 10000;

    interface Listener {
        void onRootDetected();
        void onRootNotFound();
    }

    private final AtomicBoolean finished = new AtomicBoolean(false);
    private final Handler main = new Handler(Looper.getMainLooper());
    private final Runnable timeout = () -> finish(false);
    private volatile Process process;
    private Listener listener;

    void start(Listener l) {
        listener = l;
        main.postDelayed(timeout, TIMEOUT_MS);
        new Thread(() -> {
            boolean root = false;
            try {
                Process p = Runtime.getRuntime().exec("su");
                process = p;
                if (finished.get()) {
                    p.destroy();
                    return;
                }
                DataOutputStream os = new DataOutputStream(p.getOutputStream());
                os.writeBytes("id\nexit\n");
                os.flush();
                BufferedReader r = new BufferedReader(new InputStreamReader(p.getInputStream()));
                String line;
                while ((line = r.readLine()) != null) {
                    if (line.contains("uid=0")) root = true;
                }
                p.waitFor();
            } catch (Exception ignored) {
            }
            final boolean result = root;
            main.post(() -> finish(result));
        }, "root-check").start();
    }

    void cancel() {
        if (finished.compareAndSet(false, true)) {
            main.removeCallbacks(timeout);
            destroyProcess();
        }
    }

    private void finish(boolean root) {
        if (!finished.compareAndSet(false, true)) return;
        main.removeCallbacks(timeout);
        destroyProcess();
        if (root) listener.onRootDetected();
        else listener.onRootNotFound();
    }

    private void destroyProcess() {
        final Process p = process;
        if (p != null) {
            new Thread(p::destroy).start();
        }
    }
}
