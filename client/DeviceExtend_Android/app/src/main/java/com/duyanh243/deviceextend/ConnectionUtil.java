package com.duyanh243.deviceextend;

import java.io.IOException;
import java.io.InputStream;
import java.net.Socket;

final class ConnectionUtil {
    private ConnectionUtil() {}

    static void closeAsync(final Socket s) {
        if (s == null) return;
        new Thread(() -> {
            try { s.close(); } catch (IOException ignored) { }
        }).start();
    }

    static void readFully(InputStream in, byte[] b, int len) throws IOException {
        int off = 0;
        while (off < len) {
            int n = in.read(b, off, len - off);
            if (n < 0) throw new IOException("EOF");
            off += n;
        }
    }
}
