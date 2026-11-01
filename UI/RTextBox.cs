using System.Runtime.InteropServices;

namespace GHelper.UI
{
    public class RTextBox : TextBox
    {
        [DllImport("uxtheme.dll", ExactSpelling = true, CharSet = CharSet.Unicode)]
        private static extern int SetWindowTheme(IntPtr hWnd, string pszSubAppName, string? pszSubIdList);

        public RTextBox()
        {
            BorderStyle = BorderStyle.FixedSingle;
        }

        public void ApplyTheme(bool dark)
        {
            BackColor = dark ? RForm.buttonMain : SystemColors.Window;
            ForeColor = dark ? RForm.foreMain : SystemColors.WindowText;
            SetWindowTheme(Handle, dark ? "DarkMode_Explorer" : "Explorer", null);
        }
    }
}
