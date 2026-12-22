using System;
using Windows.UI.Core;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Media;
using Windows.UI.Xaml.Media.Animation;

namespace DeviceExtend
{
    internal static class FluentPageSlide
    {
        private static Storyboard _activeSb;
        private static FrameworkElement _activeRoot;
        private static int _gen;
        private static bool _isNavigating;

        private static TranslateTransform EnsureTransform(FrameworkElement root)
        {
            TranslateTransform tx = root.RenderTransform as TranslateTransform;
            if (tx == null)
            {
                tx = new TranslateTransform();
                root.RenderTransform = tx;
            }
            return tx;
        }

        private static void CancelActive()
        {
            _gen++;
            if (_activeSb != null)
            {
                try { _activeSb.Stop(); }
                catch (Exception) { }
                _activeSb = null;
            }
            if (_activeRoot != null)
            {
                _activeRoot.CacheMode = null;
                _activeRoot = null;
            }
        }

        public static void Reset(FrameworkElement root)
        {
            _isNavigating = false;
            CancelActive();
            if (root == null) return;
            EnsureTransform(root).X = 0.0;
            root.Opacity = 1.0;
            root.CacheMode = null;
        }

        public static void SlideIn(FrameworkElement root, bool fromRight)
        {
            _isNavigating = false;
            CancelActive();
            if (root == null) return;

            double width = Window.Current != null ? Window.Current.Bounds.Width : 360.0;
            if (width <= 0) width = 360.0;

            // Windows 11 Settings uses a refined, compact horizontal glide rather than a half-screen swipe.
            double offset = fromRight
                ? Math.Min(56.0, Math.Max(40.0, width * 0.14))
                : -Math.Min(44.0, Math.Max(32.0, width * 0.11));

            TranslateTransform tx = EnsureTransform(root);
            tx.X = offset;
            root.Opacity = 0.0;
            // GPU-cache the page subtree so Lumia 930/950 XL composites the slide at smooth 60fps.
            root.CacheMode = new BitmapCache();

            int myGen = _gen;
            var ignore = root.Dispatcher.RunAsync(CoreDispatcherPriority.Normal, () =>
            {
                if (myGen != _gen) return;

                var moveEase = new QuinticEase { EasingMode = EasingMode.EaseOut };
                var fadeEase = new QuadraticEase { EasingMode = EasingMode.EaseOut };

                var sb = new Storyboard();

                var move = new DoubleAnimation
                {
                    From = offset,
                    To = 0.0,
                    Duration = TimeSpan.FromMilliseconds(fromRight ? 320 : 280),
                    EasingFunction = moveEase
                };
                Storyboard.SetTarget(move, tx);
                Storyboard.SetTargetProperty(move, "X");

                var fade = new DoubleAnimation
                {
                    From = 0.0,
                    To = 1.0,
                    Duration = TimeSpan.FromMilliseconds(fromRight ? 175 : 155),
                    EasingFunction = fadeEase
                };
                Storyboard.SetTarget(fade, root);
                Storyboard.SetTargetProperty(fade, "Opacity");

                sb.Children.Add(move);
                sb.Children.Add(fade);

                _activeSb = sb;
                _activeRoot = root;

                sb.Completed += (s, e) =>
                {
                    if (myGen != _gen) return;
                    tx.X = 0.0;
                    root.Opacity = 1.0;
                    root.CacheMode = null;
                    _activeSb = null;
                    _activeRoot = null;
                };

                sb.Begin();
            });
        }

        public static void SlideOutThen(FrameworkElement root, bool toLeft, Action onComplete)
        {
            if (onComplete == null) return;
            if (_isNavigating) return;
            if (root == null)
            {
                onComplete();
                return;
            }

            _isNavigating = true;
            CancelActive();

            TranslateTransform tx = EnsureTransform(root);
            double exitOffset = toLeft ? -22.0 : 22.0;
            root.CacheMode = new BitmapCache();

            int myGen = _gen;
            var ease = new QuadraticEase { EasingMode = EasingMode.EaseIn };
            var sb = new Storyboard();

            var move = new DoubleAnimation
            {
                From = tx.X,
                To = exitOffset,
                Duration = TimeSpan.FromMilliseconds(95),
                EasingFunction = ease
            };
            Storyboard.SetTarget(move, tx);
            Storyboard.SetTargetProperty(move, "X");

            var fade = new DoubleAnimation
            {
                From = root.Opacity,
                To = 0.0,
                Duration = TimeSpan.FromMilliseconds(85),
                EasingFunction = ease
            };
            Storyboard.SetTarget(fade, root);
            Storyboard.SetTargetProperty(fade, "Opacity");

            sb.Children.Add(move);
            sb.Children.Add(fade);

            _activeSb = sb;
            _activeRoot = root;

            sb.Completed += (s, e) =>
            {
                if (myGen != _gen)
                {
                    _isNavigating = false;
                    return;
                }
                root.CacheMode = null;
                _activeSb = null;
                _activeRoot = null;
                _isNavigating = false;
                try { onComplete(); }
                catch (Exception) { }
            };

            sb.Begin();
        }
    }
}
