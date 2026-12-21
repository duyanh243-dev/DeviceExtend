using System;
using System.Threading.Tasks;
using Windows.ApplicationModel.Core;
using Windows.Foundation;
using Windows.UI;
using Windows.UI.Core;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Controls.Primitives;
using Windows.UI.Xaml.Media;
using Windows.UI.Xaml.Media.Animation;

namespace DeviceExtend
{
    internal static class Toaster
    {
        public static void Show(string text, double seconds = 3)
        {
            var ignore = CoreApplication.MainView.CoreWindow.Dispatcher.RunAsync(CoreDispatcherPriority.Normal, async () =>
            {
                try
                {
                    Rect bounds = Window.Current.Bounds;
                    bool isLight = Application.Current.RequestedTheme == ApplicationTheme.Light;
                    var label = new TextBlock
                    {
                        Text = text,
                        Foreground = new SolidColorBrush(isLight ? Color.FromArgb(0xFF, 0x1A, 0x1A, 0x1A) : Colors.White),
                        FontSize = 15,
                        TextWrapping = TextWrapping.Wrap,
                        Margin = new Thickness(16, 10, 16, 10)
                    };
                    var translate = new TranslateTransform { Y = 16 };
                    var box = new Border
                    {
                        Background = new SolidColorBrush(isLight
                            ? Color.FromArgb(0xF5, 0xFA, 0xFA, 0xFC)
                            : Color.FromArgb(0xF2, 0x2C, 0x2C, 0x2E)),
                        BorderBrush = new SolidColorBrush(isLight
                            ? Color.FromArgb(0xFF, 0xD4, 0xD4, 0xDA)
                            : Color.FromArgb(0xFF, 0x45, 0x45, 0x4A)),
                        BorderThickness = new Thickness(1),
                        CornerRadius = new CornerRadius(8),
                        MaxWidth = Math.Max(120, bounds.Width - 40),
                        Opacity = 0,
                        RenderTransform = translate,
                        Child = label
                    };
                    box.Measure(new Size(bounds.Width, bounds.Height));
                    var popup = new Popup
                    {
                        Child = box,
                        IsHitTestVisible = false,
                        HorizontalOffset = Math.Max(0, (bounds.Width - box.DesiredSize.Width) / 2),
                        VerticalOffset = Math.Max(0, bounds.Height - box.DesiredSize.Height - 90)
                    };
                    popup.IsOpen = true;

                    var ease = new CubicEase { EasingMode = EasingMode.EaseOut };
                    var sbIn = new Storyboard();
                    var fadeIn = new DoubleAnimation
                    {
                        From = 0,
                        To = 1,
                        Duration = TimeSpan.FromMilliseconds(200),
                        EasingFunction = ease
                    };
                    Storyboard.SetTarget(fadeIn, box);
                    Storyboard.SetTargetProperty(fadeIn, "Opacity");
                    var slideIn = new DoubleAnimation
                    {
                        From = 16,
                        To = 0,
                        Duration = TimeSpan.FromMilliseconds(220),
                        EasingFunction = ease
                    };
                    Storyboard.SetTarget(slideIn, translate);
                    Storyboard.SetTargetProperty(slideIn, "Y");
                    sbIn.Children.Add(fadeIn);
                    sbIn.Children.Add(slideIn);
                    sbIn.Begin();

                    await Task.Delay(TimeSpan.FromSeconds(Math.Max(0.3, seconds - 0.18)));

                    var sbOut = new Storyboard();
                    var fadeOut = new DoubleAnimation
                    {
                        From = 1,
                        To = 0,
                        Duration = TimeSpan.FromMilliseconds(180)
                    };
                    Storyboard.SetTarget(fadeOut, box);
                    Storyboard.SetTargetProperty(fadeOut, "Opacity");
                    sbOut.Children.Add(fadeOut);
                    sbOut.Begin();
                    await Task.Delay(185);
                    popup.IsOpen = false;
                }
                catch (Exception) { }
            });
        }
    }
}
