using GHelper.Display;
using GHelper.Helpers;
using GHelper.Input;
using GHelper.Mode;
using GHelper.UI;
using GHelper.USB;
using Microsoft.Win32;

namespace GHelper
{
    public partial class SettingsForm : RForm
    {
        public Fans? fansForm;

        // 性能 and 节能 are not in the designer layout; InitModeButtons places them with the others
        private readonly RButton buttonPerformance = CreateModeButton("性能", new Bitmap(Properties.Resources.icons8_flash_48, new Size(32, 32)), colorTurbo);
        private readonly RButton buttonEcoAcer = CreateModeButton("节能", Properties.Resources.icons8_leaf_48, colorEco);

        // Power line state the mode buttons were last laid out for
        private bool? layoutOnBattery;

        static long lastLostFocus;

        // Set while the keyboard controls are updated from code, so their change handlers don't re-apply lighting
        bool keyboardUiUpdating = false;

        public SettingsForm()
        {

            InitializeComponent();
            // Before the theme, which colors and scales the buttons in the window
            InitModeButtons();
            InitTheme(true);

            buttonBalanced.Text = "平衡";
            buttonFans.Text = "风扇";
            buttonSilent.Text = "安静";
            buttonTurbo.Text = "极速";

            buttonScreenAuto.Text = Properties.Strings.AutoMode;

            buttonKeyboardColor.Text = Properties.Strings.Color;

            labelPerf.Text = Properties.Strings.PerformanceMode;
            labelSreen.Text = Properties.Strings.LaptopScreen;
            labelKeyboard.Text = Properties.Strings.LaptopKeyboard;

            checkStartup.Text = Properties.Strings.RunOnStartup;

            // Accessible Labels
            panelPerformance.AccessibleName = Properties.Strings.PerformanceMode;
            buttonSilent.AccessibleName = "ECO";
            buttonBalanced.AccessibleName = "BALANCED";
            buttonTurbo.AccessibleName = "TURBO";
            buttonFans.AccessibleName = Properties.Strings.FanCurves;
            panelScreen.AccessibleName = Properties.Strings.LaptopScreen;

            buttonScreenAuto.AccessibleName = Properties.Strings.AutoMode;

            panelKeyboard.AccessibleName = Properties.Strings.LaptopKeyboard;
            buttonKeyboardColor.AccessibleName = Properties.Strings.LaptopKeyboard + " " + Properties.Strings.Color;
            sliderKeyboardBrightness.AccessibleName = Properties.Strings.LaptopBacklight;

            FormClosing += SettingsForm_FormClosing;
            Deactivate += SettingsForm_LostFocus;

            buttonSilent.BorderColor = colorEco;
            buttonBalanced.BorderColor = colorStandard;
            buttonTurbo.BorderColor = colorTurbo;

            button60Hz.BorderColor = colorGray;
            button120Hz.BorderColor = colorGray;
            buttonScreenAuto.BorderColor = colorGray;

            VisibleChanged += SettingsForm_VisibleChanged;

            button60Hz.Click += Button60Hz_Click;
            button120Hz.Click += Button120Hz_Click;
            buttonScreenAuto.Click += ButtonScreenAuto_Click;

            buttonKeyboardColor.Click += ButtonKeyboardColor_Click;
            sliderKeyboardBrightness.ValueChanged += SliderKeyboardBrightness_ValueChanged;

            buttonFans.Click += ButtonFans_Click;
            buttonQuit.Click += ButtonQuit_Click;


            // 以 Task Scheduler 中的实际注册状态为准，避免配置记录与实际不一致
            checkStartup.Checked = Startup.IsScheduled();
            checkStartup.CheckedChanged += CheckStartup_CheckedChanged;

            buttonScreenAuto.MouseMove += ButtonScreenAuto_MouseHover;
            buttonScreenAuto.MouseLeave += ButtonScreen_MouseLeave;

            button60Hz.MouseMove += Button60Hz_MouseHover;
            button60Hz.MouseLeave += ButtonScreen_MouseLeave;

            button120Hz.MouseMove += Button120Hz_MouseHover;
            button120Hz.MouseLeave += ButtonScreen_MouseLeave;

            Text = "G-Helper — " + AppConfig.GetModelShort();
            TopMost = AppConfig.Is("topmost");

            //This will auto position the window again when it resizes. Might mess with position if people drag the window somewhere else.
            this.Resize += SettingsForm_Resize;

            labelBacklight.ForeColor = colorStandard;

            panelPerformance.Focus();

            UpdateAcerModeVisibility();
            SystemEvents.PowerModeChanged += AcerSystemEvents_PowerModeChanged;
        }

        private void SettingsForm_LostFocus(object? sender, EventArgs e)
        {
            lastLostFocus = DateTimeOffset.Now.ToUnixTimeMilliseconds();
        }

        private void SettingsForm_Resize(object? sender, EventArgs e)
        {
            Left = Screen.FromControl(this).WorkingArea.Width - 10 - Width;
            Top = Screen.FromControl(this).WorkingArea.Height - 10 - Height;
        }

        private void SettingsForm_VisibleChanged(object? sender, EventArgs e)
        {
            if (this.Visible)
            {
                BeginInvoke(new Action(() =>
                {
                    ScreenControl.InitScreen();
                    VisualiseAura();
                }));
            }
        }

        protected override void WndProc(ref Message m)
        {
            if (m.Msg == NativeMethods.WM_POWERBROADCAST && m.WParam == (IntPtr)NativeMethods.PBT_POWERSETTINGCHANGE)
            {
                if (m.GetLParam(typeof(NativeMethods.POWERBROADCAST_SETTING)) is NativeMethods.POWERBROADCAST_SETTING settings &&
                    settings.PowerSetting == NativeMethods.PowerSettingGuid.ConsoleDisplayState)
                {
                    switch (settings.Data)
                    {
                        case 0:
                            Aura.SleepBrightness();
                            break;
                        case 1:
                            Program.SetAutoModes(wakeup: true);
                            break;
                    }
                }
                m.Result = (IntPtr)1;
            }

            if (m.Msg == Program.WM_TASKBARCREATED)
            {
                if (Program.trayIcon is not null) Program.trayIcon.Visible = true;
            }

            try
            {
                base.WndProc(ref m);
            }
            catch { }
        }

        private void Button120Hz_MouseHover(object? sender, EventArgs e)
        {
            labelTipScreen.Text = Properties.Strings.MaxRefreshTooltip;
        }

        private void Button60Hz_MouseHover(object? sender, EventArgs e)
        {
            labelTipScreen.Text = Properties.Strings.MinRefreshTooltip.Replace("60", ScreenControl.MIN_RATE.ToString());
        }

        private void ButtonScreen_MouseLeave(object? sender, EventArgs e)
        {
            labelTipScreen.Text = "";
        }

        private void ButtonScreenAuto_MouseHover(object? sender, EventArgs e)
        {
            labelTipScreen.Text = Properties.Strings.AutoRefreshTooltip.Replace("60", ScreenControl.MIN_RATE.ToString());
        }

        private void ButtonScreenAuto_Click(object? sender, EventArgs e)
        {
            ScreenControl.SetAutoRefresh(1);
            ScreenControl.AutoScreen();
        }


        private void CheckStartup_CheckedChanged(object? sender, EventArgs e)
        {
            if (sender is null) return;
            CheckBox chk = (CheckBox)sender;

            if (chk.Checked)
                Startup.Schedule();
            else
                Startup.UnSchedule();
        }

        public void FansInit()
        {
            if (fansForm == null || fansForm.Text == "") return;
            Invoke(fansForm.InitAll);
        }

        public void FansToggle()
        {
            if (fansForm == null || fansForm.Text == "")
            {
                fansForm = new Fans();
                AddOwnedForm(fansForm);
            }

            if (fansForm.Visible)
            {
                fansForm.Close();
            }
            else
            {
                fansForm.FormPosition();
                fansForm.Show();
            }

        }

        private void ButtonFans_Click(object? sender, EventArgs e)
        {
            FansToggle();
        }

        private void SetColorPicker(string colorField, Color initial)
        {
            RColorPicker colorDlg = new RColorPicker(initial);
            colorDlg.ColorChanged += c =>
            {
                AppConfig.Set(colorField, c.ToArgb());
                // Update in-memory color BEFORE applying
                Aura.Color1 = c;
                SetAura();
            };
            colorDlg.ShowDialog(this);
        }

        private void ButtonKeyboardColor_Click(object? sender, EventArgs e)
        {
            SetColorPicker("aura_color", Aura.Color1);
        }

        public void InitAura()
        {
            Aura.SetColor(AppConfig.Get("aura_color"));

            VisualiseAura();
        }

        public void SetAura()
        {
            Task.Run(() =>
            {
                Aura.ApplyAura();
                VisualiseAura();
            });
        }

        private void _VisualiseAura()
        {
            buttonKeyboardColor.SwatchColor = Aura.Color1;

            int level = InputDispatcher.GetBacklight();
            keyboardUiUpdating = true;
            try
            {
                sliderKeyboardBrightness.Value = level;
            }
            finally
            {
                keyboardUiUpdating = false;
            }

            string levelName = InputDispatcher.GetBacklightName(level);
            sliderKeyboardBrightness.AccessibleName = Properties.Strings.LaptopBacklight + ": " + levelName;
            labelBacklight.Cursor = Cursors.Default;
            labelBacklight.Text = Properties.Strings.LaptopBacklight + ": " + levelName;
        }

        private void SliderKeyboardBrightness_ValueChanged(object? sender, EventArgs e)
        {
            if (keyboardUiUpdating) return;
            InputDispatcher.SetBacklightLevel(sliderKeyboardBrightness.Value);
            VisualiseAura();
        }

        public void VisualiseAura()
        {
            if (InvokeRequired)
                Invoke(_VisualiseAura);
            else
                _VisualiseAura();
        }


        private void Button120Hz_Click(object? sender, EventArgs e)
        {
            ScreenControl.SetAutoRefresh(0);
            ScreenControl.SetScreen(ScreenControl.MAX_REFRESH, 1);
        }

        private void Button60Hz_Click(object? sender, EventArgs e)
        {
            ScreenControl.SetAutoRefresh(0);
            ScreenControl.SetScreen(ScreenControl.MIN_RATE, 0);
        }

        public void VisualiseScreen(bool screenEnabled, bool screenAuto, int frequency, int maxFrequency)
        {
            ButtonEnabled(button60Hz, screenEnabled);
            ButtonEnabled(button120Hz, screenEnabled);
            ButtonEnabled(buttonScreenAuto, screenEnabled);

            labelSreen.Text = screenEnabled
                ? Properties.Strings.LaptopScreen + ": " + frequency + "Hz"
                : Properties.Strings.LaptopScreen + ": " + Properties.Strings.TurnedOff;

            panelScreen.AccessibleName = labelSreen.Text;

            button60Hz.Activated = false;
            button120Hz.Activated = false;
            buttonScreenAuto.Activated = false;

            if (screenAuto)
            {
                buttonScreenAuto.Activated = true;
            }
            else if (frequency == ScreenControl.MIN_RATE)
            {
                button60Hz.Activated = true;
            }
            else if (frequency > ScreenControl.MIN_RATE)
            {
                button120Hz.Activated = true;
            }

            button60Hz.Text = ScreenControl.MIN_RATE + "Hz";

            if (maxFrequency > ScreenControl.MIN_RATE)
            {
                button120Hz.Text = maxFrequency.ToString() + "Hz";
                panelScreen.Visible = true;
                tableScreen.Visible = true;
            }
            else if (maxFrequency > 0)
            {
                tableScreen.Visible = false;
                panelScreen.Visible = false;
            }
        }

        private void ButtonQuit_Click(object? sender, EventArgs e)
        {
            Close();
            Program.trayIcon.Visible = false;
            Application.Exit();
        }

        /// <summary>
        /// Closes all forms except the settings. Hides the settings
        /// </summary>
        public void HideAll()
        {
            this.Hide();
            if (fansForm != null && fansForm.Text != "") fansForm.Close();
            MemoryHelper.TrimAfter();
        }

        /// <summary>
        /// Brings all visible windows to the top, with settings being the focus
        /// </summary>
        public void ShowAll()
        {
            this.Activate();
            this.TopMost = true;
            this.TopMost = AppConfig.Is("topmost");
        }

        /// <summary>
        /// Check if any of fans, keyboard, update, or itself has focus
        /// </summary>
        /// <returns>Focus state</returns>
        public bool HasAnyFocus(bool lostFocusCheck = false)
        {
            return (fansForm != null && fansForm.ContainsFocus) ||
                   this.ContainsFocus ||
                   (lostFocusCheck && Math.Abs(DateTimeOffset.Now.ToUnixTimeMilliseconds() - lastLostFocus) < 300);
        }

        private void SettingsForm_FormClosing(object? sender, FormClosingEventArgs e)
        {
            if (e.CloseReason == CloseReason.UserClosing)
            {
                e.Cancel = true;
                HideAll();
            }
        }


        public void LabelFansResult(string text)
        {
            if (fansForm != null && !fansForm.IsDisposed && fansForm.Text != "")
                fansForm.LabelFansResult(text);
        }

        static RButton CreateModeButton(string text, Image image, Color borderColor)
        {
            var button = new RButton
            {
                BackColor = SystemColors.ControlLightLight,
                BackgroundImageLayout = ImageLayout.None,
                BorderColor = borderColor,
                BorderRadius = 5,
                Dock = DockStyle.Fill,
                FlatStyle = FlatStyle.Flat,
                ForeColor = SystemColors.ControlText,
                Image = image,
                ImageAlign = ContentAlignment.BottomCenter,
                Margin = new Padding(4),
                Text = text,
                TextImageRelation = TextImageRelation.ImageAboveText,
                UseVisualStyleBackColor = false,
            };
            button.FlatAppearance.BorderSize = 0;
            return button;
        }

        /// <summary>
        /// Two rows of three: 安静 节能 风扇 / 平衡 性能 极速. UpdateAcerModeVisibility hides the second row on battery.
        /// </summary>
        private void InitModeButtons()
        {
            tablePerf.SuspendLayout();
            tablePerf.Controls.Clear();
            tablePerf.Controls.Add(buttonSilent, 0, 0);
            tablePerf.Controls.Add(buttonEcoAcer, 1, 0);
            tablePerf.Controls.Add(buttonFans, 2, 0);
            tablePerf.Controls.Add(buttonBalanced, 0, 1);
            tablePerf.Controls.Add(buttonPerformance, 1, 1);
            tablePerf.Controls.Add(buttonTurbo, 2, 1);
            tablePerf.ResumeLayout();

            buttonSilent.Click += (s, e) => Program.modeControl.SetPerformanceMode(2);
            buttonEcoAcer.Click += (s, e) => Program.modeControl.SetPerformanceMode(4);
            buttonBalanced.Click += (s, e) => Program.modeControl.SetPerformanceMode(0);
            buttonPerformance.Click += (s, e) => Program.modeControl.SetPerformanceMode(3);
            buttonTurbo.Click += (s, e) => Program.modeControl.SetPerformanceMode(1);
        }

        /// <summary>
        /// Shows 平衡, 性能 and 极速 only when plugged in. Runs on every power status change (battery level
        /// changes included), so it only touches the layout when the power line state changed.
        /// </summary>
        public void UpdateAcerModeVisibility()
        {
            if (InvokeRequired)
            {
                try { Invoke(UpdateAcerModeVisibility); } catch (ObjectDisposedException) { }
                return;
            }

            bool onBattery = SystemInformation.PowerStatus.PowerLineStatus != PowerLineStatus.Online;
            if (layoutOnBattery == onBattery) return;
            layoutOnBattery = onBattery;

            tablePerf.SuspendLayout();
            buttonBalanced.Visible = buttonPerformance.Visible = buttonTurbo.Visible = !onBattery;
            tablePerf.RowStyles[0] = new RowStyle(SizeType.Absolute, 80F);
            tablePerf.RowStyles[1] = new RowStyle(SizeType.Absolute, onBattery ? 0F : 80F);
            tablePerf.ResumeLayout(true);

            VisualiseMode(Modes.GetCurrent());

            // Keyboard brightness is stored per power source
            VisualiseAura();
        }

        private async void AcerSystemEvents_PowerModeChanged(object? sender, PowerModeChangedEventArgs e)
        {
            if (e.Mode == PowerModes.Resume)
            {
                // Delay to let power status settle without blocking the thread that raised the event
                await Task.Delay(1000);
            }
            UpdateAcerModeVisibility();
        }

        public void ShowMode(int mode)
        {
            if (InvokeRequired)
                Invoke(delegate
                {
                    VisualiseMode(mode);
                });
            else
                VisualiseMode(mode);
        }

        protected void VisualiseMode(int mode)
        {
            buttonSilent.Activated = false;
            buttonBalanced.Activated = false;
            buttonTurbo.Activated = false;
            buttonPerformance.Activated = false;
            buttonEcoAcer.Activated = false;

            // Acer modes: 0=Balanced, 1=Turbo, 2=Quiet, 3=Performance, 4=Eco
            switch (mode)
            {
                case 0: // Balanced
                    buttonBalanced.Activated = true;
                    break;
                case 1: // Turbo
                    buttonTurbo.Activated = true;
                    break;
                case 2: // Quiet (Silent)
                    buttonSilent.Activated = true;
                    break;
                case 3: // Performance
                    buttonPerformance.Activated = true;
                    break;
                case 4: // Eco
                    buttonEcoAcer.Activated = true;
                    break;
            }
        }


        public void SetModeLabel(string modeText)
        {
            if (InvokeRequired)
            {
                Invoke(delegate
                {
                    labelPerf.Text = modeText;
                    panelPerformance.AccessibleName = labelPerf.Text;
                });
            }
            else
            {
                labelPerf.Text = modeText;
                panelPerformance.AccessibleName = labelPerf.Text;
            }

        }

        /// <summary>
        /// Keeps the window on screen when it is taller than the working area.
        /// </summary>
        public void FitToScreen()
        {
            if (Top < 0)
            {
                labelTipScreen.Visible = false;
                Top = 5;
            }
        }

        public void ButtonEnabled(RButton but, bool enabled)
        {
            but.Enabled = enabled;
            but.BackColor = but.Enabled ? Color.FromArgb(255, but.BackColor) : Color.FromArgb(100, but.BackColor);
        }

    }


}
