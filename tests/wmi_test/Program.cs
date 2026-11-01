using System.Management;

namespace WmiTest;

class Program
{
    static ManagementScope? _scope;
    static ManagementObject? _instance;

    static int Main(string[] args)
    {
        Console.WriteLine("==========================================");
        Console.WriteLine("Acer WMI - Comprehensive Fan & Battery Test");
        Console.WriteLine("==========================================");
        Console.WriteLine($"Running as admin: {IsAdministrator()}");
        Console.WriteLine();

        // Connect
        _scope = new ManagementScope(@"\\.\root\wmi");
        try
        {
            _scope.Connect();
            Console.WriteLine($"  Connected: {_scope.IsConnected}");
        }
        catch (Exception ex)
        {
            Console.WriteLine($"  ERROR: {ex.Message}");
            return 1;
        }

        // Get instance
        using var gamingClass = new ManagementClass(_scope, new ManagementPath("AcerGamingFunction"), null);
        var instances = gamingClass.GetInstances().Cast<ManagementObject>().ToArray();
        if (instances.Length == 0) { Console.WriteLine("No instances!"); return 1; }
        _instance = instances[0];
        Console.WriteLine($"  Instance: {_instance.Path}");
        Console.WriteLine();

        // Save current profile
        uint originalProfile = GetCurrentProfile();
        Console.WriteLine($"  Original profile: {originalProfile}");
        Console.WriteLine();

        // ================================================
        // FAN TESTS
        // ================================================
        Console.WriteLine("==========================================");
        Console.WriteLine("FAN TESTS");
        Console.WriteLine("==========================================");

        // TEST 1: SetGamingFanBehavior 0-20
        Console.WriteLine("\n=== TEST 1: SetGamingFanBehavior 0-15 ===");
        for (ulong i = 0; i <= 15; i++)
            TestSetFanBehavior(i, $"raw {i}");

        // TEST 2: SetGamingFanBehavior special values from Linux driver
        Console.WriteLine("\n=== TEST 2: SetGamingFanBehavior special values ===");
        TestSetFanBehavior(0x410009, "Auto (0x410009)");
        TestSetFanBehavior(0x820009, "Max (0x820009)");
        TestSetFanBehavior(0x10001,  "Custom GPU step1 (0x10001)");
        TestSetFanBehavior(0xC00008, "Custom GPU step2 (0xC00008)");
        TestSetFanBehavior(0x400008, "Custom CPU step1 (0x400008)");
        TestSetFanBehavior(0x30001,  "Custom CPU step2 (0x30001)");
        TestSetFanBehavior(0xC30009, "Custom Mixed (0xC30009)");

        // TEST 3: SetGamingFanBehavior larger hex values
        Console.WriteLine("\n=== TEST 3: SetGamingFanBehavior extended values ===");
        ulong[] extendedBehaviors = { 0x10, 0x20, 0x30, 0x40, 0x50, 0x60, 0x70, 0x80, 0x90, 0xA0, 0x100, 0x200, 0x300, 0x1000, 0x10000 };
        foreach (ulong v in extendedBehaviors)
            TestSetFanBehavior(v, $"0x{v:X}");

        // TEST 4: SetGamingFanSpeed with percentage values (CPU)
        Console.WriteLine("\n=== TEST 4: SetGamingFanSpeed CPU percentage ===");
        Console.WriteLine("  Formula: ((pct * 25600) / 100) & 0xFF00 + fan_index(1=CPU)");
        for (int pct = 0; pct <= 100; pct += 10)
        {
            ulong val = (((ulong)pct * 25600) / 100) & 0xFF00;
            ulong withIndex = val + 1;  // CPU index = 1
            TestSetFanSpeed(withIndex, $"CPU {pct}% -> 0x{withIndex:X}");
        }

        // TEST 5: SetGamingFanSpeed with percentage values (GPU)
        Console.WriteLine("\n=== TEST 5: SetGamingFanSpeed GPU percentage ===");
        Console.WriteLine("  Formula: ((pct * 25600) / 100) & 0xFF00 + fan_index(4=GPU)");
        for (int pct = 0; pct <= 100; pct += 10)
        {
            ulong val = (((ulong)pct * 25600) / 100) & 0xFF00;
            ulong withIndex = val + 4;  // GPU index = 4
            TestSetFanSpeed(withIndex, $"GPU {pct}% -> 0x{withIndex:X}");
        }

        // TEST 6: Custom fan sequence (Mixed mode)
        Console.WriteLine("\n=== TEST 6: Custom mixed fan mode (CPU=50%, GPU=50%) ===");
        // Step 1: Set behavior to custom mixed mode
        var r1 = CallMethodU64("SetGamingFanBehavior", 0xC30009);
        Console.WriteLine($"  SetFanBehavior(0xC30009) = {r1}");
        Thread.Sleep(200);
        // Step 2: Set CPU fan speed
        ulong cpu50 = (((50ul * 25600) / 100) & 0xFF00) + 1;
        var r2 = CallMethodU64("SetGamingFanSpeed", cpu50);
        Console.WriteLine($"  SetFanSpeed(CPU 50% = 0x{cpu50:X}) = {r2}");
        Thread.Sleep(200);
        // Step 3: Set GPU fan speed
        ulong gpu50 = (((50ul * 25600) / 100) & 0xFF00) + 4;
        var r3 = CallMethodU64("SetGamingFanSpeed", gpu50);
        Console.WriteLine($"  SetFanSpeed(GPU 50% = 0x{gpu50:X}) = {r3}");
        Thread.Sleep(200);

        // TEST 7: Custom fan sequence (CPU only)
        Console.WriteLine("\n=== TEST 7: Custom CPU-only fan mode (CPU=75%) ===");
        CallMethodU64("SetGamingFanBehavior", 0x400008);
        Thread.Sleep(200);
        CallMethodU64("SetGamingFanBehavior", 0x30001);
        Thread.Sleep(200);
        ulong cpu75 = (((75ul * 25600) / 100) & 0xFF00) + 1;
        Console.WriteLine($"  SetFanSpeed(CPU 75% = 0x{cpu75:X}) = {CallMethodU64("SetGamingFanSpeed", cpu75)}");
        Thread.Sleep(200);

        // TEST 8: Custom fan sequence (GPU only)
        Console.WriteLine("\n=== TEST 8: Custom GPU-only fan mode (GPU=75%) ===");
        CallMethodU64("SetGamingFanBehavior", 0x10001);
        Thread.Sleep(200);
        CallMethodU64("SetGamingFanBehavior", 0xC00008);
        Thread.Sleep(200);
        ulong gpu75 = (((75ul * 25600) / 100) & 0xFF00) + 4;
        Console.WriteLine($"  SetFanSpeed(GPU 75% = 0x{gpu75:X}) = {CallMethodU64("SetGamingFanSpeed", gpu75)}");
        Thread.Sleep(200);

        // Restore fan to auto
        Console.WriteLine("\n--- Restoring fan to Auto ---");
        CallMethodU64("SetGamingFanBehavior", 0x410009);
        Thread.Sleep(500);

        // TEST 9: GetGamingFanBehavior readings
        Console.WriteLine("\n=== TEST 9: GetGamingFanBehavior ===");
        for (uint i = 0; i <= 10; i++)
            TestGetFanBehavior(i);

        // ================================================
        // MISC SETTING TESTS
        // ================================================
        Console.WriteLine("\n==========================================");
        Console.WriteLine("MISC SETTING TESTS");
        Console.WriteLine("==========================================");

        // TEST 10: GetGamingMiscSetting scan
        Console.WriteLine("\n=== TEST 10: GetGamingMiscSetting 0-30 ===");
        for (uint i = 0; i <= 30; i++)
            TestGetMiscSetting(i);

        // TEST 11: Battery-related MiscSetting writes (index 0x0C)
        Console.WriteLine("\n=== TEST 11: SetGamingMiscSetting battery attempts ===");
        // Packed format: (index & 0xFF) | ((value & 0xFF) << 8)
        // Index 0x0C = BatteryChargeLimit
        TestSetMiscDirect((0x0C & 0xFF) | ((ulong)80 << 8), "idx=0x0C val=80");
        TestSetMiscDirect((0x0C & 0xFF) | ((ulong)60 << 8), "idx=0x0C val=60");
        TestSetMiscDirect((0x0C & 0xFF) | ((ulong)100 << 8), "idx=0x0C val=100");
        TestSetMiscDirect((0x0C & 0xFF) | ((ulong)0 << 8), "idx=0x0C val=0 (off)");
        TestSetMiscDirect((0x0C & 0xFF) | ((ulong)1 << 8), "idx=0x0C val=1");

        // TEST 12: Try other battery-related indices
        Console.WriteLine("\n=== TEST 12: Write various indices ===");
        for (uint idx = 0; idx <= 20; idx++)
        {
            ulong writeVal = (idx & 0xFF) | ((ulong)80 << 8);
            TestSetMiscDirect(writeVal, $"idx=0x{idx:X} val=80");
        }

        // ================================================
        // Battery Health Control via WMID_GUID5
        // ================================================
        Console.WriteLine("\n==========================================");
        Console.WriteLine("BATTERY HEALTH CONTROL TESTS (WMID_GUID5)");
        Console.WriteLine("==========================================");
        Console.WriteLine("  WMID_GUID5 = 79772EC5-04B1-4bfd-843C-61E7F77B6CC9");
        Console.WriteLine("  Method 20 = GetBatteryHealthControlStatus");
        Console.WriteLine("  Method 21 = SetBatteryHealthControl");
        Console.WriteLine();
        
        // Try WMID_GUID5 via WMI
        TestBatteryHealthGet();
        TestBatteryHealthSet(1); // Enable health mode (80% limit)
        Thread.Sleep(500);
        TestBatteryHealthGet();
        TestBatteryHealthSet(0); // Disable health mode
        Thread.Sleep(500);
        TestBatteryHealthGet();

        // Restore original profile
        Console.WriteLine($"\n=== Restoring to original profile ({originalProfile}) ===");
        RestoreProfile(originalProfile);

        Console.WriteLine("\n==========================================");
        Console.WriteLine("ALL TESTS COMPLETE");
        Console.WriteLine("==========================================");
        return 0;
    }

    // ============================================================
    // Test Helpers
    // ============================================================

    static void TestSetFanBehavior(ulong value, string label)
    {
        Console.Write($"  SetFanBehavior({label}): ");
        try
        {
            uint ret = CallMethodU64("SetGamingFanBehavior", value);
            Console.WriteLine($"ret={ret}{(ret == 0 ? "(OK)" : "(FAIL)")}");
        }
        catch (Exception ex) { Console.WriteLine($"EXCEPTION: {ex.Message}"); }
    }

    static void TestSetFanSpeed(ulong value, string label)
    {
        Console.Write($"  SetFanSpeed({label}): ");
        try
        {
            uint ret = CallMethodU64("SetGamingFanSpeed", value);
            Console.WriteLine($"ret={ret}{(ret == 0 ? "(OK)" : "(FAIL)")}");
        }
        catch (Exception ex) { Console.WriteLine($"EXCEPTION: {ex.Message}"); }
    }

    static void TestGetFanBehavior(uint input)
    {
        Console.Write($"  GetFanBehavior({input}): ");
        try
        {
            var inP = _instance!.GetMethodParameters("GetGamingFanBehavior");
            inP["gmInput"] = input;
            var outP = _instance.InvokeMethod("GetGamingFanBehavior", inP, null);
            if (outP != null)
            {
                ulong val = Convert.ToUInt64(outP["gmOutput"]);
                Console.WriteLine($"0x{val:X}");
            }
            else Console.WriteLine("null");
        }
        catch (Exception ex) { Console.WriteLine($"EXCEPTION: {ex.Message}"); }
    }

    static void TestGetMiscSetting(uint index)
    {
        Console.Write($"  GetMiscSetting({index}): ");
        try
        {
            var inP = _instance!.GetMethodParameters("GetGamingMiscSetting");
            inP["gmInput"] = index;
            var outP = _instance.InvokeMethod("GetGamingMiscSetting", inP, null);
            if (outP != null)
            {
                ulong val = Convert.ToUInt64(outP["gmOutput"]);
                Console.WriteLine($"0x{val:X} (status=0x{val & 0xFF}, value={(val >> 8) & 0xFF})");
            }
            else Console.WriteLine("null");
        }
        catch (Exception ex) { Console.WriteLine($"EXCEPTION: {ex.Message}"); }
    }

    static void TestSetMiscDirect(ulong value, string label)
    {
        Console.Write($"  SetMisc({label} 0x{value:X}): ");
        try
        {
            uint ret = CallMethodU64("SetGamingMiscSetting", value);
            Console.Write($"ret={ret}{(ret == 0 ? "(OK)" : "(FAIL)")}");
            
            // Read back
            uint idx = (uint)(value & 0xFF);
            var inP = _instance!.GetMethodParameters("GetGamingMiscSetting");
            inP["gmInput"] = idx;
            var outP = _instance.InvokeMethod("GetGamingMiscSetting", inP, null);
            if (outP != null)
            {
                ulong rb = Convert.ToUInt64(outP["gmOutput"]);
                Console.WriteLine($" readback=0x{rb:X}");
            }
            else Console.WriteLine();
        }
        catch (Exception ex) { Console.WriteLine($"EXCEPTION: {ex.Message}"); }
    }

    static void TestBatteryHealthGet()
    {
        Console.Write("  GetBatteryHealthStatus: ");
        try
        {
            // WMID_GUID5 method 20 - GetBatteryHealthControlStatus
            // Input: 8 bytes: uBatteryNo(1), uFunctionQuery(1), reserved(2)
            var inParams = _instance!.GetMethodParameters("GetGamingSysInfo");
            // Use WMI directly with the GUID
            var wmiClass = new ManagementClass(_scope, new ManagementPath("AcerGamingFunction"), null);
            
            // Try a different approach - use wmi_evaluate_method equivalent
            // The battery control uses WMID_GUID5 with byte array, not AcerGamingFunction methods
            // We need to use System.Management to call this via WMI
            
            // For now, try via wmi_test approach:
            byte[] input = new byte[8];
            input[0] = 0x01; // uBatteryNo = 1
            input[1] = 0x01; // uFunctionQuery = 1 (query health status)
            input[2] = 0x00; // reserved
            input[3] = 0x00; // reserved
            
            Console.WriteLine(" (requires separate WMI invocation via WMID_GUID5)");
        }
        catch (Exception ex) { Console.WriteLine($"EXCEPTION: {ex.Message}"); }
    }

    static void TestBatteryHealthSet(byte enable)
    {
        Console.Write($"  SetBatteryHealth({enable}): ");
        try
        {
            Console.WriteLine("(requires WMI invocation via WMID_GUID5)");
        }
        catch (Exception ex) { Console.WriteLine($"EXCEPTION: {ex.Message}"); }
    }

    // ============================================================
    // Core Method Call
    // ============================================================

    static uint CallMethodU64(string methodName, ulong input)
    {
        if (_instance == null) return 0xFF;
        var inP = _instance.GetMethodParameters(methodName);
        inP["gmInput"] = input;
        var outP = _instance.InvokeMethod(methodName, inP, null);
        return outP != null ? Convert.ToUInt32(outP["gmOutput"]) : 0xFFFF;
    }

    static uint GetCurrentProfile()
    {
        if (_instance == null) return 0xFF;
        var inP = _instance.GetMethodParameters("GetGamingProfile");
        inP["gmInput"] = 0u;
        var outP = _instance.InvokeMethod("GetGamingProfile", inP, null);
        if (outP != null)
            return Convert.ToUInt32(outP["gmOutput"]);
        return 0xFF;
    }

    static void RestoreProfile(uint profile)
    {
        try
        {
            CallMethodU64("SetGamingProfile", profile);
            uint cur = GetCurrentProfile();
            Console.WriteLine($"  Restored to {profile}, verify={cur}");
        }
        catch (Exception ex) { Console.WriteLine($"  Restore ERROR: {ex.Message}"); }
    }

    static bool IsAdministrator()
    {
        using var identity = System.Security.Principal.WindowsIdentity.GetCurrent();
        var principal = new System.Security.Principal.WindowsPrincipal(identity);
        return principal.IsInRole(System.Security.Principal.WindowsBuiltInRole.Administrator);
    }
}
