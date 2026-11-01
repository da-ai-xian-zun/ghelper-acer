using System.Drawing.Drawing2D;

namespace GHelper.UI
{
    public class RColorButton : RButton
    {
        private Color? swatchColor;
        public Color? SwatchColor
        {
            get => swatchColor;
            set { if (swatchColor != value) { swatchColor = value; Invalidate(); } }
        }

        protected override void OnPaint(PaintEventArgs pevent)
        {
            base.OnPaint(pevent);

            if (!swatchColor.HasValue || swatchColor.Value.A == 0) return;

            Rectangle rect = ClientRectangle;
            int size = (int)Math.Round(rect.Height * 0.45f);
            int margin = (rect.Height - size) / 2;
            if (size <= 0) return;
            int radius = (int)Math.Round(pevent.Graphics.DpiX / 192.0f * BorderRadius, MidpointRounding.AwayFromZero);

            var g = pevent.Graphics;
            g.SmoothingMode = SmoothingMode.AntiAlias;

            int x = rect.Width - margin - size;
            DrawSwatch(g, new Rectangle(x, margin, size, size), radius, swatchColor.Value);
        }

        private static void DrawSwatch(Graphics g, Rectangle rect, int radius, Color color)
        {
            int d = radius * 2;
            using var path = new GraphicsPath();
            if (d > 0)
            {
                path.AddArc(rect.X, rect.Y, d, d, 180, 90);
                path.AddArc(rect.Right - d, rect.Y, d, d, 270, 90);
                path.AddArc(rect.Right - d, rect.Bottom - d, d, d, 0, 90);
                path.AddArc(rect.X, rect.Bottom - d, d, d, 90, 90);
                path.CloseFigure();
            }
            else path.AddRectangle(rect);

            using var brush = new SolidBrush(color);
            using var pen = new Pen(RForm.borderMain);
            g.FillPath(brush, path);
            g.DrawPath(pen, path);
        }
    }
}
