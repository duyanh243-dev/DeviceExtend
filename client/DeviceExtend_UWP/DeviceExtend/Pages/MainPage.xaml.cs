using System;
using System.Collections.Generic;
using System.Threading;
using System.Threading.Tasks;
using Windows.System;
using Windows.UI.Core;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Input;
using Windows.UI.Xaml.Media.Animation;
using Windows.UI.Xaml.Navigation;

namespace DeviceExtend
{
    public sealed partial class MainPage : Page, IBackHandler
    {
        private readonly Discovery _discovery = new Discovery();
        private int _attempt;
        private bool _connecting;
        private bool _dialogOpen;
        private CancellationTokenSource _cts;
        private TaskCompletionSource<string> _pinTcs;
        private bool _isLandscape;
        private bool _hasServers;

        public MainPage()
        {
            InitializeComponent();
            IpBox.PlaceholderText = Res.Get("enter_ip_hint");
            IpBox.Text = AppSettings.LastIp;
            ConnectButton.Content = Res.Get("connect");
            SearchingText.Text = Res.Get("searching");
            CancelButton.Content = Res.Get("cancel");
            PinTitleText.Text = Res.Get("pin_title");
            PinBox.PlaceholderText = Res.Get("pin_hint");
            PinOkButton.Content = Res.Get("dialog_ok");
            PinCancelButton.Content = Res.Get("cancel");
            _discovery.Changed += OnDiscoveryChanged;
        }

        protected override void OnNavigatedTo(NavigationEventArgs e)
        {
            base.OnNavigatedTo(e);
            Window.Current.VisibilityChanged += OnVisibilityChanged;
            _discovery.Start();
            if (e.NavigationMode == NavigationMode.Back)
                FluentPageSlide.SlideIn(RootGrid, false);
            else
                FluentPageSlide.Reset(RootGrid);
        }

        protected override void OnNavigatedFrom(NavigationEventArgs e)
        {
            base.OnNavigatedFrom(e);
            Window.Current.VisibilityChanged -= OnVisibilityChanged;
            _discovery.Stop();
            _discovery.Changed -= OnDiscoveryChanged;
        }

        public bool HandleBack()
        {
            if (_dialogOpen)
            {
                ClosePinOverlay(null);
                return true;
            }
            if (!_connecting) return false;
            CancelConnect();
            return true;
        }

        private void OnVisibilityChanged(object sender, VisibilityChangedEventArgs e)
        {
            if (e.Visible) _discovery.Start();
            else _discovery.Stop();
        }

        private void RootGrid_SizeChanged(object sender, SizeChangedEventArgs e)
        {
            ApplyResponsiveLayout(e.NewSize.Width, e.NewSize.Height);
        }

        private void ApplyResponsiveLayout(double width, double height)
        {
            if (width <= 0 || height <= 0) return;
            bool landscape = width > height && width >= 480;
            _isLandscape = landscape;

            if (landscape)
            {
                // Constrain HomeGrid to viewport height so RightScroll scrolls independently in landscape.
                HomeScroll.VerticalScrollMode = ScrollMode.Disabled;
                HomeScroll.VerticalScrollBarVisibility = ScrollBarVisibility.Disabled;
                HomeGrid.Height = height;

                RowTop.Height = new GridLength(1, GridUnitType.Star);
                RowBottom.Height = new GridLength(0);
                ColLeft.Width = new GridLength(0.44, GridUnitType.Star);
                ColRight.Width = new GridLength(0.56, GridUnitType.Star);

                Grid.SetRow(LeftPanel, 0);
                Grid.SetColumn(LeftPanel, 0);
                LeftPanel.MaxWidth = 300;
                LeftPanel.VerticalAlignment = VerticalAlignment.Center;
                LeftPanel.Margin = new Thickness(20, 14, 10, 14);

                HomeLogoImage.Width = 84;
                HomeLogoImage.Height = 84;
                AppTitleText.FontSize = 19;
                AppTitleText.Margin = new Thickness(0, 6, 0, 14);
                IpBox.Height = 42;
                ConnectButton.Height = 42;
                ConnectButton.Margin = new Thickness(0, 12, 0, 0);

                Grid.SetRow(RightScroll, 0);
                Grid.SetColumn(RightScroll, 1);
                RightScroll.VerticalScrollMode = ScrollMode.Enabled;
                RightScroll.VerticalScrollBarVisibility = ScrollBarVisibility.Auto;

                ServersContainer.MaxWidth = 520;
                ServersContainer.Margin = new Thickness(10, 60, 16, 18);
                ServersContainer.VerticalAlignment = _hasServers ? VerticalAlignment.Top : VerticalAlignment.Center;
                SearchingText.Margin = new Thickness(0, 0, 0, 0);
                ServerList.Margin = new Thickness(0, 0, 0, 0);
            }
            else
            {
                HomeGrid.Height = double.NaN;
                HomeScroll.VerticalScrollMode = ScrollMode.Enabled;
                HomeScroll.VerticalScrollBarVisibility = ScrollBarVisibility.Auto;

                RowTop.Height = GridLength.Auto;
                RowBottom.Height = GridLength.Auto;
                ColLeft.Width = new GridLength(1, GridUnitType.Star);
                ColRight.Width = new GridLength(0);

                Grid.SetRow(LeftPanel, 0);
                Grid.SetColumn(LeftPanel, 0);
                LeftPanel.MaxWidth = 340;
                LeftPanel.VerticalAlignment = VerticalAlignment.Top;
                LeftPanel.Margin = new Thickness(24, 52, 24, 0);

                HomeLogoImage.Width = 108;
                HomeLogoImage.Height = 108;
                AppTitleText.FontSize = 20;
                AppTitleText.Margin = new Thickness(0, 8, 0, 22);
                IpBox.Height = 44;
                ConnectButton.Height = 44;
                ConnectButton.Margin = new Thickness(0, 14, 0, 0);

                Grid.SetRow(RightScroll, 1);
                Grid.SetColumn(RightScroll, 0);
                RightScroll.VerticalScrollMode = ScrollMode.Disabled;
                RightScroll.VerticalScrollBarVisibility = ScrollBarVisibility.Disabled;

                ServersContainer.MaxWidth = 340;
                ServersContainer.Margin = new Thickness(24, 0, 24, 24);
                ServersContainer.VerticalAlignment = VerticalAlignment.Top;
                SearchingText.Margin = new Thickness(0, 28, 0, 0);
                ServerList.Margin = new Thickness(0, 20, 0, 0);
            }
        }

        #region Server list

        private void OnDiscoveryChanged(List<ServerEntry> list)
        {
            var ignore = Dispatcher.RunAsync(CoreDispatcherPriority.Normal, () =>
            {
                if (_connecting) return;
                _hasServers = list.Count > 0;
                ServerList.ItemsSource = list;
                SearchingText.Visibility = _hasServers ? Visibility.Collapsed : Visibility.Visible;
                if (_isLandscape)
                {
                    ServersContainer.VerticalAlignment = _hasServers ? VerticalAlignment.Top : VerticalAlignment.Center;
                }
            });
        }

        private void RowConnectButton_Loaded(object sender, RoutedEventArgs e)
        {
            ((Button)sender).Content = Res.Get("connect");
        }

        private void RowConnect_Click(object sender, RoutedEventArgs e)
        {
            string ip = ((Button)sender).Tag as string;
            if (!string.IsNullOrEmpty(ip)) BeginConnect(ip);
        }

        #endregion

        #region UI events

        private void SettingsButton_Click(object sender, RoutedEventArgs e)
        {
            FluentPageSlide.SlideOutThen(RootGrid, true, () =>
                Frame.Navigate(typeof(SettingsPage), null, new SuppressNavigationTransitionInfo()));
        }

        private void ConnectButton_Click(object sender, RoutedEventArgs e)
        {
            StartConnect();
        }

        private void IpBox_KeyDown(object sender, KeyRoutedEventArgs e)
        {
            if (e.Key == VirtualKey.Enter)
            {
                e.Handled = true;
                StartConnect();
            }
        }

        private void CancelButton_Click(object sender, RoutedEventArgs e)
        {
            CancelConnect();
        }

        private void StartConnect()
        {
            string host = (IpBox.Text ?? "").Trim();
            if (host.Length == 0)
            {
                Toaster.Show(Res.Get("error_empty_ip"), 2);
                return;
            }
            BeginConnect(host);
        }

        private static void AnimateOverlayIn(UIElement overlay, Windows.UI.Xaml.Media.ScaleTransform scale)
        {
            var ease = new CubicEase { EasingMode = EasingMode.EaseOut };
            var sb = new Storyboard();

            var fade = new DoubleAnimation { From = 0, To = 1, Duration = TimeSpan.FromMilliseconds(180), EasingFunction = ease };
            Storyboard.SetTarget(fade, overlay);
            Storyboard.SetTargetProperty(fade, "Opacity");

            var sx = new DoubleAnimation { From = 0.93, To = 1.0, Duration = TimeSpan.FromMilliseconds(200), EasingFunction = ease };
            Storyboard.SetTarget(sx, scale);
            Storyboard.SetTargetProperty(sx, "ScaleX");

            var sy = new DoubleAnimation { From = 0.93, To = 1.0, Duration = TimeSpan.FromMilliseconds(200), EasingFunction = ease };
            Storyboard.SetTarget(sy, scale);
            Storyboard.SetTargetProperty(sy, "ScaleY");

            sb.Children.Add(fade);
            sb.Children.Add(sx);
            sb.Children.Add(sy);
            sb.Begin();
        }

        private static void AnimateOverlayOut(UIElement overlay, Windows.UI.Xaml.Media.ScaleTransform scale, Action onDone)
        {
            var ease = new CubicEase { EasingMode = EasingMode.EaseIn };
            var sb = new Storyboard();

            var fade = new DoubleAnimation { To = 0, Duration = TimeSpan.FromMilliseconds(140), EasingFunction = ease };
            Storyboard.SetTarget(fade, overlay);
            Storyboard.SetTargetProperty(fade, "Opacity");

            var sx = new DoubleAnimation { To = 0.94, Duration = TimeSpan.FromMilliseconds(140), EasingFunction = ease };
            Storyboard.SetTarget(sx, scale);
            Storyboard.SetTargetProperty(sx, "ScaleX");

            var sy = new DoubleAnimation { To = 0.94, Duration = TimeSpan.FromMilliseconds(140), EasingFunction = ease };
            Storyboard.SetTarget(sy, scale);
            Storyboard.SetTargetProperty(sy, "ScaleY");

            sb.Children.Add(fade);
            sb.Children.Add(sx);
            sb.Children.Add(sy);
            sb.Completed += (s, e) => { if (onDone != null) onDone(); };
            sb.Begin();
        }

        private void ShowConnecting(bool on)
        {
            if (on)
            {
                ConnectingPanel.IsHitTestVisible = true;
                ConnectingPanel.Opacity = 0;
                ConnectingPanel.Visibility = Visibility.Visible;
                SettingsButton.Visibility = Visibility.Collapsed;
                Spinner.IsActive = true;
                StatusText.Text = Res.Get("connecting");
                AnimateOverlayIn(ConnectingPanel, ConnectingCardScale);
            }
            else
            {
                SettingsButton.Visibility = Visibility.Visible;
                Spinner.IsActive = false;
                StatusText.Text = "";
                if (ConnectingPanel.Visibility != Visibility.Visible) return;
                ConnectingPanel.IsHitTestVisible = false;
                AnimateOverlayOut(ConnectingPanel, ConnectingCardScale, () =>
                {
                    if (!_connecting)
                    {
                        ConnectingPanel.Visibility = Visibility.Collapsed;
                        ConnectingPanel.Opacity = 0;
                        ConnectingPanel.IsHitTestVisible = true;
                    }
                });
            }
        }

        private void CancelConnect()
        {
            if (!_connecting) return;
            _attempt++;
            CancellationTokenSource cts = _cts;
            if (cts != null) cts.Cancel();
            _connecting = false;
            ShowConnecting(false);
        }

        private void Fail(string message)
        {
            _connecting = false;
            ShowConnecting(false);
            if (!string.IsNullOrEmpty(message)) Toaster.Show(message, 3.5);
        }

        #endregion

        #region Connecting

        private async void BeginConnect(string host)
        {
            if (_connecting) return;
            _connecting = true;
            AppSettings.LastIp = host;
            IpBox.Text = host;
            int my = ++_attempt;
            _cts = new CancellationTokenSource();
            ShowConnecting(true);
            await RunConnectAsync(host, AppSettings.GetPin(host), my, _cts);
        }

        private async Task RunConnectAsync(string host, string pin, int attempt, CancellationTokenSource cts)
        {
            bool useH264 = AppSettings.UseH264;
            int devW = 0, devH = 0;
            if (AppSettings.AutoRes)
            {
                bool portrait = AppSettings.AutoRotate && ActualHeight > ActualWidth;
                DeviceInfo.GetStreamSize(portrait, out devW, out devH);
            }

            Action onWait = () =>
            {
                var ignore = Dispatcher.RunAsync(CoreDispatcherPriority.Normal, () =>
                {
                    if (attempt == _attempt) StatusText.Text = Res.Get("waiting_approval");
                });
            };

            ControlResult cr = await ControlClient.ConnectAsync(host, devW, devH, pin, cts.Token, onWait);
            TcpConn video = null;
            if (cr.Status == ControlStatus.OK || cr.Status == ControlStatus.Unreachable)
                video = await TcpConn.ConnectAsync(host, useH264 ? Config.H264Port : Config.MonitorPort, 5000);

            if (attempt != _attempt)
            {
                if (video != null) video.Dispose();
                if (cr.Conn != null) cr.Conn.Dispose();
                return;
            }

            if (cr.Status == ControlStatus.NeedPin || cr.Status == ControlStatus.WrongPin)
            {
                if (video != null) video.Dispose();
                bool wrong = cr.Status == ControlStatus.WrongPin;
                if (wrong) AppSettings.SetPin(host, null);
                string newPin = await PromptPinAsync(wrong);
                if (attempt != _attempt) return;
                if (newPin == null)
                {
                    Fail(null);
                    return;
                }
                _cts = new CancellationTokenSource();
                await RunConnectAsync(host, newPin, attempt, _cts);
                return;
            }

            string failure = FailureMessage(cr.Status);
            if (failure != null || video == null)
            {
                if (video != null) video.Dispose();
                if (cr.Conn != null) cr.Conn.Dispose();
                Fail(failure ?? Res.Get("error_connect_failed"));
                return;
            }

            if (cr.Status == ControlStatus.OK && !string.IsNullOrEmpty(pin)) AppSettings.SetPin(host, pin);

            _connecting = false;
            Frame.Navigate(typeof(StreamPage), new StreamArgs { Host = host, Video = video, Control = cr.Conn, H264 = useH264 });
        }

        private static string FailureMessage(ControlStatus status)
        {
            switch (status)
            {
                case ControlStatus.OK:
                case ControlStatus.Unreachable:
                    return null;
                case ControlStatus.Locked: return Res.Get("error_pin_locked");
                case ControlStatus.Denied: return Res.Get("error_denied");
                case ControlStatus.Timeout: return Res.Get("error_approve_timeout");
                case ControlStatus.NoUI: return Res.Get("error_no_ui");
                case ControlStatus.Cancelled: return "";
                default: return Res.Get("error_connect_failed");
            }
        }

        private async Task<string> PromptPinAsync(bool wrong)
        {
            if (_dialogOpen) return null;
            _dialogOpen = true;
            _pinTcs = new TaskCompletionSource<string>();
            try
            {
                PinMessageText.Text = Res.Get(wrong ? "pin_wrong" : "pin_message");
                PinBox.Password = "";
                PinOverlay.IsHitTestVisible = true;
                PinOverlay.Opacity = 0;
                PinOverlay.Visibility = Visibility.Visible;
                AnimateOverlayIn(PinOverlay, PinCardScale);
                PinBox.Focus(FocusState.Programmatic);
                return await _pinTcs.Task;
            }
            catch (Exception)
            {
                return null;
            }
            finally
            {
                _dialogOpen = false;
                _pinTcs = null;
                PinOverlay.Visibility = Visibility.Collapsed;
                PinOverlay.IsHitTestVisible = true;
            }
        }

        private void ClosePinOverlay(string result)
        {
            TaskCompletionSource<string> tcs = _pinTcs;
            if (tcs == null || tcs.Task.IsCompleted)
            {
                PinOverlay.Visibility = Visibility.Collapsed;
                return;
            }
            PinOverlay.IsHitTestVisible = false;
            AnimateOverlayOut(PinOverlay, PinCardScale, () =>
            {
                PinOverlay.Visibility = Visibility.Collapsed;
                PinOverlay.IsHitTestVisible = true;
                if (!tcs.Task.IsCompleted) tcs.TrySetResult(result);
            });
        }

        private void PinOk_Click(object sender, RoutedEventArgs e)
        {
            string val = PinBox.Password;
            ClosePinOverlay(val != null && val.Length > 0 ? val : null);
        }

        private void PinCancel_Click(object sender, RoutedEventArgs e)
        {
            ClosePinOverlay(null);
        }

        private void PinBox_KeyDown(object sender, KeyRoutedEventArgs e)
        {
            if (e.Key == VirtualKey.Enter)
            {
                e.Handled = true;
                PinOk_Click(sender, null);
            }
        }

        #endregion
    }
}
