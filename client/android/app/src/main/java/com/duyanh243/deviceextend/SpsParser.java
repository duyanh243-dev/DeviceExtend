package com.duyanh243.deviceextend;

final class SpsParser {
    private SpsParser() {}

    private static final class Bits {
        private final byte[] d;
        private final int len;
        private int pos;

        Bits(byte[] rbsp, int len) {
            d = rbsp;
            this.len = len;
        }

        int bit() {
            if (pos >= len * 8) throw new IllegalStateException("eof");
            int b = (d[pos >> 3] >> (7 - (pos & 7))) & 1;
            pos++;
            return b;
        }

        int bits(int n) {
            int v = 0;
            for (int i = 0; i < n; i++) v = (v << 1) | bit();
            return v;
        }

        int ue() {
            int zeros = 0;
            while (bit() == 0) {
                if (++zeros > 31) throw new IllegalStateException("bad ue");
            }
            return zeros == 0 ? 0 : (int) (((1L << zeros) - 1) + bits(zeros));
        }

        int se() {
            int k = ue();
            return (k & 1) != 0 ? (k + 1) / 2 : -(k / 2);
        }
    }

    private static void skipScalingList(Bits b, int size) {
        int last = 8, next = 8;
        for (int i = 0; i < size; i++) {
            if (next != 0) {
                next = (last + b.se() + 256) % 256;
            }
            last = next == 0 ? last : next;
        }
    }

    static int[] parseSize(byte[] nal) {
        try {
            if (nal == null || nal.length < 4) return null;
            byte[] rbsp = new byte[nal.length];
            int n = 0, zeros = 0;
            for (int i = 1; i < nal.length; i++) {
                int v = nal[i] & 0xFF;
                if (zeros >= 2 && v == 3) {
                    zeros = 0;
                    continue;
                }
                zeros = v == 0 ? zeros + 1 : 0;
                rbsp[n++] = nal[i];
            }
            Bits b = new Bits(rbsp, n);
            int profile = b.bits(8);
            b.bits(16);
            b.ue();
            int chroma = 1;
            switch (profile) {
                case 100: case 110: case 122: case 244: case 44: case 83: case 86:
                case 118: case 128: case 138: case 139: case 134: case 135:
                    chroma = b.ue();
                    if (chroma == 3) b.bit();
                    b.ue();
                    b.ue();
                    b.bit();
                    if (b.bit() == 1) {
                        int lists = chroma != 3 ? 8 : 12;
                        for (int i = 0; i < lists; i++) {
                            if (b.bit() == 1) skipScalingList(b, i < 6 ? 16 : 64);
                        }
                    }
                    break;
                default:
                    break;
            }
            b.ue();
            int pocType = b.ue();
            if (pocType == 0) {
                b.ue();
            } else if (pocType == 1) {
                b.bit();
                b.se();
                b.se();
                int cycle = b.ue();
                for (int i = 0; i < cycle; i++) b.se();
            }
            b.ue();
            b.bit();
            int mbsW = b.ue() + 1;
            int mbsH = b.ue() + 1;
            int frameMbsOnly = b.bit();
            if (frameMbsOnly == 0) b.bit();
            b.bit();
            int cl = 0, cr = 0, ct = 0, cb = 0;
            if (b.bit() == 1) {
                cl = b.ue();
                cr = b.ue();
                ct = b.ue();
                cb = b.ue();
            }
            int unitX = (chroma == 1 || chroma == 2) ? 2 : 1;
            int unitY = (chroma == 1 ? 2 : 1) * (2 - frameMbsOnly);
            int w = mbsW * 16 - unitX * (cl + cr);
            int h = (2 - frameMbsOnly) * mbsH * 16 - unitY * (ct + cb);
            if (w < 16 || h < 16 || w > 8192 || h > 8192) return null;
            return new int[] { w, h };
        } catch (RuntimeException e) {
            return null;
        }
    }
}
