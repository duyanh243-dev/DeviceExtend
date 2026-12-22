using System;
using Windows.ApplicationModel;
using Windows.ApplicationModel.Activation;
using Windows.UI.Core;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Media;
using Windows.UI.Xaml.Media.Animation;
using Windows.UI.Xaml.Navigation;

namespace DeviceExtend
{
    internal interface IBackHandler
    {
        bool HandleBack();
    }

    sealed partial class App : Application
    {
        public App()
        {
            InitializeComponent();
            Suspending += OnSuspending;
        }

        protected override void OnLaunched(LaunchActivatedEventArgs e)
        {
            Frame root = Window.Current.Content as Frame;
            if (root == null)
            {
                root = new Frame();
                bool isLight = Application.Current.RequestedTheme == ApplicationTheme.Light;
                root.Background = new SolidColorBrush(isLight
                    ? Windows.UI.Color.FromArgb(0xFF, 0xF3, 0xF3, 0xF5)
                    : Windows.UI.Color.FromArgb(0xFF, 0x20, 0x20, 0x22));
                root.ContentTransitions = new TransitionCollection
                {
                    new NavigationThemeTransition
                    {
                        DefaultNavigationTransitionInfo = new DrillInNavigationTransitionInfo()
                    }
                };
                root.NavigationFailed += OnNavigationFailed;
                root.Navigated += OnNavigated;
                Window.Current.Content = root;
                SystemNavigationManager.GetForCurrentView().BackRequested += OnBackRequested;
            }
            if (!e.PrelaunchActivated)
            {
                if (root.Content == null) root.Navigate(typeof(MainPage), e.Arguments);
                Window.Current.Activate();
            }
        }

        private void OnNavigationFailed(object sender, NavigationFailedEventArgs e)
        {
            throw new Exception("Failed to load page " + e.SourcePageType.FullName);
        }

        private void OnNavigated(object sender, NavigationEventArgs e)
        {
            Frame f = (Frame)sender;
            SystemNavigationManager.GetForCurrentView().AppViewBackButtonVisibility =
                f.CanGoBack ? AppViewBackButtonVisibility.Visible : AppViewBackButtonVisibility.Collapsed;
        }

        private void OnBackRequested(object sender, BackRequestedEventArgs e)
        {
            Frame f = Window.Current.Content as Frame;
            if (f == null) return;
            IBackHandler handler = f.Content as IBackHandler;
            if (handler != null && handler.HandleBack())
            {
                e.Handled = true;
                return;
            }
            if (f.CanGoBack)
            {
                e.Handled = true;
                Page current = f.Content as Page;
                if (current is AboutPage || current is DeveloperSettingsPage || current is SettingsPage)
                {
                    FrameworkElement root = current.Content as FrameworkElement;
                    FluentPageSlide.SlideOutThen(root, false, () =>
                    {
                        if (f.CanGoBack) f.GoBack(new SuppressNavigationTransitionInfo());
                    });
                }
                else
                {
                    f.GoBack();
                }
            }
        }

        private void OnSuspending(object sender, SuspendingEventArgs e)
        {
            SuspendingDeferral deferral = e.SuspendingOperation.GetDeferral();
            deferral.Complete();
        }
    }
}
