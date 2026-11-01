using GHelper.Helpers;
using GHelper.Mode;
using GHelper.UI;
using System.Windows.Forms.DataVisualization.Charting;

namespace GHelper
{
    public partial class Fans : RForm
    {

        int curIndex = -1;
        DataPoint? curPoint = null;
        int _kbIndex = 0;
        int _chartTabDirection = 0;

        Series seriesCPU;
        Series seriesGPU;

        static readonly Font _axisFont = new Font("Arial", 7F);

        const int tempMin = 20;
        const int tempMax = 110;

        const int fansMax = 100;

        ModeControl modeControl = Program.modeControl;

        // Edits the curves of the current performance mode, which FanCurveController applies
        // through Acer WMI. Each point stays within its own 10 degree column of the grid.
        public Fans()
        {

            InitializeComponent();

            buttonReset.Text = Properties.Strings.FactoryDefaults;
            checkApplyFans.Text = Properties.Strings.ApplyFanCurve;

            InitTheme(true);

            labelTip.Visible = false;
            labelTip.BackColor = Color.Transparent;

            seriesCPU = chartCPU.Series.Add("CPU");
            seriesGPU = chartGPU.Series.Add("GPU");

            seriesCPU.Color = colorStandard;
            seriesGPU.Color = colorTurbo;

            chartCPU.MouseMove += ChartCPU_MouseMove;
            chartCPU.MouseUp += ChartCPU_MouseUp;
            chartCPU.MouseLeave += ChartCPU_MouseLeave;

            chartGPU.MouseMove += ChartCPU_MouseMove;
            chartGPU.MouseUp += ChartCPU_MouseUp;
            chartGPU.MouseLeave += ChartCPU_MouseLeave;

            chartCPU.TabStop = true;
            chartGPU.TabStop = true;

            chartCPU.PreviewKeyDown += Chart_PreviewKeyDown;
            chartGPU.PreviewKeyDown += Chart_PreviewKeyDown;

            chartCPU.KeyDown += (s, e) => Chart_KeyDown(s, e, FanDevice.CPU);
            chartGPU.KeyDown += (s, e) => Chart_KeyDown(s, e, FanDevice.GPU);

            chartCPU.GotFocus += (s, e) => Chart_GotFocus(s, FanDevice.CPU);
            chartGPU.GotFocus += (s, e) => Chart_GotFocus(s, FanDevice.GPU);

            chartCPU.LostFocus += Chart_LostFocus;
            chartGPU.LostFocus += Chart_LostFocus;

            buttonReset.Click += ButtonReset_Click;

            checkApplyFans.Click += CheckApplyFans_Click;


            labelFansResult.Visible = false;

            InitAll();

            Shown += Fans_Shown;

            chartCPU.AccessibleName = "CPU fan curve";
            chartGPU.AccessibleName = "GPU fan curve";
        }

        /// <summary>
        /// Shows the curves of the current mode; called again whenever the mode changes.
        /// </summary>
        public void InitAll()
        {
            Text = Properties.Strings.FanCurves + " - " + Modes.GetCurrentName();
            InitFans();
        }

        // Acer WMI takes the fan speed as a percentage; 0 hands the fan back to firmware control
        static string ChartYLabel(int percentage)
        {
            return percentage == 0 ? "OFF" : percentage + "%";
        }

        void SetAxis(Chart chart)
        {

            chart.ChartAreas[0].AxisY.CustomLabels.Clear();

            for (int i = 0; i <= fansMax; i += 10)
            {
                chart.ChartAreas[0].AxisY.CustomLabels.Add(i - 2, i + 2, ChartYLabel(i));
            }

            chart.ChartAreas[0].AxisY.Interval = 10;

            chart.ChartAreas[0].AxisX.CustomLabels.Clear();
            for (int i = tempMin; i <= tempMax; i += 10)
            {
                string xLabel = TempHelper.IsFahrenheit
                    ? Math.Round(TempHelper.CelsiusToFahrenheit(i)).ToString()
                    : i.ToString();
                chart.ChartAreas[0].AxisX.CustomLabels.Add(i - 4.5, i + 4.5, xLabel);
            }
        }

        void SetChart(Chart chart, FanDevice device)
        {

            string title = "";
            string scale = TempHelper.IsFahrenheit ? ", %/°F" : ", %/°C";

            switch (device)
            {
                case FanDevice.CPU:
                    title = Properties.Strings.FanProfileCPU + scale;
                    break;
                case FanDevice.GPU:
                    title = Properties.Strings.FanProfileGPU + scale;
                    break;
            }

            chart.Titles[0].Text = title;

            chart.ChartAreas[0].AxisX.Minimum = tempMin;
            chart.ChartAreas[0].AxisX.Maximum = tempMax;
            chart.ChartAreas[0].AxisX.Interval = 10;

            chart.ChartAreas[0].AxisY.Minimum = 0;
            chart.ChartAreas[0].AxisY.Maximum = fansMax;

            chart.ChartAreas[0].AxisY.LabelStyle.Font = _axisFont;
            chart.ChartAreas[0].AxisX.LabelStyle.Font = _axisFont;
            chart.ChartAreas[0].AxisX.LabelStyle.Angle = 0;

            chart.ChartAreas[0].AxisX.MajorGrid.LineColor = chartGrid;
            chart.ChartAreas[0].AxisY.MajorGrid.LineColor = chartGrid;
            chart.ChartAreas[0].AxisX.LineColor = chartGrid;
            chart.ChartAreas[0].AxisY.LineColor = chartGrid;

            SetAxis(chart);

            if (chart.Legends.Count > 0)
                chart.Legends[0].Enabled = false;

        }

        public void FormPosition()
        {

            if (Height > Program.settingsForm.Height)
            {
                Top = Math.Max(0, Program.settingsForm.Top + Program.settingsForm.Height - Height);
            }
            else
            {
                Size = MinimumSize = new Size(0, Program.settingsForm.Height);
                Height = Program.settingsForm.Height;
                Top = Program.settingsForm.Top;
            }

            Left = Program.settingsForm.Left - Width - 5;
        }

        private void Fans_Shown(object? sender, EventArgs e)
        {
            FormPosition();
        }

        private void CheckApplyFans_Click(object? sender, EventArgs e)
        {
            if (sender is null) return;
            CheckBox chk = (CheckBox)sender;

            AppConfig.SetMode("auto_apply", chk.Checked ? 1 : 0);
            modeControl.SetPerformanceMode();

        }

        public void LabelFansResult(string text)
        {
            if (this.IsDisposed || !this.IsHandleCreated || this.Text == "") return;

            try { 
                BeginInvoke(delegate
                {
                    labelFansResult.Text = text;
                    labelFansResult.Visible = (text.Length > 0);
                });
            }
            catch (ObjectDisposedException) { }
        }

        public void InitFans()
        {
            SetChart(chartCPU, FanDevice.CPU);
            SetChart(chartGPU, FanDevice.GPU);

            LoadProfile(seriesCPU, FanDevice.CPU);
            LoadProfile(seriesGPU, FanDevice.GPU);

            bool applyFans = AppConfig.IsApplyFans();

            checkApplyFans.Checked = applyFans;

            if (applyFans)
            {
                seriesCPU.Color = colorStandard;
                seriesGPU.Color = colorTurbo;
            }
            else
            {
                seriesCPU.Color = Color.Gray;
                seriesGPU.Color = Color.Gray;
            }
        }


        void LoadProfile(Series series, FanDevice device, bool reset = false)
        {

            series.ChartType = SeriesChartType.Line;
            series.MarkerSize = 10;
            series.MarkerStyle = MarkerStyle.Circle;

            series.Points.Clear();

            byte[] curve = AppConfig.GetFanConfig(device);

            if (reset || IsInvalidCurve(curve))
            {
                // Acer firmware does not report its curves, so the defaults are built in
                curve = FixFanCurve(AppConfig.GetDefaultCurve(device));
            }

            byte old = 0;
            for (int i = 0; i < 8; i++)
            {
                if (curve[i] == old) curve[i]++; // preventing 2 points in same spot from default asus profiles
                series.Points.AddXY(curve[i], curve[i + 8]);
                old = curve[i];
            }

            SaveProfile(series, device);

        }

        static bool IsInvalidCurve(byte[] curve)
        {
            return curve.Length != 16 || curve.All(singleByte => singleByte == 0);
        }

        /// <summary>
        /// Spreads the built-in default curve over the grid: adds a 30 degree point when the curve starts at 40 or
        /// above, and keeps each point within its own 10 degree column.
        /// </summary>
        static byte[] FixFanCurve(byte[] curve)
        {
            var points = new Dictionary<byte, byte>();
            byte old = 0;

            for (int i = 0; i < 8; i++)
            {
                if (curve[i] <= old) curve[i] = (byte)Math.Min(100, old + 6);
                points[curve[i]] = curve[i + 8];
                old = curve[i];
            }

            var pointsFixed = new Dictionary<byte, byte>();
            bool fix = false;

            int count = 0;
            foreach (var pair in points.OrderBy(x => x.Key))
            {
                if (count == 0 && pair.Key >= 40)
                {
                    fix = true;
                    pointsFixed.Add(30, 0);
                }

                if (count != 3 || !fix)
                    pointsFixed.Add(pair.Key, pair.Value);
                count++;
            }

            count = 0;
            foreach (var pair in pointsFixed.OrderBy(x => x.Key))
            {
                int minX = 30 + (count * 10);
                curve[count] = (byte)Math.Clamp(pair.Key, minX, minX + 10);
                curve[count + 8] = pair.Value;
                count++;
            }

            return curve;
        }

        void SaveProfile(Series series, FanDevice device)
        {
            byte[] curve = new byte[16];
            int i = 0;
            foreach (DataPoint point in series.Points)
            {
                curve[i] = (byte)point.XValue;
                curve[i + 8] = (byte)point.YValues.First();
                i++;
            }

            AppConfig.SetFanConfig(device, curve);

        }

        private void ButtonReset_Click(object? sender, EventArgs e)
        {

            LoadProfile(seriesCPU, FanDevice.CPU, true);
            LoadProfile(seriesGPU, FanDevice.GPU, true);

            checkApplyFans.Checked = false;
            seriesCPU.Color = Color.Gray;
            seriesGPU.Color = Color.Gray;

            AppConfig.SetMode("auto_apply", 0);

            modeControl.ResetPerformanceMode();

            // Curves are no longer applied, so hand the fans back to firmware control
            modeControl.AutoFans();
        }

        private void Chart_Save()
        {
            curPoint = null;
            curIndex = -1;
            labelTip.Visible = false;

            SaveProfile(seriesCPU, FanDevice.CPU);
            SaveProfile(seriesGPU, FanDevice.GPU);

            // Restarts the fan curve controller with the saved curves when they are applied
            modeControl.AutoFans();
        }

        private void ChartCPU_MouseUp(object? sender, MouseEventArgs e)
        {
            Chart_Save();
        }


        private void ChartCPU_MouseLeave(object? sender, EventArgs e)
        {
            curPoint = null;
            curIndex = -1;
            labelTip.Visible = false;
            FanDragHint(false);
        }

        private void Chart_PreviewKeyDown(object? sender, PreviewKeyDownEventArgs e)
        {
            Chart chart = (Chart)sender!;
            int count = chart.Series[0].Points.Count;

            switch (e.KeyCode)
            {
                case Keys.Up:
                case Keys.Down:
                case Keys.Left:
                case Keys.Right:
                case Keys.Home:
                case Keys.End:
                    e.IsInputKey = true;
                    break;
                case Keys.Tab:
                    bool back = e.Modifiers.HasFlag(Keys.Shift);
                    if (back ? _kbIndex > 0 : _kbIndex < count - 1)
                        e.IsInputKey = true;
                    else
                        _chartTabDirection = back ? -1 : 1;
                    break;
            }
        }

        private void Chart_GotFocus(object? sender, FanDevice device)
        {
            Chart chart = (Chart)sender!;
            int count = chart.Series[0].Points.Count;
            if (count == 0) return;

            if (_chartTabDirection > 0) _kbIndex = 0;
            else if (_chartTabDirection < 0) _kbIndex = count - 1;
            else if (_kbIndex < 0 || _kbIndex >= count) _kbIndex = 0;
            _chartTabDirection = 0;

            UpdateChartTip(chart, device);
        }

        private void Chart_LostFocus(object? sender, EventArgs e)
        {
            labelTip.Visible = false;
        }

        private void Chart_KeyDown(object? sender, KeyEventArgs e, FanDevice device)
        {
            Chart chart = (Chart)sender!;
            Series series = chart.Series[0];
            int count = series.Points.Count;
            if (count == 0) return;

            if (_kbIndex < 0 || _kbIndex >= count) _kbIndex = 0;

            int step = e.Shift ? 5 : 1;

            switch (e.KeyCode)
            {
                case Keys.Tab:
                    _kbIndex = Math.Max(0, Math.Min(count - 1, e.Shift ? _kbIndex - 1 : _kbIndex + 1));
                    break;
                case Keys.Home:
                    _kbIndex = 0;
                    break;
                case Keys.End:
                    _kbIndex = count - 1;
                    break;
                case Keys.Left:
                    Chart_AdjustPoint(-step, 0, series, device);
                    break;
                case Keys.Right:
                    Chart_AdjustPoint(step, 0, series, device);
                    break;
                case Keys.Down:
                    Chart_AdjustPoint(0, -step, series, device);
                    break;
                case Keys.Up:
                    Chart_AdjustPoint(0, step, series, device);
                    break;
                default:
                    return;
            }

            UpdateChartTip(chart, device);
            e.Handled = true;
        }

        private void Chart_AdjustPoint(int dx, int dy, Series series, FanDevice device)
        {
            DataPoint point = series.Points[_kbIndex];

            double newX = point.XValue + dx;
            double newY = point.YValues[0] + dy;

            double minX = 30 + (_kbIndex * 10);
            newX = Math.Clamp(newX, minX, minX + 9);

            newY = Math.Max(0, Math.Min(fansMax, newY));
            double dymin = (newX - 70) * 1.2;
            if (newY < dymin) newY = dymin;

            point.XValue = newX;
            point.YValues[0] = newY;

            AdjustAllLevels(_kbIndex, newX, newY, series);
            SaveProfile(series, device);
        }

        private void UpdateChartTip(Chart chart, FanDevice device)
        {
            DataPoint point = chart.Series[0].Points[_kbIndex];
            labelTip.Text = TempHelper.FormatTemp(point.XValue) + ", " + ChartYLabel((int)point.YValues[0]);

            try
            {
                ChartArea ca = chart.ChartAreas[0];
                double pixX = ca.AxisX.ValueToPixelPosition(point.XValue);
                double pixY = ca.AxisY.ValueToPixelPosition(point.YValues[0]);
                labelTip.Top = (int)pixY + chart.Top;
                labelTip.Left = Math.Min(chart.Width - labelTip.Width - 20, (int)pixX - 50);
                labelTip.Visible = true;
            }
            catch { }

            if (chart.Focused)
            {
                try
                {
                    chart.AccessibilityObject.RaiseAutomationNotification(
                        System.Windows.Forms.Automation.AutomationNotificationKind.Other,
                        System.Windows.Forms.Automation.AutomationNotificationProcessing.MostRecent,
                        $"{device} point {_kbIndex + 1}, {labelTip.Text}");
                }
                catch { }
            }
        }

        private void ChartCPU_MouseMove(object? sender, MouseEventArgs e)
        {

            if (sender is null) return;
            Chart chart = (Chart)sender;

            ChartArea ca = chart.ChartAreas[0];
            Axis ax = ca.AxisX;
            Axis ay = ca.AxisY;

            bool tip = false;

            Series series = chart.Series[0];

            if (!e.Button.HasFlag(MouseButtons.Left) || curPoint == null)
            {
                try
                {
                    HitTestResult hit = chart.HitTest(e.X, e.Y);
                    if (hit.Series is not null && hit.PointIndex >= 0 && hit.PointIndex < hit.Series.Points.Count)
                    {
                        curIndex = hit.PointIndex;
                        curPoint = hit.Series.Points[curIndex];
                        tip = true;
                    }
                    else if (!e.Button.HasFlag(MouseButtons.Left))
                    {
                        curPoint = null;
                        curIndex = -1;
                    }
                }
                catch
                {
                    curPoint = null;
                    curIndex = -1;
                }
            }
            else
            {
                tip = true;
            }


            if (curPoint != null)
            {

                double dx, dy, dymin;

                try
                {
                    dx = ax.PixelPositionToValue(e.X);
                    dy = ay.PixelPositionToValue(e.Y);

                    if (dx < tempMin) dx = tempMin;
                    if (dx > tempMax) dx = tempMax;

                    if (dy < 0) dy = 0;
                    if (dy > fansMax) dy = fansMax;

                    dymin = (dx - 70) * 1.2;

                    if (dy < dymin) dy = dymin;

                    if (e.Button.HasFlag(MouseButtons.Left))
                    {
                        double deltaY = dy - curPoint.YValues[0];
                        double deltaX = dx - curPoint.XValue;

                        double minX = 30 + (curIndex * 10);
                        dx = Math.Clamp(dx, minX, minX + 9);

                        curPoint.XValue = dx;

                        if (Control.ModifierKeys == Keys.Shift)
                            AdjustAll(0, deltaY, series);
                        else
                        {
                            curPoint.YValues[0] = dy;
                            AdjustAllLevels(curIndex, dx, dy, series);
                        }

                        tip = true;
                    }

                    labelTip.Text = TempHelper.FormatTemp(curPoint.XValue) + ", " + ChartYLabel((int)curPoint.YValues[0]);
                    labelTip.Top = e.Y + ((Control)sender).Top;
                    labelTip.Left = Math.Min(chart.Width - labelTip.Width - 20, e.X - 50);

                }
                catch
                {
                    tip = false;
                }

            }

            labelTip.Visible = tip;

            FanDragHint(curPoint != null);

        }

        private void FanDragHint(bool show)
        {
            labelFansResult.Text = show ? Properties.Strings.FanDragAll : "";
            labelFansResult.ForeColor = show ? colorGray : colorTurbo;
            labelFansResult.Visible = show;
        }

        private void AdjustAll(double deltaX, double deltaY, Series series)
        {
            for (int i = 0; i < series.Points.Count; i++)
            {
                series.Points[i].XValue = Math.Max(tempMin, Math.Min(tempMax, series.Points[i].XValue + deltaX));
                series.Points[i].YValues[0] = Math.Max(0, Math.Min(100, series.Points[i].YValues[0] + deltaY));
            }
        }

        private void AdjustAllLevels(int index, double curXVal, double curYVal, Series series)
        {

            // Get the neighboring DataPoints of the hit point
            DataPoint? upperPoint = null;
            DataPoint? lowerPoint = null;

            if (index > 0)
            {
                lowerPoint = series.Points[index - 1];
            }

            if (index < series.Points.Count - 1)
            {
                upperPoint = series.Points[index + 1];
            }

            // Adjust the values according to the comparison between the value and its neighbors
            if (upperPoint != null)
            {
                if (curYVal > upperPoint.YValues[0])
                {

                    for (int i = index + 1; i < series.Points.Count; i++)
                    {
                        DataPoint curUpper = series.Points[i];
                        if (curUpper.YValues[0] >= curYVal) break;

                        curUpper.YValues[0] = curYVal;
                    }
                }
                if (curXVal > upperPoint.XValue)
                {

                    for (int i = index + 1; i < series.Points.Count; i++)
                    {
                        DataPoint curUpper = series.Points[i];
                        if (curUpper.XValue >= curXVal) break;

                        curUpper.XValue = curXVal;
                    }
                }
            }

            if (lowerPoint != null)
            {
                if (curYVal <= Math.Floor(lowerPoint.YValues[0]))
                {
                    for (int i = index - 1; i >= 0; i--)
                    {
                        DataPoint curLower = series.Points[i];
                        if (curLower.YValues[0] < curYVal) break;
                        curLower.YValues[0] = Math.Floor(curYVal);
                    }
                }
                if (curXVal < lowerPoint.XValue)
                {

                    for (int i = index - 1; i >= 0; i--)
                    {
                        DataPoint curLower = series.Points[i];
                        if (curLower.XValue <= curXVal) break;

                        curLower.XValue = curXVal;
                    }
                }
            }
        }

    }

}
