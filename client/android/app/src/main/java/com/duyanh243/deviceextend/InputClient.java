package com.duyanh243.deviceextend;

final class InputClient extends LineClient {
    interface LockListener {
        void onLockChanged(boolean locked);
    }

    private volatile LockListener lockListener;

    void setLockListener(LockListener l) {
        lockListener = l;
    }

    @Override
    boolean wantsReplies() {
        return true;
    }

    @Override
    void onLine(String line) {
        LockListener l = lockListener;
        if (l == null) return;
        if (line.equals("LOCK,1")) l.onLockChanged(true);
        else if (line.equals("LOCK,0")) l.onLockChanged(false);
    }

    void relMove(int dx, int dy) {
        if (dx != 0 || dy != 0) post("R," + dx + "," + dy + "\n", null);
    }

    void move(int x, int y) {
        post("M," + x + "," + y + "\n", "M,");
    }

    void button(char button, boolean down) {
        post((down ? "D," : "U,") + button + "\n", null);
    }

    void wheel(int delta) {
        if (delta != 0) post("W," + delta + "\n", null);
    }

    void hwheel(int delta) {
        if (delta != 0) post("H," + delta + "\n", null);
    }
}
