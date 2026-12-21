package com.duyanh243.deviceextend;

import android.os.Handler;
import android.os.Looper;

import java.io.IOException;
import java.net.DatagramPacket;
import java.net.DatagramSocket;
import java.net.InetAddress;
import java.net.InterfaceAddress;
import java.net.NetworkInterface;
import java.net.SocketTimeoutException;
import java.util.ArrayList;
import java.util.Collections;
import java.util.Comparator;
import java.util.Enumeration;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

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
    private static final byte[] PROBE = "IOSEXTEND?".getBytes();

    private final Listener listener;
    private final Handler main = new Handler(Looper.getMainLooper());
    private volatile boolean running;
    private int generation;

    Discovery(Listener listener) {
        this.listener = listener;
    }

    synchronized void start() {
        if (running) return;
        running = true;
        final int gen = ++generation;
        new Thread(() -> loop(gen), "discovery").start();
    }

    synchronized void stop() {
        running = false;
    }

    private boolean active(int gen) {
        synchronized (this) {
            return running && gen == generation;
        }
    }

    // ---- Probing ----

    private static void sendProbes(DatagramSocket sock) {
        try {
            sock.send(new DatagramPacket(PROBE, PROBE.length, InetAddress.getByName("255.255.255.255"), PORT));
        } catch (IOException ignored) {
        }
        try {
            Enumeration<NetworkInterface> nics = NetworkInterface.getNetworkInterfaces();
            while (nics != null && nics.hasMoreElements()) {
                NetworkInterface nic = nics.nextElement();
                if (!nic.isUp() || nic.isLoopback()) continue;
                for (InterfaceAddress ia : nic.getInterfaceAddresses()) {
                    InetAddress b = ia.getBroadcast();
                    if (b == null) continue;
                    try {
                        sock.send(new DatagramPacket(PROBE, PROBE.length, b, PORT));
                    } catch (IOException ignored) {
                    }
                }
            }
        } catch (IOException ignored) {
        }
    }

    private void loop(int gen) {
        DatagramSocket sock = null;
        try {
            sock = new DatagramSocket();
            sock.setBroadcast(true);
            sock.setSoTimeout(300);
        } catch (IOException e) {
            synchronized (this) { running = false; }
            return;
        }
        Map<String, Server> found = new HashMap<>();
        Map<String, Long> seen = new HashMap<>();
        long lastProbe = 0;
        byte[] buf = new byte[512];
        try {
            while (active(gen)) {
                long now = System.currentTimeMillis();
                if (now - lastProbe >= PROBE_INTERVAL_MS) {
                    sendProbes(sock);
                    lastProbe = now;
                }
                boolean changed = false;
                try {
                    DatagramPacket p = new DatagramPacket(buf, buf.length);
                    sock.receive(p);
                    String s = new String(p.getData(), 0, p.getLength(), "UTF-8");
                    if (s.startsWith("IOSEXTEND,")) {
                        int comma = s.indexOf(',', 10);
                        String name = comma >= 0 ? s.substring(comma + 1) : "";
                        String ip = p.getAddress().getHostAddress();
                        Server old = found.get(ip);
                        found.put(ip, new Server(name, ip));
                        seen.put(ip, System.currentTimeMillis());
                        if (old == null || !old.name.equals(name)) changed = true;
                    }
                } catch (SocketTimeoutException ignored) {
                } catch (IOException e) {
                    break;
                }
                now = System.currentTimeMillis();
                for (String ip : new ArrayList<>(found.keySet())) {
                    if (now - seen.get(ip) > EXPIRE_MS) {
                        found.remove(ip);
                        seen.remove(ip);
                        changed = true;
                    }
                }
                if (changed) publish(gen, new ArrayList<>(found.values()));
            }
        } finally {
            sock.close();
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
