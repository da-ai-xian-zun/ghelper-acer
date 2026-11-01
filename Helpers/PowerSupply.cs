using System.Runtime.InteropServices;

namespace GHelper.Helpers
{
    /// <summary>
    /// Reads Windows.System.Power.PowerManager.PowerSupplyStatus through raw WinRT activation,
    /// so the app doesn't need the Windows SDK projection package.
    /// </summary>
    public static class PowerSupply
    {
        public const int NotPresent = 0;
        public const int Inadequate = 1;
        public const int Adequate = 2;

        const string PowerManagerClass = "Windows.System.Power.PowerManager";

        // IPowerManagerStatics, from the Windows SDK projection metadata
        static readonly Guid IID_IPowerManagerStatics = new("1394825D-62CE-4364-98D5-AA28C7FBD15B");

        // IUnknown (3) and IInspectable (3), then EnergySaverStatus and BatteryStatus (getter, add and remove each)
        const int GetPowerSupplyStatusSlot = 12;

        [DllImport("combase.dll", CharSet = CharSet.Unicode, ExactSpelling = true)]
        static extern int WindowsCreateString(string sourceString, int length, out IntPtr hstring);

        [DllImport("combase.dll", ExactSpelling = true)]
        static extern int WindowsDeleteString(IntPtr hstring);

        [DllImport("combase.dll", ExactSpelling = true)]
        static extern int RoGetActivationFactory(IntPtr activatableClassId, ref Guid iid, out IntPtr factory);

        /// <summary>
        /// Returns NotPresent, Inadequate or Adequate, or -1 when the status can't be read.
        /// </summary>
        public static unsafe int GetStatus()
        {
            IntPtr className = IntPtr.Zero;
            IntPtr factory = IntPtr.Zero;

            try
            {
                int hr = WindowsCreateString(PowerManagerClass, PowerManagerClass.Length, out className);
                if (hr >= 0)
                {
                    Guid iid = IID_IPowerManagerStatics;
                    hr = RoGetActivationFactory(className, ref iid, out factory);
                }

                if (hr >= 0 && factory != IntPtr.Zero)
                {
                    IntPtr* vtable = *(IntPtr**)factory;
                    var getPowerSupplyStatus = (delegate* unmanaged[Stdcall]<IntPtr, int*, int>)vtable[GetPowerSupplyStatusSlot];

                    int status;
                    hr = getPowerSupplyStatus(factory, &status);
                    if (hr >= 0) return status;
                }

            }
            catch { }
            finally
            {
                if (factory != IntPtr.Zero) Marshal.Release(factory);
                if (className != IntPtr.Zero) WindowsDeleteString(className);
            }

            return -1;
        }
    }
}
