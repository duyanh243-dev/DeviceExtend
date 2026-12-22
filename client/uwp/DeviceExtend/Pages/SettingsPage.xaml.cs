using System;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Media.Animation;
using Windows.UI.Xaml.Navigation;

namespace DeviceExtend
{
    public sealed partial class SettingsPage : Page
    {
        private bool _loading = true;

        public SettingsPage()
        {
            InitializeComponent();
            TitleText.Text = Res.Get("settings");

            DecoderTitle.Text = Res.Get("decoder");
            DecoderBox.Items.Add(Res.Get("decoder_h264"));
            DecoderBox.Items.Add(Res.Get("decoder_mjpeg"));

            InteractiveTitle.Text = Res.Get("interactive");
            InteractiveBox.Items.Add(Res.Get("interactive_touch"));
            InteractiveBox.Items.Add(Res.Get("interactive_mouse"));

            MaxResTitle.Text = Res.Get("max_res");
            MaxResBox.Items.Add(Res.Get("max_res_native"));
            MaxResBox.Items.Add(Res.Get("max_res_1280"));
            MaxResBox.Items.Add(Res.Get("max_res_960"));

            SetupSwitch(AudioTitle, AudioSwitch, "audio");
            SetupSwitch(AutoResTitle, AutoResSwitch, "auto_res");
            SetupSwitch(AutoRotateTitle, AutoRotateSwitch, "auto_rotate");

            DevTitle.Text = Res.Get("dev_settings");
            AboutTitle.Text = Res.Get("about");
        }

        private static void SetupSwitch(TextBlock title, ToggleSwitch s, string key)
        {
            title.Text = Res.Get(key);
            s.OnContent = "";
            s.OffContent = "";
        }

        protected override void OnNavigatedTo(NavigationEventArgs e)
        {
            base.OnNavigatedTo(e);
            _loading = true;
            DecoderBox.SelectedIndex = AppSettings.UseH264 ? 0 : 1;
            InteractiveBox.SelectedIndex = AppSettings.TouchMode ? 0 : 1;
            int limit = AppSettings.MaxLongEdge;
            MaxResBox.SelectedIndex = limit <= 0 ? 0 : (limit >= 1280 ? 1 : 2);
            AudioSwitch.IsOn = AppSettings.Audio;
            AutoResSwitch.IsOn = AppSettings.AutoRes;
            AutoRotateSwitch.IsOn = AppSettings.AutoRotate;
            bool dev = AppSettings.DevMode;
            DevSettingsButton.Visibility = dev ? Visibility.Visible : Visibility.Collapsed;
            AboutButton.Margin = new Thickness(0, dev ? 4 : 14, 0, 0);
            _loading = false;

            FluentPageSlide.SlideIn(RootGrid, e.NavigationMode != NavigationMode.Back);
        }

        private void Option_Changed(object sender, SelectionChangedEventArgs e)
        {
            if (_loading) return;
            if (sender == DecoderBox) AppSettings.UseH264 = DecoderBox.SelectedIndex == 0;
            else if (sender == InteractiveBox) AppSettings.TouchMode = InteractiveBox.SelectedIndex == 0;
            else if (sender == MaxResBox)
                AppSettings.MaxLongEdge = MaxResBox.SelectedIndex == 0 ? 0 : (MaxResBox.SelectedIndex == 1 ? 1280 : 960);
        }

        private void Switch_Toggled(object sender, RoutedEventArgs e)
        {
            if (_loading) return;
            if (sender == AudioSwitch) AppSettings.Audio = AudioSwitch.IsOn;
            else if (sender == AutoResSwitch) AppSettings.AutoRes = AutoResSwitch.IsOn;
            else if (sender == AutoRotateSwitch) AppSettings.AutoRotate = AutoRotateSwitch.IsOn;
        }

        private void DevSettingsButton_Click(object sender, RoutedEventArgs e)
        {
            FluentPageSlide.SlideOutThen(RootGrid, true, () =>
                Frame.Navigate(typeof(DeveloperSettingsPage), null, new SuppressNavigationTransitionInfo()));
        }

        private void AboutButton_Click(object sender, RoutedEventArgs e)
        {
            FluentPageSlide.SlideOutThen(RootGrid, true, () =>
                Frame.Navigate(typeof(AboutPage), null, new SuppressNavigationTransitionInfo()));
        }
    }
}
