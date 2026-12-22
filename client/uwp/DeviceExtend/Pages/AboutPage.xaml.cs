using System;
using Windows.System;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Input;
using Windows.UI.Xaml.Navigation;

namespace DeviceExtend
{
    public sealed partial class AboutPage : Page
    {
        private int _taps;

        public AboutPage()
        {
            InitializeComponent();
            BodyText.Text = Res.Get("about_body");
            GitHubLabel.Text = Res.Get("about_github");
            GitHubLink.Content = Res.Get("about_github_name");
            DonateLabel.Text = Res.Get("about_donate");
            DonateText.Text = Res.Get("about_donate_name");
            ChangelogText.Text = "Changelog\n\n" + Config.Changelog;
        }

        protected override void OnNavigatedTo(NavigationEventArgs e)
        {
            base.OnNavigatedTo(e);
            _taps = AppSettings.DevMode ? 5 : 0;
            RefreshMode();
            FluentPageSlide.SlideIn(RootGrid, true);
        }

        private void RefreshMode()
        {
            bool dev = AppSettings.DevMode;
            VersionText.Text = dev ? "Build " + Config.Build + " (v" + Config.Version + ")" : "v" + Config.Version;
            InfoScroll.Visibility = dev ? Visibility.Collapsed : Visibility.Visible;
            ChangelogScroll.Visibility = dev ? Visibility.Visible : Visibility.Collapsed;
        }

        private void VersionText_Tapped(object sender, TappedRoutedEventArgs e)
        {
            _taps++;
            if (_taps < 5) return;
            if (!AppSettings.DevMode)
            {
                AppSettings.DevMode = true;
                Toaster.Show(Res.Get("dev_mode_on"), 3);
                RefreshMode();
            }
            else if (_taps > 5)
            {
                Toaster.Show(Res.Get("dev_mode_already"), 3);
            }
        }

        private async void GitHubLink_Click(object sender, RoutedEventArgs e)
        {
            try { await Launcher.LaunchUriAsync(new Uri(Config.GitHubUrl)); }
            catch (Exception) { }
        }
    }
}
