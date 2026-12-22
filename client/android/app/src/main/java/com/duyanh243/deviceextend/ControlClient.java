package com.duyanh243.deviceextend;

import java.io.IOException;
import java.io.InputStream;
import java.net.InetSocketAddress;
import java.net.Socket;
import java.nio.charset.Charset;

import javax.crypto.Mac;
import javax.crypto.spec.SecretKeySpec;

final class ControlClient {
    static final int CONNECT_TIMEOUT_MS = 2500;
    static final int CHALLENGE_TIMEOUT_MS = 5000;
    static final int APPROVAL_TIMEOUT_MS = 40000;
    static final int RES_TIMEOUT_MS = 15000;

    private static final Charset UTF8 = Charset.forName("UTF-8");

    enum Status {
        OK,
        PIN_REQUIRED,
        DENIED,
        CANCELLED,
        FAILED
    }

    static final class HandshakeResult {
        final Status status;
        final Socket socket;
        final String denyReason;

        private HandshakeResult(Status status, Socket socket, String denyReason) {
            this.status = status;
            this.socket = socket;
            this.denyReason = denyReason;
        }

        static HandshakeResult ok(Socket s) {
            return new HandshakeResult(Status.OK, s, null);
        }

        static HandshakeResult pinRequired() {
            return new HandshakeResult(Status.PIN_REQUIRED, null, "PIN");
        }

        static HandshakeResult denied(String reason) {
            return new HandshakeResult(Status.DENIED, null, reason != null ? reason : "");
        }

        static HandshakeResult cancelled() {
            return new HandshakeResult(Status.CANCELLED, null, null);
        }

        static HandshakeResult failed() {
            return new HandshakeResult(Status.FAILED, null, null);
        }
    }

    interface Listener {
        void onSocketOpened(Socket socket);
        void onWaitingApproval();
        boolean isCancelled();
    }

    private ControlClient() {}

    static String computeMac(String pin, String nonce, String deviceId) {
        try {
            Mac mac = Mac.getInstance("HmacSHA256");
            mac.init(new SecretKeySpec(pin.getBytes(UTF8), "HmacSHA256"));
            byte[] digest = mac.doFinal((nonce + ":" + deviceId).getBytes(UTF8));
            StringBuilder sb = new StringBuilder(digest.length * 2);
            for (byte b : digest) {
                int v = b & 0xFF;
                sb.append(Character.forDigit(v >>> 4, 16));
                sb.append(Character.forDigit(v & 0x0F, 16));
            }
            return sb.toString();
        } catch (Exception e) {
            return "";
        }
    }

    static HandshakeResult handshakeAndNegotiate(
            String host,
            int port,
            String deviceId,
            String deviceName,
            String pin,
            int width,
            int height,
            Listener listener) {
        String safeName = AppSettings.sanitizeDeviceName(deviceName);
        if (safeName.isEmpty()) safeName = "Android";

        Socket s = new Socket();
        if (listener != null) listener.onSocketOpened(s);
        try {
            s.connect(new InetSocketAddress(host, port), CONNECT_TIMEOUT_MS);
            s.setTcpNoDelay(true);
            if (isCancelled(listener)) {
                ConnectionUtil.closeAsync(s);
                return HandshakeResult.cancelled();
            }

            if (!writeLineRaw(s, "HELLO," + deviceId + "," + safeName)) {
                ConnectionUtil.closeAsync(s);
                return HandshakeResult.failed();
            }

            s.setSoTimeout(CHALLENGE_TIMEOUT_MS);
            InputStream in = s.getInputStream();
            String reply = readLine(in, 256);
            if (isCancelled(listener)) {
                ConnectionUtil.closeAsync(s);
                return HandshakeResult.cancelled();
            }

            if (reply == null) {
                // Legacy server may have closed on unknown HELLO command.
                ConnectionUtil.closeAsync(s);
                return legacyNegotiate(host, port, width, height, listener);
            }

            if (reply.startsWith("OK")) {
                // Security disabled / server already accepted directly.
                s.setSoTimeout(0);
                return HandshakeResult.ok(s);
            }

            if (reply.startsWith("ERR")) {
                // Legacy server doesn't recognize HELLO; retry with direct RES.
                ConnectionUtil.closeAsync(s);
                return legacyNegotiate(host, port, width, height, listener);
            }

            if (reply.startsWith("DENY")) {
                String reason = parseReason(reply);
                ConnectionUtil.closeAsync(s);
                return HandshakeResult.denied(reason);
            }

            boolean allowed = reply.equals("ALLOW");
            if (!allowed) {
                if (!reply.startsWith("CHALLENGE,")) {
                    ConnectionUtil.closeAsync(s);
                    return legacyNegotiate(host, port, width, height, listener);
                }
                String[] parts = reply.split(",", -1);
                if (parts.length < 3) {
                    ConnectionUtil.closeAsync(s);
                    return HandshakeResult.failed();
                }
                String nonce = parts[1].trim();
                boolean pinRequired = "1".equals(parts[2].trim());

                String authLine;
                if (pinRequired) {
                    if (pin == null || pin.isEmpty()) {
                        ConnectionUtil.closeAsync(s);
                        return HandshakeResult.pinRequired();
                    }
                    String mac = computeMac(pin, nonce, deviceId);
                    if (mac.isEmpty()) {
                        ConnectionUtil.closeAsync(s);
                        return HandshakeResult.failed();
                    }
                    authLine = "AUTH," + mac;
                } else {
                    authLine = "AUTH,";
                }

                if (!writeLineRaw(s, authLine)) {
                    ConnectionUtil.closeAsync(s);
                    return HandshakeResult.failed();
                }

                s.setSoTimeout(APPROVAL_TIMEOUT_MS);
                while (true) {
                    if (isCancelled(listener)) {
                        ConnectionUtil.closeAsync(s);
                        return HandshakeResult.cancelled();
                    }
                    String line = readLine(in, 128);
                    if (isCancelled(listener)) {
                        ConnectionUtil.closeAsync(s);
                        return HandshakeResult.cancelled();
                    }
                    if (line == null) {
                        ConnectionUtil.closeAsync(s);
                        return HandshakeResult.failed();
                    }
                    if (line.equals("WAIT")) {
                        if (listener != null) listener.onWaitingApproval();
                        continue;
                    }
                    if (line.equals("ALLOW")) {
                        break;
                    }
                    if (line.startsWith("DENY")) {
                        String reason = parseReason(line);
                        ConnectionUtil.closeAsync(s);
                        return HandshakeResult.denied(reason);
                    }
                }
            }

            // Handshake succeeded -> send RES,<w>,<h> and await OK,<w>,<h>
            s.setSoTimeout(RES_TIMEOUT_MS);
            if (!writeLineRaw(s, "RES," + width + "," + height)) {
                ConnectionUtil.closeAsync(s);
                return HandshakeResult.failed();
            }
            String resReply = readLine(in, 128);
            if (isCancelled(listener)) {
                ConnectionUtil.closeAsync(s);
                return HandshakeResult.cancelled();
            }
            if (resReply == null || !resReply.startsWith("OK")) {
                if (resReply != null && resReply.startsWith("DENY")) {
                    String reason = parseReason(resReply);
                    ConnectionUtil.closeAsync(s);
                    return HandshakeResult.denied(reason);
                }
                ConnectionUtil.closeAsync(s);
                return HandshakeResult.failed();
            }
            s.setSoTimeout(0);
            return HandshakeResult.ok(s);
        } catch (IOException | IllegalArgumentException e) {
            ConnectionUtil.closeAsync(s);
            if (isCancelled(listener)) return HandshakeResult.cancelled();
            return HandshakeResult.failed();
        }
    }

    private static HandshakeResult legacyNegotiate(
            String host, int port, int width, int height, Listener listener) {
        Socket s = new Socket();
        if (listener != null) listener.onSocketOpened(s);
        try {
            s.connect(new InetSocketAddress(host, port), CONNECT_TIMEOUT_MS);
            s.setTcpNoDelay(true);
            s.setSoTimeout(RES_TIMEOUT_MS);
            if (!writeLineRaw(s, "RES," + width + "," + height)) {
                ConnectionUtil.closeAsync(s);
                return HandshakeResult.failed();
            }
            String reply = readLine(s.getInputStream(), 128);
            if (isCancelled(listener)) {
                ConnectionUtil.closeAsync(s);
                return HandshakeResult.cancelled();
            }
            if (reply != null && reply.startsWith("DENY")) {
                String reason = parseReason(reply);
                ConnectionUtil.closeAsync(s);
                return HandshakeResult.denied(reason);
            }
            if (reply == null || !reply.startsWith("OK")) {
                ConnectionUtil.closeAsync(s);
                return HandshakeResult.failed();
            }
            s.setSoTimeout(0);
            return HandshakeResult.ok(s);
        } catch (IOException | IllegalArgumentException e) {
            ConnectionUtil.closeAsync(s);
            if (isCancelled(listener)) return HandshakeResult.cancelled();
            return HandshakeResult.failed();
        }
    }

    static String readLine(InputStream in, int maxLen) throws IOException {
        StringBuilder sb = new StringBuilder();
        int c;
        while ((c = in.read()) >= 0) {
            if (c == '\n') {
                return sb.toString();
            }
            if (c == '\r') continue;
            if (sb.length() < maxLen) {
                sb.append((char) c);
            }
        }
        return sb.length() > 0 ? sb.toString() : null;
    }

    static boolean sendLine(Socket s, Object writeLock, String line) {
        if (s == null || line == null) return false;
        synchronized (writeLock) {
            return writeLineRaw(s, line);
        }
    }

    static boolean sendBattery(Socket s, Object writeLock, int percent, int charging) {
        String pctStr = (percent >= 0 && percent <= 100) ? String.valueOf(percent) : "-1";
        String chgStr = (charging == 1) ? "1" : (charging == 0 ? "0" : "");
        return sendLine(s, writeLock, "BATTERY," + pctStr + "," + chgStr);
    }

    private static boolean writeLineRaw(Socket s, String line) {
        try {
            s.getOutputStream().write((line + "\n").getBytes(UTF8));
            s.getOutputStream().flush();
            return true;
        } catch (IOException e) {
            return false;
        }
    }

    private static String parseReason(String denyLine) {
        int comma = denyLine.indexOf(',');
        if (comma < 0 || comma + 1 >= denyLine.length()) return "";
        return denyLine.substring(comma + 1).trim();
    }

    private static boolean isCancelled(Listener listener) {
        return listener != null && listener.isCancelled();
    }
}
