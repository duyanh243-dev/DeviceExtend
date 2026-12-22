package com.duyanh243.deviceextend;

import java.net.Socket;

final class Connection {
    static final int MONITOR_PORT = 1212;
    static volatile Socket socket;
    static volatile Socket control;
    static volatile boolean h264;
    static volatile boolean portrait;

    private Connection() {}
}
