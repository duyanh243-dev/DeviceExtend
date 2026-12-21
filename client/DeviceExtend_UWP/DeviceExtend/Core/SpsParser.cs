using System;
using System.Collections.Generic;

namespace DeviceExtend
{
    internal static class SpsParser
    {
        private sealed class BitReader
        {
            private readonly byte[] _d;
            private int _pos;

            public BitReader(byte[] data) { _d = data; }

            public int Bit()
            {
                if (_pos >= _d.Length * 8) throw new InvalidOperationException();
                int v = (_d[_pos >> 3] >> (7 - (_pos & 7))) & 1;
                _pos++;
                return v;
            }

            public uint Bits(int n)
            {
                uint v = 0;
                for (int i = 0; i < n; i++) v = (v << 1) | (uint)Bit();
                return v;
            }

            public uint Ue()
            {
                int zeros = 0;
                while (Bit() == 0)
                {
                    zeros++;
                    if (zeros > 31) throw new InvalidOperationException();
                }
                return zeros == 0 ? 0 : (((uint)1 << zeros) - 1 + Bits(zeros));
            }

            public int Se()
            {
                uint k = Ue();
                int v = (int)((k + 1) >> 1);
                return (k & 1) == 1 ? v : -v;
            }
        }

        private static byte[] Unescape(byte[] nal, int offset)
        {
            var o = new List<byte>(nal.Length);
            int zeros = 0;
            for (int i = offset; i < nal.Length; i++)
            {
                byte b = nal[i];
                if (zeros >= 2 && b == 3)
                {
                    zeros = 0;
                    continue;
                }
                o.Add(b);
                zeros = b == 0 ? zeros + 1 : 0;
            }
            return o.ToArray();
        }

        private static void SkipScalingList(BitReader br, int size)
        {
            int last = 8, next = 8;
            for (int j = 0; j < size; j++)
            {
                if (next != 0) next = (last + br.Se() + 256) % 256;
                if (next != 0) last = next;
            }
        }

        public static bool TryGetSize(byte[] nal, out int width, out int height)
        {
            width = 0;
            height = 0;
            if (nal == null || nal.Length < 5) return false;
            try
            {
                var br = new BitReader(Unescape(nal, 1));
                int profile = (int)br.Bits(8);
                br.Bits(8);
                br.Bits(8);
                br.Ue();
                uint chroma = 1;
                switch (profile)
                {
                    case 100: case 110: case 122: case 244: case 44: case 83: case 86:
                    case 118: case 128: case 138: case 139: case 134: case 135:
                        chroma = br.Ue();
                        if (chroma == 3) br.Bit();
                        br.Ue();
                        br.Ue();
                        br.Bit();
                        if (br.Bit() == 1)
                        {
                            int lists = chroma != 3 ? 8 : 12;
                            for (int i = 0; i < lists; i++)
                            {
                                if (br.Bit() == 1) SkipScalingList(br, i < 6 ? 16 : 64);
                            }
                        }
                        break;
                }
                br.Ue();
                uint pocType = br.Ue();
                if (pocType == 0)
                {
                    br.Ue();
                }
                else if (pocType == 1)
                {
                    br.Bit();
                    br.Se();
                    br.Se();
                    uint n = br.Ue();
                    for (uint i = 0; i < n; i++) br.Se();
                }
                br.Ue();
                br.Bit();
                uint wMbs = br.Ue() + 1;
                uint hMapUnits = br.Ue() + 1;
                int frameMbsOnly = br.Bit();
                if (frameMbsOnly == 0)
                {
                    br.Bit();
                }
                br.Bit();
                uint cropL = 0, cropR = 0, cropT = 0, cropB = 0;
                if (br.Bit() == 1)
                {
                    cropL = br.Ue();
                    cropR = br.Ue();
                    cropT = br.Ue();
                    cropB = br.Ue();
                }
                uint w = wMbs * 16;
                uint h = hMapUnits * 16 * (uint)(2 - frameMbsOnly);
                uint cropUnitX = (chroma == 1 || chroma == 2) ? 2u : 1u;
                uint cropUnitY = (chroma == 1 ? 2u : 1u) * (uint)(2 - frameMbsOnly);
                w -= (cropL + cropR) * cropUnitX;
                h -= (cropT + cropB) * cropUnitY;
                if (w < 16 || h < 16 || w > 8192 || h > 8192) return false;
                width = (int)w;
                height = (int)h;
                return true;
            }
            catch (Exception)
            {
                return false;
            }
        }
    }
}
