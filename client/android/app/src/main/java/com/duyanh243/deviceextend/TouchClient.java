package com.duyanh243.deviceextend;

final class TouchClient extends LineClient {
    void frame(String line, boolean onlyMoves) {
        if (onlyMoves) postMoves(line);
        else post(line, null);
    }
}
