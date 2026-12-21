using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Runtime.InteropServices.WindowsRuntime;
using System.Text;
using System.Threading;
using System.Threading.Tasks;
using Windows.ApplicationModel;
using Windows.Devices.Power;
using Windows.Foundation;
using Windows.Graphics.Display;
using Windows.Graphics.Imaging;
using Windows.Media;
using Windows.Media.Core;
using Windows.Media.Playback;
using Windows.Storage.Streams;
using Windows.System.Display;
using Windows.UI.Core;
using Windows.UI.ViewManagement;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Input;
using Windows.UI.Xaml.Media;
using Windows.UI.Xaml.Media.Animation;
using Windows.UI.Xaml.Media.Imaging;
using Windows.UI.Xaml.Navigation;

namespace DeviceExtend
{
    internal sealed class StreamArgs
    {
        public string Host;
        public TcpConn Video;
        public TcpConn Control;
        public bool H264;
    }

    public sealed partial class StreamPage : Page, IBackHandler
    {
        private const int MaxFrameSize = 8 * 1024 * 1024;
        private const int ReadTimeoutMs = 15000;

        private StreamArgs _args;
        private volatile bool _running;
        private bool _stopped;
        private bool _h264;
        private bool _touchMode;
        private bool _autoRotate;
        private bool _sentPortrait;
        private bool _dialogOpen;
        private bool _visible = true;
        private bool _videoPaused;

        private TcpConn _video;
        private TcpConn _control;
        private InputClient _input;
        private H264Player _player;
        private MediaPlayer _mp;
        private AudioPlayer _audio;
        private SystemMediaTransportControls _smtc;
        private DisplayRequest _displayRequest;
        private SoftwareBitmapSource _jpegSource;
        private readonly SemaphoreSlim _resSem = new SemaphoreSlim(0);
        private readonly Stopwatch _clock = Stopwatch.StartNew();

        private DispatcherTimer _statsTimer;
        private DispatcherTimer _batteryTimer;
        private readonly DispatcherTimer _longPressTimer = new DispatcherTimer();

        private Size _frameSize = new Size(Config.RemoteW, Config.RemoteH);

        private readonly object _jpegLock = new object();
        private byte[] _latestJpeg;
        private bool _renderScheduled;

        private int _rxCount, _showCount, _gapMaxMs;
        private long _rxBytes;
        private long _lastRxMs;
        private int _worstGapMs, _slowSeconds, _totalSeconds;
        private int _lagTicks;
        private int _resyncCount;
        private long _lastResyncMs;
        private int _lagMs;
        private double _lagEma = double.MinValue;

        private bool _btnMoved;
        private double _btnFracX, _btnFracY;

        private readonly Dictionary<uint, Point> _pts = new Dictionary<uint, Point>();
        private readonly Dictionary<uint, int> _slots = new Dictionary<uint, int>();
        private bool _hasActive;
        private uint _activeId;
        private bool _leftDown, _longFired, _scrolling;
        private Point _startPt, _lastCenter;
        private long _twoStartMs;
        private double _twoDist, _accX, _accY;
        private int _lastX = -1, _lastY = -1;
        private TaskCompletionSource<bool> _disconnectTcs;

        public StreamPage()
        {
            InitializeComponent();
            DisconnectTitleText.Text = Res.Get("disconnect_title");
            DisconnectYesButton.Content = Res.Get("dialog_yes");
            DisconnectNoButton.Content = Res.Get("dialog_no");
            _longPressTimer.Interval = TimeSpan.FromMilliseconds(500);
            _longPressTimer.Tick += LongPressTimer_Tick;
            _mp = new MediaPlayer();
            _mp.AutoPlay = true;
            _mp.RealTimePlayback = true;
            // Prevent video MediaPlayer from taking over SMTC and pausing background audio when locked.
            _mp.CommandManager.IsEnabled = false;
            _mp.MediaFailed += Video_MediaFailed;
            Video.SetMediaPlayer(_mp);
        }

        #region Lifecycle

        protected override void OnNavigatedTo(NavigationEventArgs e)
        {
            base.OnNavigatedTo(e);
            _args = e.Parameter as StreamArgs;
            if (_args == null)
            {
                GoHome(null);
                return;
            }
            _video = _args.Video;
            _control = _args.Control;
            _h264 = _args.H264;
            _touchMode = AppSettings.TouchMode;
            _autoRotate = AppSettings.AutoRotate && AppSettings.AutoRes;
            _running = true;
            _lastRxMs = _clock.ElapsedMilliseconds;

            ApplicationView view = ApplicationView.GetForCurrentView();
            view.SetDesiredBoundsMode(ApplicationViewBoundsMode.UseCoreWindow);
            view.TryEnterFullScreenMode();
            DisplayInformation.AutoRotationPreferences = _autoRotate ? DisplayOrientations.None : DisplayOrientations.Landscape;
            try
            {
                _displayRequest = new DisplayRequest();
                _displayRequest.RequestActive();
            }
            catch (Exception) { }

            Rect b = Window.Current.Bounds;
            _sentPortrait = _autoRotate && b.Height > b.Width;

            Window.Current.VisibilityChanged += OnVisibilityChanged;
            Application.Current.Suspending += OnAppSuspending;
            Application.Current.Resuming += OnAppResuming;

            if (_h264)
            {
                _player = new H264Player();
                _player.SourceReady += OnSourceReady;
                Video.Visibility = Visibility.Visible;
            }
            else
            {
                _jpegSource = new SoftwareBitmapSource();
                JpegImage.Source = _jpegSource;
                JpegImage.Visibility = Visibility.Visible;
            }

            if (AppSettings.DevMode)
            {
                FpsText.Text = "...";
                FpsText.Visibility = Visibility.Visible;
            }
            _statsTimer = new DispatcherTimer { Interval = TimeSpan.FromSeconds(1) };
            _statsTimer.Tick += StatsTimer_Tick;
            _statsTimer.Start();

            StartInput();
            StartControlChannel();
            if (AppSettings.Audio)
            {
                SetupSmtc();
                _audio = new AudioPlayer();
                _audio.Start(_args.Host, Config.AudioPort, () => ToastIfRunning(Res.Get("error_audio_connect_failed"), 4));
            }

            TcpConn c = _video;
            if (_h264) Task.Run(() => ReadLoopH264Async(c));
            else Task.Run(() => ReadLoopJpegAsync(c));
        }

        protected override void OnNavigatedFrom(NavigationEventArgs e)
        {
            base.OnNavigatedFrom(e);
            StopAll();
            try
            {
                _mp.Pause();
                _mp.Source = null;
                ApplicationView view = ApplicationView.GetForCurrentView();
                view.ExitFullScreenMode();
                view.SetDesiredBoundsMode(ApplicationViewBoundsMode.UseVisible);
                DisplayInformation.AutoRotationPreferences = DisplayOrientations.None;
            }
            catch (Exception) { }
        }

        public bool HandleBack()
        {
            if (_dialogOpen)
            {
                CloseDisconnectOverlay(false);
                return true;
            }
            AskDisconnect();
            return true;
        }

        private void StopAll()
        {
            if (_stopped) return;
            _stopped = true;
            _running = false;
            _longPressTimer.Stop();
            if (_statsTimer != null) _statsTimer.Stop();
            if (_batteryTimer != null) _batteryTimer.Stop();
            Window.Current.VisibilityChanged -= OnVisibilityChanged;
            Application.Current.Suspending -= OnAppSuspending;
            Application.Current.Resuming -= OnAppResuming;
            try { Battery.AggregateBattery.ReportUpdated -= OnBatteryUpdated; } catch (Exception) { }
            if (_input != null) _input.Close();
            if (_audio != null) _audio.Stop();
            TeardownSmtc();
            if (_player != null) _player.Dispose();
            if (_video != null) _video.Dispose();
            if (_control != null) _control.Dispose();
            _resSem.Release();
            if (_displayRequest != null)
            {
                try { _displayRequest.RequestRelease(); } catch (Exception) { }
                _displayRequest = null;
            }
        }

        private void GoHome(string message)
        {
            if (Frame.CanGoBack) Frame.GoBack();
            else Frame.Navigate(typeof(MainPage));
            if (!string.IsNullOrEmpty(message)) Toaster.Show(message, 3.5);
        }

        private void CloseStream(string message)
        {
            if (!_running) return;
            ResetGesture(true);
            StopAll();
            GoHome(message);
        }

        private void ConnectionLost()
        {
            if (!_running) return;
            CloseStream(Res.Get("error_connection_lost"));
        }

        private void ToastIfRunning(string text, double seconds)
        {
            var ignore = Dispatcher.RunAsync(CoreDispatcherPriority.Normal, () =>
            {
                if (_running) Toaster.Show(text, seconds);
            });
        }

        private async void AskDisconnect()
        {
            if (_dialogOpen || !_running) return;
            _dialogOpen = true;
            _disconnectTcs = new TaskCompletionSource<bool>();
            try
            {
                DisconnectOverlay.IsHitTestVisible = true;
                DisconnectOverlay.Opacity = 0;
                DisconnectOverlay.Visibility = Visibility.Visible;

                var ease = new CubicEase { EasingMode = EasingMode.EaseOut };
                var sb = new Storyboard();
                var fade = new DoubleAnimation { From = 0, To = 1, Duration = TimeSpan.FromMilliseconds(160), EasingFunction = ease };
                Storyboard.SetTarget(fade, DisconnectOverlay);
                Storyboard.SetTargetProperty(fade, "Opacity");
                var sx = new DoubleAnimation { From = 0.92, To = 1.0, Duration = TimeSpan.FromMilliseconds(190), EasingFunction = ease };
                Storyboard.SetTarget(sx, DisconnectCardScale);
                Storyboard.SetTargetProperty(sx, "ScaleX");
                var sy = new DoubleAnimation { From = 0.92, To = 1.0, Duration = TimeSpan.FromMilliseconds(190), EasingFunction = ease };
                Storyboard.SetTarget(sy, DisconnectCardScale);
                Storyboard.SetTargetProperty(sy, "ScaleY");
                sb.Children.Add(fade);
                sb.Children.Add(sx);
                sb.Children.Add(sy);
                sb.Begin();

                bool confirm = await _disconnectTcs.Task;
                if (confirm) CloseStream(null);
            }
            catch (Exception) { }
            finally
            {
                _dialogOpen = false;
                _disconnectTcs = null;
                DisconnectOverlay.Visibility = Visibility.Collapsed;
                DisconnectOverlay.IsHitTestVisible = true;
            }
        }

        private void CloseDisconnectOverlay(bool confirm)
        {
            TaskCompletionSource<bool> tcs = _disconnectTcs;
            if (tcs == null || tcs.Task.IsCompleted)
            {
                DisconnectOverlay.Visibility = Visibility.Collapsed;
                return;
            }
            DisconnectOverlay.IsHitTestVisible = false;
            var ease = new CubicEase { EasingMode = EasingMode.EaseIn };
            var sb = new Storyboard();
            var fade = new DoubleAnimation { To = 0, Duration = TimeSpan.FromMilliseconds(140), EasingFunction = ease };
            Storyboard.SetTarget(fade, DisconnectOverlay);
            Storyboard.SetTargetProperty(fade, "Opacity");
            var sx = new DoubleAnimation { To = 0.94, Duration = TimeSpan.FromMilliseconds(140), EasingFunction = ease };
            Storyboard.SetTarget(sx, DisconnectCardScale);
            Storyboard.SetTargetProperty(sx, "ScaleX");
            var sy = new DoubleAnimation { To = 0.94, Duration = TimeSpan.FromMilliseconds(140), EasingFunction = ease };
            Storyboard.SetTarget(sy, DisconnectCardScale);
            Storyboard.SetTargetProperty(sy, "ScaleY");
            sb.Children.Add(fade);
            sb.Children.Add(sx);
            sb.Children.Add(sy);
            sb.Completed += (s, e) =>
            {
                DisconnectOverlay.Visibility = Visibility.Collapsed;
                DisconnectOverlay.IsHitTestVisible = true;
                if (!tcs.Task.IsCompleted) tcs.TrySetResult(confirm);
            };
            sb.Begin();
        }

        private void DisconnectYes_Click(object sender, RoutedEventArgs e)
        {
            CloseDisconnectOverlay(true);
        }

        private void DisconnectNo_Click(object sender, RoutedEventArgs e)
        {
            CloseDisconnectOverlay(false);
        }

        private void DisconnectOverlayBackdrop_Tapped(object sender, TappedRoutedEventArgs e)
        {
            CloseDisconnectOverlay(false);
        }

        private void DisconnectCard_Tapped(object sender, TappedRoutedEventArgs e)
        {
            e.Handled = true;
        }

        private void SetupSmtc()
        {
            try
            {
                _smtc = SystemMediaTransportControls.GetForCurrentView();
                _smtc.IsEnabled = true;
                _smtc.IsPlayEnabled = true;
                _smtc.IsPauseEnabled = true;
                _smtc.PlaybackStatus = MediaPlaybackStatus.Playing;
                _smtc.DisplayUpdater.Type = MediaPlaybackType.Music;
                _smtc.DisplayUpdater.MusicProperties.Title = "DeviceExtend";
                _smtc.DisplayUpdater.MusicProperties.Artist = "Live Audio";
                _smtc.DisplayUpdater.Update();
                _smtc.ButtonPressed += OnSmtcButtonPressed;
            }
            catch (Exception) { }
        }

        private void TeardownSmtc()
        {
            if (_smtc == null) return;
            try
            {
                _smtc.ButtonPressed -= OnSmtcButtonPressed;
                _smtc.PlaybackStatus = MediaPlaybackStatus.Closed;
                _smtc.IsEnabled = false;
            }
            catch (Exception) { }
            _smtc = null;
        }

        private void OnSmtcButtonPressed(SystemMediaTransportControls sender, SystemMediaTransportControlsButtonPressedEventArgs args)
        {
            if (_audio == null || !_running) return;
            if (args.Button == SystemMediaTransportControlsButton.Pause)
            {
                _audio.SetUserPaused(true);
                try { sender.PlaybackStatus = MediaPlaybackStatus.Paused; } catch (Exception) { }
            }
            else if (args.Button == SystemMediaTransportControlsButton.Play)
            {
                _audio.SetUserPaused(false);
                try { sender.PlaybackStatus = MediaPlaybackStatus.Playing; } catch (Exception) { }
            }
        }

        private void OnVisibilityChanged(object sender, VisibilityChangedEventArgs e)
        {
            _visible = e.Visible;
            UpdateVideoPause();
            // Keep audio running continuously in the background while screen is off.
            // On screen-on, ensure AudioGraph/TCP are still healthy and auto-recover if the OS dropped them.
            if (_visible && _audio != null && _running)
            {
                _audio.EnsureAlive();
            }
        }

        private void OnAppSuspending(object sender, SuspendingEventArgs e)
        {
            // Do not pause AudioPlayer here — backgroundMediaPlayback keeps audio alive while locked.
        }

        private void OnAppResuming(object sender, object e)
        {
            if (_running && _audio != null)
            {
                _audio.EnsureAlive();
            }
        }

        private async void UpdateVideoPause()
        {
            if (!_h264 || !_running) return;
            bool want = !AppSettings.KeepVideoScreenOff && !_visible;
            if (want == _videoPaused) return;
            _videoPaused = want;
            if (!want) _lastRxMs = _clock.ElapsedMilliseconds;
            TcpConn c = _video;
            if (c != null) await c.WriteAsync(new byte[] { (byte)(want ? 'P' : 'R') });
        }

        private void Video_MediaFailed(MediaPlayer sender, MediaPlayerFailedEventArgs e)
        {
            if (_running && AppSettings.DevMode) Toaster.Show("Video error: " + e.ErrorMessage, 5);
        }

        #endregion

        #region Video

        private void OnSourceReady(MediaStreamSource source, int width, int height)
        {
            var ignore = Dispatcher.RunAsync(CoreDispatcherPriority.Normal, () =>
            {
                if (!_running) return;
                _frameSize = new Size(width, height);
                _mp.Source = MediaSource.CreateFromMediaStreamSource(source);
                _mp.Play();
            });
        }

        private async Task ReadLoopH264Async(TcpConn c)
        {
            long lastFrame = _clock.ElapsedMilliseconds;
            try
            {
                while (_running)
                {
                    byte[] header = await c.ReadExactAsync(4).ConfigureAwait(false);
                    if (header == null) break;
                    int len = header[0] | (header[1] << 8) | (header[2] << 16) | (header[3] << 24);
                    if (len <= 0 || len > MaxFrameSize) break;
                    byte[] au = await c.ReadExactAsync(len).ConfigureAwait(false);
                    if (au == null) break;

                    long now = _clock.ElapsedMilliseconds;
                    _lastRxMs = now;
                    Interlocked.Increment(ref _rxCount);
                    Interlocked.Add(ref _rxBytes, len + 4);
                    int gap = (int)(now - lastFrame);
                    lastFrame = now;
                    if (gap > _gapMaxMs) _gapMaxMs = gap;

                    _player.Submit(au);
                }
            }
            catch (Exception) { }
            if (_running) await Dispatcher.RunAsync(CoreDispatcherPriority.Normal, ConnectionLost);
        }

        private async Task ReadLoopJpegAsync(TcpConn c)
        {
            try
            {
                while (_running)
                {
                    byte[] header = await c.ReadExactAsync(4).ConfigureAwait(false);
                    if (header == null) break;
                    int len = header[0] | (header[1] << 8) | (header[2] << 16) | (header[3] << 24);
                    if (len <= 0 || len > MaxFrameSize) break;
                    byte[] data = await c.ReadExactAsync(len).ConfigureAwait(false);
                    if (data == null) break;

                    _lastRxMs = _clock.ElapsedMilliseconds;
                    Interlocked.Increment(ref _rxCount);
                    PublishJpeg(data);
                }
            }
            catch (Exception) { }
            if (_running) await Dispatcher.RunAsync(CoreDispatcherPriority.Normal, ConnectionLost);
        }

        private void PublishJpeg(byte[] data)
        {
            lock (_jpegLock)
            {
                _latestJpeg = data;
                if (_renderScheduled) return;
                _renderScheduled = true;
            }
            var ignore = Dispatcher.RunAsync(CoreDispatcherPriority.Normal, async () => await RenderJpegLoopAsync());
        }

        private async Task RenderJpegLoopAsync()
        {
            while (_running)
            {
                byte[] data;
                lock (_jpegLock)
                {
                    data = _latestJpeg;
                    _latestJpeg = null;
                    if (data == null)
                    {
                        _renderScheduled = false;
                        return;
                    }
                }
                try
                {
                    using (var ms = new InMemoryRandomAccessStream())
                    {
                        await ms.WriteAsync(data.AsBuffer());
                        ms.Seek(0);
                        BitmapDecoder decoder = await BitmapDecoder.CreateAsync(ms);
                        using (SoftwareBitmap bmp = await decoder.GetSoftwareBitmapAsync(BitmapPixelFormat.Bgra8, BitmapAlphaMode.Premultiplied))
                        {
                            _frameSize = new Size(bmp.PixelWidth, bmp.PixelHeight);
                            await _jpegSource.SetBitmapAsync(bmp);
                        }
                    }
                    Interlocked.Increment(ref _showCount);
                }
                catch (Exception) { }
            }
            lock (_jpegLock) { _renderScheduled = false; }
        }

        #endregion

        #region Statistics

        private void StatsTimer_Tick(object sender, object e)
        {
            if (!_running) return;
            int rx = Interlocked.Exchange(ref _rxCount, 0);
            int shown = Interlocked.Exchange(ref _showCount, 0);

            if (!_videoPaused && _clock.ElapsedMilliseconds - _lastRxMs > ReadTimeoutMs)
            {
                TcpConn c = _video;
                if (c != null) c.Dispose();
            }

            CheckLag();

            if (FpsText.Visibility != Visibility.Visible) return;
            var sb = new StringBuilder();
            if (_h264)
            {
                int gap = Interlocked.Exchange(ref _gapMaxMs, 0);
                long bytes = Interlocked.Exchange(ref _rxBytes, 0);
                int dropped = _player != null ? _player.TakeDroppedCount() : 0;
                int maxQ = 0, ovf = 0;
                if (_player != null) _player.TakeQueueStats(out maxQ, out ovf);
                if (gap > _worstGapMs) _worstGapMs = gap;
                _totalSeconds++;
                if (rx < 50) _slowSeconds++;
                sb.AppendFormat("rx {0} fps  {1:0.0} Mbps\ngap {2} ms  drop {3}\nq max {7}  overflow {8}\nlag {9} ms  off {11}  resync {10}\nworst gap {4} ms  slow {5}/{6}s",
                                rx, bytes * 8.0 / 1e6, gap, dropped, _worstGapMs, _slowSeconds, _totalSeconds, maxQ, ovf,
                                _lagMs, _resyncCount, _player != null ? _player.OffsetMs : 0);
            }
            else
            {
                sb.AppendFormat("rx {0}  show {1} fps", rx, shown);
            }
            if (_audio != null) sb.Append("\n").Append(_audio.TakeStatsString());
            FpsText.Text = sb.ToString();
        }

        private void CheckLag()
        {
            if (!_h264 || _player == null || _videoPaused) return;
            MediaPlaybackSession ps = _mp.PlaybackSession;
            if (ps.PlaybackState != MediaPlaybackState.Playing) return;
            double lag = (_player.NewestTimestamp - ps.Position).TotalMilliseconds;
            _lagMs = (int)lag;
            _lagEma = _lagEma == double.MinValue ? lag : _lagEma * 0.7 + lag * 0.3;
            if (_lagEma > 600)
            {
                _lagTicks++;
            }
            else
            {
                _lagTicks = 0;
                return;
            }
            long now = _clock.ElapsedMilliseconds;
            if (_lagTicks >= 2 && now - _lastResyncMs > 6000)
            {
                _lagTicks = 0;
                _lastResyncMs = now;
                _resyncCount++;
                _player.Resync();
            }
        }

        #endregion

        #region Input and control channels

        private void StartInput()
        {
            _input = new InputClient();
            _input.Start(_args.Host, _touchMode ? Config.TouchPort : Config.MousePort,
                         () => ToastIfRunning(Res.Get("error_input_connect_failed"), 5));
        }

        private void RestartInput()
        {
            ResetGesture(true);
            _input.Close();
            _slots.Clear();
            _lastX = -1;
            _lastY = -1;
            StartInput();
        }

        private void StartControlChannel()
        {
            TcpConn c = _control;
            if (c == null) return;
            try { Battery.AggregateBattery.ReportUpdated += OnBatteryUpdated; } catch (Exception) { }
            _batteryTimer = new DispatcherTimer { Interval = TimeSpan.FromSeconds(30) };
            _batteryTimer.Tick += (s, e) => SendBattery();
            _batteryTimer.Start();
            SendBattery();
            Task.Run(() => ControlLoopAsync(c));
        }

        private void OnBatteryUpdated(Battery sender, object args)
        {
            SendBattery();
        }

        private void SendBattery()
        {
            TcpConn c = _control;
            if (!_running || c == null) return;
            var ignore = c.WriteAsync(BatteryInfo.BuildLine());
        }

        private async Task ControlLoopAsync(TcpConn c)
        {
            bool kicked = false;
            try
            {
                while (_running)
                {
                    string line = await c.ReadLineAsync(0).ConfigureAwait(false);
                    if (line == null) break;
                    if (line.StartsWith("OK", StringComparison.Ordinal))
                    {
                        _resSem.Release();
                    }
                    else if (line.StartsWith("DISCONNECT", StringComparison.Ordinal))
                    {
                        kicked = true;
                        break;
                    }
                }
            }
            catch (Exception) { }
            if (!_running) return;
            await Dispatcher.RunAsync(CoreDispatcherPriority.Normal, () =>
            {
                if (!_running) return;
                if (kicked) CloseStream(Res.Get("error_kicked"));
                else ConnectionLost();
            });
        }

        private async void SyncOrientation()
        {
            TcpConn c = _control;
            if (!_autoRotate || c == null || !_running) return;
            bool portrait = Root.ActualHeight > Root.ActualWidth;
            if (portrait == _sentPortrait) return;
            _sentPortrait = portrait;
            int w, h;
            DeviceInfo.GetStreamSize(portrait, out w, out h);
            while (_resSem.Wait(0)) { }
            bool ok = await c.WriteAsync("RES," + w + "," + h + "\n");
            if (ok) ok = await _resSem.WaitAsync(15000);
            if (_running && ok) RestartInput();
        }

        #endregion

        #region Layout and disconnect button

        private void Root_SizeChanged(object sender, SizeChangedEventArgs e)
        {
            if (_btnMoved) PlaceDisconnectFromFraction();
            SyncOrientation();
        }

        private void ClampDisconnect(ref double tx, ref double ty)
        {
            double maxX = Math.Max(-8, Root.ActualWidth - 8 - DisconnectButton.Width);
            double maxY = Math.Max(-8, Root.ActualHeight - 8 - DisconnectButton.Height);
            tx = Math.Min(Math.Max(tx, -8), maxX);
            ty = Math.Min(Math.Max(ty, -8), maxY);
        }

        private void PlaceDisconnectFromFraction()
        {
            double tx = _btnFracX * Root.ActualWidth - DisconnectButton.Width / 2 - 8;
            double ty = _btnFracY * Root.ActualHeight - DisconnectButton.Height / 2 - 8;
            ClampDisconnect(ref tx, ref ty);
            DisconnectMove.TranslateX = tx;
            DisconnectMove.TranslateY = ty;
        }

        private void Disconnect_ManipulationStarted(object sender, ManipulationStartedRoutedEventArgs e)
        {
            DisconnectButton.Opacity = 1.0;
        }

        private void Disconnect_ManipulationDelta(object sender, ManipulationDeltaRoutedEventArgs e)
        {
            double tx = DisconnectMove.TranslateX + e.Delta.Translation.X;
            double ty = DisconnectMove.TranslateY + e.Delta.Translation.Y;
            ClampDisconnect(ref tx, ref ty);
            DisconnectMove.TranslateX = tx;
            DisconnectMove.TranslateY = ty;
        }

        private void Disconnect_ManipulationCompleted(object sender, ManipulationCompletedRoutedEventArgs e)
        {
            DisconnectButton.Opacity = 0.7;
            double w = Math.Max(1, Root.ActualWidth), h = Math.Max(1, Root.ActualHeight);
            _btnFracX = (DisconnectMove.TranslateX + 8 + DisconnectButton.Width / 2) / w;
            _btnFracY = (DisconnectMove.TranslateY + 8 + DisconnectButton.Height / 2) / h;
            _btnMoved = true;
        }

        private void Disconnect_Tapped(object sender, TappedRoutedEventArgs e)
        {
            e.Handled = true;
            AskDisconnect();
        }

        #endregion

        #region Touch handling

        private bool RemotePoint(Point p, out int x, out int y)
        {
            x = 0;
            y = 0;
            double w = Surface.ActualWidth, h = Surface.ActualHeight;
            if (w <= 0 || h <= 0 || _frameSize.Width <= 0 || _frameSize.Height <= 0) return false;
            double scale = Math.Min(w / _frameSize.Width, h / _frameSize.Height);
            double imgW = _frameSize.Width * scale, imgH = _frameSize.Height * scale;
            double left = (w - imgW) / 2, top = (h - imgH) / 2;
            int rx = (int)Math.Round((p.X - left) / imgW * (Config.RemoteW - 1));
            int ry = (int)Math.Round((p.Y - top) / imgH * (Config.RemoteH - 1));
            x = Math.Max(0, Math.Min(Config.RemoteW - 1, rx));
            y = Math.Max(0, Math.Min(Config.RemoteH - 1, ry));
            return true;
        }

        private void SendPosition(Point p)
        {
            int x, y;
            if (!RemotePoint(p, out x, out y)) return;
            if (x == _lastX && y == _lastY) return;
            _lastX = x;
            _lastY = y;
            _input.MoveTo(x, y);
        }

        private Point Center()
        {
            double sx = 0, sy = 0;
            foreach (Point p in _pts.Values)
            {
                sx += p.X;
                sy += p.Y;
            }
            int n = Math.Max(1, _pts.Count);
            return new Point(sx / n, sy / n);
        }

        private static double Distance(Point a, Point b)
        {
            double dx = a.X - b.X, dy = a.Y - b.Y;
            return Math.Sqrt(dx * dx + dy * dy);
        }

        private void CancelLongPress()
        {
            _longPressTimer.Stop();
        }

        private void LongPressTimer_Tick(object sender, object e)
        {
            _longPressTimer.Stop();
            if (!_running || !_hasActive || _leftDown || _scrolling) return;
            _longFired = true;
            _input.Button('R', true);
            _input.Button('R', false);
        }

        private void ResetGesture(bool clearPoints)
        {
            CancelLongPress();
            if (_leftDown && _input != null) _input.Button('L', false);
            _leftDown = false;
            _longFired = false;
            _scrolling = false;
            _hasActive = false;
            if (clearPoints) _pts.Clear();
        }

        private void Surface_PointerPressed(object sender, PointerRoutedEventArgs e)
        {
            if (!_running) return;
            Surface.CapturePointer(e.Pointer);
            uint id = e.Pointer.PointerId;
            Point p = e.GetCurrentPoint(Surface).Position;
            _pts[id] = p;

            if (_touchMode)
            {
                SendTouchFrame(id, 0);
                return;
            }
            if (_pts.Count >= 2)
            {
                CancelLongPress();
                if (_leftDown)
                {
                    _input.Button('L', false);
                    _leftDown = false;
                }
                if (!_scrolling)
                {
                    _scrolling = true;
                    _twoStartMs = _clock.ElapsedMilliseconds;
                    _twoDist = 0;
                    _accX = 0;
                    _accY = 0;
                }
                _lastCenter = Center();
                return;
            }
            if (_hasActive || _scrolling) return;
            _hasActive = true;
            _activeId = id;
            _leftDown = false;
            _longFired = false;
            _startPt = p;
            SendPosition(p);
            CancelLongPress();
            _longPressTimer.Start();
        }

        private void Surface_PointerMoved(object sender, PointerRoutedEventArgs e)
        {
            if (!_running) return;
            uint id = e.Pointer.PointerId;
            if (!_pts.ContainsKey(id)) return;
            Point p = e.GetCurrentPoint(Surface).Position;
            _pts[id] = p;

            if (_touchMode)
            {
                SendTouchFrame(id, 1);
                return;
            }
            if (_scrolling)
            {
                Point c = Center();
                double dx = c.X - _lastCenter.X, dy = c.Y - _lastCenter.Y;
                _lastCenter = c;
                _twoDist += Math.Abs(dx) + Math.Abs(dy);
                if (_twoDist < 12) return;
                _accY += dy * 4;
                _accX -= dx * 4;
                int wy = (int)_accY, wx = (int)_accX;
                if (wy != 0)
                {
                    _input.Wheel(wy);
                    _accY -= wy;
                }
                if (wx != 0)
                {
                    _input.HWheel(wx);
                    _accX -= wx;
                }
                return;
            }
            if (!_hasActive || id != _activeId || _longFired) return;
            if (!_leftDown)
            {
                if (Distance(p, _startPt) < 10) return;
                CancelLongPress();
                _input.Button('L', true);
                _leftDown = true;
            }
            SendPosition(p);
        }

        private void Surface_PointerReleased(object sender, PointerRoutedEventArgs e)
        {
            EndPointer(e, false);
        }

        private void Surface_PointerCanceled(object sender, PointerRoutedEventArgs e)
        {
            EndPointer(e, true);
        }

        private void Surface_PointerCaptureLost(object sender, PointerRoutedEventArgs e)
        {
            if (_pts.ContainsKey(e.Pointer.PointerId)) EndPointer(e, true);
        }

        private void EndPointer(PointerRoutedEventArgs e, bool cancelled)
        {
            if (!_running) return;
            uint id = e.Pointer.PointerId;
            if (!_pts.ContainsKey(id)) return;
            Point p = e.GetCurrentPoint(Surface).Position;
            _pts[id] = p;
            Surface.ReleasePointerCapture(e.Pointer);

            if (_touchMode)
            {
                SendTouchFrame(id, 2);
                _pts.Remove(id);
                return;
            }

            _pts.Remove(id);
            if (_scrolling)
            {
                if (_pts.Count == 0)
                {
                    if (!cancelled && _twoDist < 12 && _clock.ElapsedMilliseconds - _twoStartMs < 400)
                    {
                        _input.Button('R', true);
                        _input.Button('R', false);
                    }
                    ResetGesture(false);
                }
                return;
            }
            if (!_hasActive || id != _activeId) return;
            CancelLongPress();
            if (cancelled)
            {
                ResetGesture(false);
                return;
            }
            if (!_longFired)
            {
                if (!_leftDown)
                {
                    SendPosition(_startPt);
                    _input.Button('L', true);
                    _leftDown = true;
                }
                else
                {
                    SendPosition(p);
                }
                _input.Button('L', false);
                _leftDown = false;
            }
            _longFired = false;
            _hasActive = false;
        }

        private int AllocSlot()
        {
            for (int i = 0; i < 10; i++)
            {
                if (!_slots.ContainsValue(i)) return i;
            }
            return -1;
        }

        private void SendTouchFrame(uint changedId, int changedState)
        {
            int slot;
            if (changedState == 0 || !_slots.TryGetValue(changedId, out slot))
            {
                if (changedState == 2) return;
                slot = AllocSlot();
                if (slot < 0) return;
                _slots[changedId] = slot;
                changedState = 0;
            }

            var body = new StringBuilder();
            int n = 0;
            foreach (KeyValuePair<uint, int> kv in _slots)
            {
                Point pt;
                if (!_pts.TryGetValue(kv.Key, out pt)) continue;
                int x, y;
                if (!RemotePoint(pt, out x, out y)) continue;
                int state = kv.Key == changedId ? changedState : 1;
                body.Append(',').Append(kv.Value).Append(',').Append(state).Append(',').Append(x).Append(',').Append(y);
                n++;
            }
            if (changedState == 2) _slots.Remove(changedId);
            if (n > 0) _input.TouchFrame("T," + n + body + "\n");
        }

        #endregion
    }
}
