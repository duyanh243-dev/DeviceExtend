namespace DeviceExtend
{
    internal sealed class InputClient : LineClient
    {
        public void MoveTo(int x, int y)
        {
            PostLine("M," + x + "," + y + "\n", "M,");
        }

        public void Button(char button, bool down)
        {
            PostLine((down ? "D," : "U,") + button + "\n", null);
        }

        public void TouchFrame(string line)
        {
            PostLine(line, null);
        }

        public void Wheel(int delta)
        {
            if (delta != 0) PostLine("W," + delta + "\n", null);
        }

        public void HWheel(int delta)
        {
            if (delta != 0) PostLine("H," + delta + "\n", null);
        }
    }
}
