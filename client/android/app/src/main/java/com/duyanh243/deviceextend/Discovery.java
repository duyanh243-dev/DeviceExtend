package com.duyanh243.deviceextend;

import android.content.Context;
import android.net.DhcpInfo;
import android.net.wifi.WifiManager;
import android.os.Handler;
import android.os.Looper;

import java.io.IOException;
import java.net.DatagramPacket;
import java.net.DatagramSocket;
import java.net.InetAddress;
import java.net.InetSocketAddress;
import java.net.InterfaceAddress;
import java.net.NetworkInterface;
import java.net.SocketTimeoutException;
import java.util.ArrayList;
import java.util.Collections;
import java.util.Comparator;
import java.util.Enumeration;
import java.util.HashMap;
import java.util.HashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;

final class Discovery {
    static final class Server {
        final String name;
        final String ip;

        Server(String name, String ip) {
            this.name = name;
            this.ip = ip;
        }
    }

    interface Listener {
        void onChange(List<Server> servers);
    }

    private static final int PORT = 1219;
    private static final long PROBE_INTERVAL_MS = 2000;
    private static final long EXPIRE_MS = 6500;
    private static final String REPLY_PREFIX = "DEVICEEXTEND,";
    private static final byte[] PROBE = "DEVICEEXTEND?".getBytes();

    private final Context appContext;
    private final Listener listener;
    private final Handler main = new Handler(Looper.getMainLooper());
    private final Object stateLock = new Object();
    private final Map<String, Server> found = new HashMap<>();
    private final Map<String, Long> seen = new HashMap<>();
    private volatile boolean running;
    private volatile String lastIp = "";
    private int generation;
    private volatile DatagramSocket beaconSocket;

    Discovery(Context context, Listener listener) {
        this.appContext = context.getApplicationContext();
        this.listener = listener;
    }

    void setLastIp(String ip) {
        this.lastIp = ip != null ? ip.trim() : "";
    }

    synchronized void start() {
        if (running) return;
        running = true;
        final int gen = ++generation;
        synchronized (stateLock) {
            found.clear();
            seen.clear();
        }
        new Thread(() -> loop(gen), "discovery").start();
    }

    synchronized void stop() {
        running = false;
        DatagramSocket bs = beaconSocket;
        beaconSocket = null;
        if (bs != null) {
            try { bs.close(); } catch (Exception ignored) { }
        }
    }

    private boolean active(int gen) {
        synchronized (this) {
            return running && gen == generation;
        }
    }

    // ---- Multicast lock (needed on many Android 8/9 Wi-Fi drivers to receive broadcasts) ----

    private WifiManager.MulticastLock acquireMulticastLock() {
        try {
            WifiManager wm = (WifiManager) appContext.getSystemService(Context.WIFI_SERVICE);
            if (wm == null) return null;
            WifiManager.MulticastLock lock = wm.createMulticastLock("deviceextend-discovery");
            lock.setReferenceCounted(false);
            lock.acquire();
            return lock;
        } catch (Exception ignored) {
            return null;
        }
    }

    private static void releaseMulticastLock(WifiManager.MulticastLock lock) {
        if (lock == null) return;
        try {
            if (lock.isHeld()) lock.release();
        } catch (Exception ignored) {
        }
    }

    // ---- Probing ----

    private InetAddress dhcpBroadcast() {
        try {
            WifiManager wm = (WifiManager) appContext.getSystemService(Context.WIFI_SERVICE);
            if (wm == null) return null;
            DhcpInfo dhcp = wm.getDhcpInfo();
            if (dhcp == null || dhcp.ipAddress == 0 || dhcp.netmask == 0) return null;
            int broadcast = (dhcp.ipAddress & dhcp.netmask) | ~dhcp.netmask;
            byte[] quads = new byte[4];
            for (int k = 0; k < 4; k++) {
                quads[k] = (byte) ((broadcast >> (k * 8)) & 0xFF);
            }
            return InetAddress.getByAddress(quads);
        } catch (Exception ignored) {
            return null;
        }
    }

    private static boolean isIpv4Literal(String s) {
        if (s == null || s.isEmpty()) return false;
        String[] parts = s.split("\\.");
        if (parts.length != 4) return false;
        for (String p : parts) {
            if (p.isEmpty() || p.length() > 3) return false;
            int v = 0;
            for (int i = 0; i < p.length(); i++) {
                char c = p.charAt(i);
                if (c < '0' || c > '9') return false;
                v = v * 10 + (c - '0');
            }
            if (v > 255) return false;
        }
        return true;
    }

    private void sendProbeTo(DatagramSocket sock, InetAddress addr, Set<String> sent) {
        if (addr == null) return;
        String host = addr.getHostAddress();
        if (host == null || !sent.add(host)) return;
        try {
            sock.send(new DatagramPacket(PROBE, PROBE.length, addr, PORT));
        } catch (IOException ignored) {
        }
    }

    private void sendProbes(DatagramSocket sock) {
        Set<String> sent = new HashSet<>();
        try {
            sendProbeTo(sock, InetAddress.getByName("255.255.255.255"), sent);
        } catch (IOException ignored) {
        }
        sendProbeTo(sock, dhcpBroadcast(), sent);
        try {
            Enumeration<NetworkInterface> nics = NetworkInterface.getNetworkInterfaces();
            while (nics != null && nics.hasMoreElements()) {
                NetworkInterface nic = nics.nextElement();
                if (!nic.isUp() || nic.isLoopback()) continue;
                for (InterfaceAddress ia : nic.getInterfaceAddresses()) {
                    sendProbeTo(sock, ia.getBroadcast(), sent);
                }
            }
        } catch (IOException ignored) {
        }
        String ip = lastIp;
        if (isIpv4Literal(ip)) {
            try {
                sendProbeTo(sock, InetAddress.getByName(ip), sent);
            } catch (IOException ignored) {
            }
        }
    }

    private void handlePacket(int gen, DatagramPacket p) {
        try {
            String s = new String(p.getData(), 0, p.getLength(), "UTF-8").trim();
            if (!s.startsWith(REPLY_PREFIX)) return;
            int prefixLen = REPLY_PREFIX.length();
            int comma = s.indexOf(',', prefixLen);
            String name = comma >= 0 ? s.substring(comma + 1).trim() : s.substring(prefixLen).trim();
            String ip = p.getAddress().getHostAddress();
            if (ip == null || ip.isEmpty()) return;

            List<Server> snapshot = null;
            synchronized (stateLock) {
                Server old = found.get(ip);
                found.put(ip, new Server(name, ip));
                seen.put(ip, System.currentTimeMillis());
                if (old == null || !old.name.equals(name)) {
                    snapshot = new ArrayList<>(found.values());
                }
            }
            if (snapshot != null) publish(gen, snapshot);
        } catch (Exception ignored) {
        }
    }

    private void listenBeacons(int gen, DatagramSocket bs) {
        byte[] buf = new byte[512];
        try {
            while (active(gen)) {
                try {
                    DatagramPacket p = new DatagramPacket(buf, buf.length);
                    bs.receive(p);
                    handlePacket(gen, p);
                } catch (SocketTimeoutException ignored) {
                } catch (IOException e) {
                    break;
                }
            }
        } finally {
            try { bs.close(); } catch (Exception ignored) { }
        }
    }

    private void loop(int gen) {
        WifiManager.MulticastLock mLock = acquireMulticastLock();
        DatagramSocket sock = null;
        DatagramSocket bs = null;
        try {
            sock = new DatagramSocket(null);
            sock.setReuseAddress(true);
            sock.setBroadcast(true);
            sock.bind(new InetSocketAddress(0));
            sock.setSoTimeout(300);
        } catch (IOException e) {
            releaseMulticastLock(mLock);
            synchronized (this) { running = false; }
            return;
        }

        // Also listen passively on UDP 1219 in case a server broadcasts beacons directly to 1219.
        try {
            bs = new DatagramSocket(null);
            bs.setReuseAddress(true);
            bs.setBroadcast(true);
            bs.bind(new InetSocketAddress(PORT));
            bs.setSoTimeout(400);
            beaconSocket = bs;
            final DatagramSocket mine = bs;
            new Thread(() -> listenBeacons(gen, mine), "discovery-beacon").start();
        } catch (IOException ignored) {
            if (bs != null) {
                try { bs.close(); } catch (Exception ignored2) { }
                bs = null;
            }
        }

        long lastProbe = 0;
        byte[] buf = new byte[512];
        try {
            while (active(gen)) {
                long now = System.currentTimeMillis();
                if (now - lastProbe >= PROBE_INTERVAL_MS) {
                    sendProbes(sock);
                    lastProbe = now;
                }
                try {
                    DatagramPacket p = new DatagramPacket(buf, buf.length);
                    sock.receive(p);
                    handlePacket(gen, p);
                } catch (SocketTimeoutException ignored) {
                } catch (IOException e) {
                    break;
                }
                List<Server> expiredSnapshot = null;
                now = System.currentTimeMillis();
                synchronized (stateLock) {
                    boolean changed = false;
                    for (String ip : new ArrayList<>(found.keySet())) {
                        Long t = seen.get(ip);
                        if (t == null || now - t > EXPIRE_MS) {
                            found.remove(ip);
                            seen.remove(ip);
                            changed = true;
                        }
                    }
                    if (changed) expiredSnapshot = new ArrayList<>(found.values());
                }
                if (expiredSnapshot != null) publish(gen, expiredSnapshot);
            }
        } finally {
            beaconSocket = null;
            try { sock.close(); } catch (Exception ignored) { }
            if (bs != null) {
                try { bs.close(); } catch (Exception ignored) { }
            }
            releaseMulticastLock(mLock);
        }
    }

    private void publish(final int gen, final List<Server> list) {
        Collections.sort(list, new Comparator<Server>() {
            @Override
            public int compare(Server a, Server b) {
                int c = a.name.compareToIgnoreCase(b.name);
                return c != 0 ? c : a.ip.compareTo(b.ip);
            }
        });
        main.post(() -> {
            if (active(gen)) listener.onChange(list);
        });
    }
}
