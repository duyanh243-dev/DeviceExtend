package com.duyanh243.deviceextend;

final class AudioRing {
    private final byte[] buf;
    private int head;
    private int count;

    AudioRing(int capacity) {
        buf = new byte[capacity];
    }

    synchronized int count() {
        return count;
    }

    synchronized void write(byte[] src, int off, int len) {
        if (len >= buf.length) {
            off += len - buf.length;
            len = buf.length;
            head = 0;
            count = 0;
        }
        int overflow = count + len - buf.length;
        if (overflow > 0) drop(overflow);
        int tail = (head + count) % buf.length;
        int first = Math.min(len, buf.length - tail);
        System.arraycopy(src, off, buf, tail, first);
        if (len > first) System.arraycopy(src, off + first, buf, 0, len - first);
        count += len;
    }

    synchronized int read(byte[] dst, int off, int len) {
        int n = Math.min(len, count);
        int first = Math.min(n, buf.length - head);
        System.arraycopy(buf, head, dst, off, first);
        if (n > first) System.arraycopy(buf, 0, dst, off + first, n - first);
        drop(n);
        return n;
    }

    synchronized int trim(int maxFill, int trimTo) {
        if (count <= maxFill) return 0;
        int cut = count - trimTo;
        drop(cut);
        return cut;
    }

    private void drop(int n) {
        head = (head + n) % buf.length;
        count -= n;
    }
}
