using System.Drawing.Drawing2D;

namespace GHelper.Helpers
{

    public enum ToastIcon
    {
        BrightnessUp,
        BrightnessDown,
        BacklightUp,
        BacklightDown,
        Battery,
        Charger
    }

    public class ToastForm : OSDNativeForm
    {

        protected static string toastText = "Balanced";
        protected static ToastIcon? toastIcon = null;

        protected static System.Windows.Forms.Timer timer = new System.Windows.Forms.Timer();

        public ToastForm()
        {
            timer.Tick += timer_Tick;
            timer.Enabled = false;
            timer.Interval = 2000;
        }

        private static readonly Font _toastFont = new Font("Segoe UI", 36f, FontStyle.Bold, GraphicsUnit.Pixel);
        private static readonly SolidBrush _toastBrush = new SolidBrush(Color.FromArgb(150, Color.Black));
        private static readonly SolidBrush _toastTextBrush = new SolidBrush(Color.White);
        private static readonly StringFormat _toastFormat = new StringFormat
        {
            LineAlignment = StringAlignment.Center,
            Alignment = StringAlignment.Center
        };

        protected override void PerformPaint(PaintEventArgs e)
        {
            e.Graphics.SmoothingMode = SmoothingMode.AntiAlias;
            using (GraphicsPath path = ControlHelper.RoundedRect(Bound, 10))
                e.Graphics.FillPath(_toastBrush, path);

            using Bitmap? icon = toastIcon switch
            {
                ToastIcon.BrightnessUp   => Properties.Resources.brightness_up,
                ToastIcon.BrightnessDown => Properties.Resources.brightness_down,
                ToastIcon.BacklightUp    => Properties.Resources.backlight_up,
                ToastIcon.BacklightDown  => Properties.Resources.backlight_down,
                ToastIcon.Battery        => Properties.Resources.icons8_charged_battery_96,
                ToastIcon.Charger        => Properties.Resources.icons8_charging_battery_96,
                _                        => null
            };

            int shiftX = 0;

            if (icon is not null)
            {
                e.Graphics.DrawImage(icon, 18, 18, 64, 64);
                shiftX = 40;
            }

            e.Graphics.DrawString(toastText, _toastFont, _toastTextBrush,
                new PointF(Bound.Width / 2 + shiftX, Bound.Height / 2), _toastFormat);
        }


        public void RunToast(string text, ToastIcon? icon = null)
        {

            if (AppConfig.Is("disable_osd")) return;

            Program.settingsForm.Invoke(delegate
            {
                //Hide();
                timer.Stop();

                toastText = text;
                toastIcon = icon;

                Screen screen1 = Screen.FromHandle(Handle);

                Width = Math.Max(300, 100 + toastText.Length * 22);
                Height = 100;
                X = (screen1.Bounds.Width - Width) / 2;
                Y = screen1.Bounds.Height - 300 - Height;

                Show();
                timer.Start();


                Program.settingsForm.AccessibilityObject.RaiseAutomationNotification(
                    System.Windows.Forms.Automation.AutomationNotificationKind.ActionCompleted,
                    System.Windows.Forms.Automation.AutomationNotificationProcessing.MostRecent,
                    text);

            });

        }

        private void timer_Tick(object? sender, EventArgs e)
        {
            Hide();
            timer.Stop();
        }
    }
}
