$logFile = Join-Path $PSScriptRoot "wmi_test\wmi_test_output.txt"

function Log($msg) {
    Add-Content -Path $logFile -Value $msg
    Write-Host $msg
}

Log "=== WMI Test Started ==="

try {
    $cls = Get-CimClass -Namespace "ROOT/WMI" -ClassName "AcerGamingFunction"
    Log "AcerGamingFunction methods:"
    foreach ($m in $cls.CimClassMethods) {
        Log "  $($m.Name)"
    }
    
    $inst = Get-CimInstance -Namespace "ROOT/WMI" -ClassName "AcerGamingFunction"
    Log "Got instance: $($inst.GetType().Name)"
    
    # Test 1: SetGamingFanBehavior 0-15
    Log ""
    Log "=== Test 1: SetGamingFanBehavior 0-15 ==="
    for ($i = 0; $i -le 15; $i++) {
        try {
            $result = Invoke-CimMethod -InputObject $inst -MethodName "SetGamingFanBehavior" -Arguments @{gmInput = [UInt64]$i}
            $hex = [System.Convert]::ToString($result.gmOutput, 16)
            Log "SetFanBehavior $i : result=$($result.gmOutput) (hex: 0x$hex)"
        } catch {
            Log "SetFanBehavior $i : ERROR - $($_.Exception.Message)"
        }
        Start-Sleep -Milliseconds 200
    }
    
    # Test 2: SetGamingFanBehavior special values
    Log ""
    Log "=== Test 2: Special behavior values ==="
    $specialBehavior = @(
        @{Name="Auto (0x410009)"; Value=[UInt64]0x410009},
        @{Name="Max (0x820009)"; Value=[UInt64]0x820009},
        @{Name="Custom Mixed (0xC30009)"; Value=[UInt64]0xC30009},
        @{Name="Custom CPU (0x400008)"; Value=[UInt64]0x400008},
        @{Name="Custom step2 (0x30001)"; Value=[UInt64]0x30001},
        @{Name="Custom step2 GPU (0xC00008)"; Value=[UInt64]0xC00008},
        @{Name="Value 0x10001"; Value=[UInt64]0x10001}
    )
    foreach ($sv in $specialBehavior) {
        try {
            $result = Invoke-CimMethod -InputObject $inst -MethodName "SetGamingFanBehavior" -Arguments @{gmInput = $sv.Value}
            $hex = [System.Convert]::ToString($result.gmOutput, 16)
            Log "$($sv.Name): result=$($result.gmOutput) (hex: 0x$hex)"
        } catch {
            Log "$($sv.Name): ERROR - $($_.Exception.Message)"
        }
        Start-Sleep -Milliseconds 300
    }
    
    # Test 3: SetGamingFanSpeed percentage values
    Log ""
    Log "=== Test 3: Fan Speed percentage values ==="
    for ($pct = 0; $pct -le 100; $pct += 10) {
        $cpuVal = [uint64]((($pct * 25600) / 100) -band 0xFF00)
        $cpuWithIndex = $cpuVal + 1  # CPU fan index = 1
        try {
            $result = Invoke-CimMethod -InputObject $inst -MethodName "SetGamingFanSpeed" -Arguments @{gmInput = $cpuWithIndex}
            Log "CPU fan ${pct}%: value=0x$($cpuWithIndex.ToString('X')) result=$($result.gmOutput)"
        } catch {
            Log "CPU fan ${pct}%: value=0x$($cpuWithIndex.ToString('X')) ERROR"
        }
        Start-Sleep -Milliseconds 200
    }
    
    # Test 4: GPU fan percentage values
    Log ""
    Log "=== Test 4: GPU Fan Speed percentage values ==="
    for ($pct = 0; $pct -le 100; $pct += 10) {
        $gpuVal = [uint64]((($pct * 25600) / 100) -band 0xFF00)
        $gpuWithIndex = $gpuVal + 4  # GPU fan index = 4
        try {
            $result = Invoke-CimMethod -InputObject $inst -MethodName "SetGamingFanSpeed" -Arguments @{gmInput = $gpuWithIndex}
            Log "GPU fan ${pct}%: value=0x$($gpuWithIndex.ToString('X')) result=$($result.gmOutput)"
        } catch {
            Log "GPU fan ${pct}%: value=0x$($gpuWithIndex.ToString('X')) ERROR"
        }
        Start-Sleep -Milliseconds 200
    }
    
    # Test 5: Full custom fan sequence (mixed)
    Log ""
    Log "=== Test 5: Full custom fan sequence (50% CPU, 50% GPU) ==="
    try {
        $r1 = Invoke-CimMethod -InputObject $inst -MethodName "SetGamingFanBehavior" -Arguments @{gmInput = [UInt64]0xC30009}
        Log "SetFanBehavior 0xC30009: result=$($r1.gmOutput)"
        Start-Sleep -Milliseconds 200
    } catch { Log "SetFanBehavior 0xC30009: ERROR" }
    try {
        $cpu50 = [uint64](((50 * 25600) / 100) -band 0xFF00) + 1
        $r2 = Invoke-CimMethod -InputObject $inst -MethodName "SetGamingFanSpeed" -Arguments @{gmInput = $cpu50}
        Log "SetFanSpeed CPU 50%: result=$($r2.gmOutput)"
        Start-Sleep -Milliseconds 200
    } catch { Log "SetFanSpeed CPU 50%: ERROR" }
    try {
        $gpu50 = [uint64](((50 * 25600) / 100) -band 0xFF00) + 4
        $r3 = Invoke-CimMethod -InputObject $inst -MethodName "SetGamingFanSpeed" -Arguments @{gmInput = $gpu50}
        Log "SetFanSpeed GPU 50%: result=$($r3.gmOutput)"
        Start-Sleep -Milliseconds 200
    } catch { Log "SetFanSpeed GPU 50%: ERROR" }
    
    # Test 6: MiscSetting scan
    Log ""
    Log "=== Test 6: GetGamingMiscSetting 0-20 ==="
    for ($i = 0; $i -le 20; $i++) {
        try {
            $result = Invoke-CimMethod -InputObject $inst -MethodName "GetGamingMiscSetting" -Arguments @{gmInput = [UInt32]$i}
            $hex = [System.Convert]::ToString($result.gmOutput, 16)
            Log "GetMiscSetting $i : result=$($result.gmOutput) (hex: 0x$hex)"
        } catch {
            Log "GetMiscSetting $i : ERROR"
        }
    }
    
    # Test 7: MiscSetting battery attempts (set)
    Log ""
    Log "=== Test 7: SetGamingMiscSetting battery attempts ==="
    # Try writing battery charge limit via MiscSetting
    $batteryAttempts = @(
        @{Name="idx=0x0C val=80"; Value=[UInt64]0x500C},  # (0x0C & 0xFF) | (80 << 8)
        @{Name="idx=0x0C val=1"; Value=[UInt64]0x010C},
        @{Name="idx=0x0B val=0 (Balanced)"; Value=[UInt64]0x000B}
    )
    foreach ($ba in $batteryAttempts) {
        try {
            $result = Invoke-CimMethod -InputObject $inst -MethodName "SetGamingMiscSetting" -Arguments @{gmInput = $ba.Value}
            $hex = [System.Convert]::ToString($result.gmOutput, 16)
            Log "$($ba.Name): input=0x$($ba.Value.ToString('X')) result=$($result.gmOutput) (hex: 0x$hex)"
        } catch {
            Log "$($ba.Name): ERROR"
        }
        Start-Sleep -Milliseconds 200
    }
    
    # Test 8: GetGamingFanBehavior
    Log ""
    Log "=== Test 8: GetGamingFanBehavior 0-10 ==="
    for ($i = 0; $i -le 10; $i++) {
        try {
            $result = Invoke-CimMethod -InputObject $inst -MethodName "GetGamingFanBehavior" -Arguments @{gmInput = [UInt32]$i}
            $hex = [System.Convert]::ToString($result.gmOutput, 16)
            Log "GetFanBehavior $i : result=$($result.gmOutput) (hex: 0x$hex)"
        } catch {
            Log "GetFanBehavior $i : ERROR"
        }
    }
    
    Log ""
    Log "=== ALL TESTS COMPLETED ==="
    
} catch {
    Log "GLOBAL ERROR: $($_.Exception.Message)"
    Log $_.Exception.ToString()
}
