using System;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Media;
using Windows.UI.Xaml.Media.Animation;

namespace DeviceExtend
{
    public static class FluentSwitch
    {
        public static readonly DependencyProperty AnimateProperty =
            DependencyProperty.RegisterAttached(
                "Animate",
                typeof(bool),
                typeof(FluentSwitch),
                new PropertyMetadata(false, OnAnimateChanged));

        public static bool GetAnimate(DependencyObject obj)
        {
            return (bool)obj.GetValue(AnimateProperty);
        }

        public static void SetAnimate(DependencyObject obj, bool value)
        {
            obj.SetValue(AnimateProperty, value);
        }

        private static void OnAnimateChanged(DependencyObject d, DependencyPropertyChangedEventArgs e)
        {
            ToggleSwitch ts = d as ToggleSwitch;
            if (ts == null) return;
            if ((bool)e.NewValue)
            {
                ts.Loaded -= OnLoaded;
                ts.Loaded += OnLoaded;
                ts.Toggled -= OnToggled;
                ts.Toggled += OnToggled;
            }
            else
            {
                ts.Loaded -= OnLoaded;
                ts.Toggled -= OnToggled;
            }
        }

        private static void OnLoaded(object sender, RoutedEventArgs e)
        {
            ToggleSwitch ts = sender as ToggleSwitch;
            if (ts != null) ApplyVisualState(ts, false);
        }

        private static void OnToggled(object sender, RoutedEventArgs e)
        {
            ToggleSwitch ts = sender as ToggleSwitch;
            if (ts != null) ApplyVisualState(ts, true);
        }

        private static void ApplyVisualState(ToggleSwitch ts, bool animate)
        {
            FrameworkElement motion = FindDescendantByName(ts, "SwitchKnobMotion");
            UIElement trackOn = FindDescendantByName(ts, "SwitchTrackOn");
            UIElement knobOn = FindDescendantByName(ts, "KnobOn");
            if (motion == null) return;

            TranslateTransform tx = motion.RenderTransform as TranslateTransform;
            if (tx == null)
            {
                tx = new TranslateTransform();
                motion.RenderTransform = tx;
            }

            double targetX = ts.IsOn ? 22.0 : 0.0;
            double targetOn = ts.IsOn ? 1.0 : 0.0;

            if (!animate)
            {
                tx.X = targetX;
                if (trackOn != null) trackOn.Opacity = targetOn;
                if (knobOn != null) knobOn.Opacity = targetOn;
                return;
            }

            var ease = new CubicEase { EasingMode = EasingMode.EaseOut };
            var sb = new Storyboard();

            var moveAnim = new DoubleAnimation
            {
                To = targetX,
                Duration = TimeSpan.FromMilliseconds(180),
                EasingFunction = ease
            };
            Storyboard.SetTarget(moveAnim, tx);
            Storyboard.SetTargetProperty(moveAnim, "X");
            sb.Children.Add(moveAnim);

            if (trackOn != null)
            {
                var trackAnim = new DoubleAnimation
                {
                    To = targetOn,
                    Duration = TimeSpan.FromMilliseconds(180),
                    EasingFunction = ease
                };
                Storyboard.SetTarget(trackAnim, trackOn);
                Storyboard.SetTargetProperty(trackAnim, "Opacity");
                sb.Children.Add(trackAnim);
            }

            if (knobOn != null)
            {
                var knobAnim = new DoubleAnimation
                {
                    To = targetOn,
                    Duration = TimeSpan.FromMilliseconds(180),
                    EasingFunction = ease
                };
                Storyboard.SetTarget(knobAnim, knobOn);
                Storyboard.SetTargetProperty(knobAnim, "Opacity");
                sb.Children.Add(knobAnim);
            }

            sb.Begin();
        }

        private static FrameworkElement FindDescendantByName(DependencyObject root, string name)
        {
            if (root == null) return null;
            int count = VisualTreeHelper.GetChildrenCount(root);
            for (int i = 0; i < count; i++)
            {
                DependencyObject child = VisualTreeHelper.GetChild(root, i);
                FrameworkElement fe = child as FrameworkElement;
                if (fe != null && fe.Name == name) return fe;
                FrameworkElement found = FindDescendantByName(child, name);
                if (found != null) return found;
            }
            return null;
        }
    }
}
