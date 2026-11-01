function Write-Log {
    param([string]$msg)
    $log = "$msg"
    Write-Host $log
    Add-Content -Path $logPath -Value $log
}

$logPath = Join-Path $PSScriptRoot "ps_test_output.txt"
"" | Set-Content $logPath

Write-Log "=========================================="
Write-Log "Acer WMI - Extended Exploration Tests"
Write-Log "=========================================="
Write-Log ""

try {
    $inst = Get-WmiObject -Namespace "ROOT\WMI" -Class "AcerGamingFunction"
    
    # ====================================
    # TEST 1: SetGamingFanTable exploration
    # ====================================
    Write-Log "=== TEST 1: SetGamingFanTable ==="
    Write-Log "  SetGamingFanTable takes UInt64 input"
    
    # Try various values
    $fanTableValues = @(
        0x0000000000000001, 0x0000000000000002, 0x0000000000000004,
        0x0000000000000010, 0x0000000000000100, 0x0000000000001000
    )
    foreach ($v in $fanTableValues) {
        try {
            $result = $inst.SetGamingFanTable([uint64]$v)
            Write-Log "  SetGamingFanTable(0x$('{0:X16}' -f $v)): result=$($result.gmOutput)"
        } catch {
            Write-Log "  SetGamingFanTable(0x$('{0:X16}' -f $v)): ERROR"
        }
        Start-Sleep -Milliseconds 300
    }
    
    # ====================================
    # TEST 2: AcerGenericMethod exploration
    # ====================================
    Write-Log ""
    Write-Log "=== TEST 2: AcerGenericMethod ==="
    try {
        $genInst = Get-WmiObject -Namespace "ROOT\WMI" -Class "AcerGenericMethod"
        Write-Log "  Instance found: $($genInst.Path)"
        
        # Test GetFunction for indices 0-30
        Write-Log "  GetFunction(0-30):"
        for ($i = 0; $i -le 30; $i++) {
            try {
                $result = $genInst.GetFunction([uint32]$i)
                $outStr = ($result | Out-String).Trim().Replace("`n"," ").Replace("`r","")
                Write-Log "    GetFunction($i): $outStr"
            } catch {
                Write-Log "    GetFunction($i): ERROR"
            }
        }
        
        # Test SetFunction(0x0C, 1) for battery
        Write-Log "  SetFunction(0x0C=12, 1):"
        try {
            $result = $genInst.SetFunction([uint32]0x0C, [uint64]1)
            Write-Log "    result: $($result | Out-String)"
        } catch {
            Write-Log "    ERROR"
        }
        
    } catch {
        Write-Log "  AcerGenericMethod ERROR: $($_.Exception.Message)"
    }
    
    # ====================================
    # TEST 3: AcerBiosConfigurationTool exploration
    # ====================================
    Write-Log ""
    Write-Log "=== TEST 3: AcerBiosConfigurationTool ==="
    try {
        $biosInst = Get-WmiObject -Namespace "ROOT\WMI" -Class "AcerBiosConfigurationTool"
        Write-Log "  Instance found: $($biosInst.Path)"
        
        # Enumerate properties
        Write-Log "  Properties:"
        foreach ($prop in $biosInst.Properties) {
            Write-Log "    $($prop.Name) = $($prop.Value)"
        }
        
        # Try to read BIOS options if method exists
        $cls = Get-CimClass -Namespace "ROOT/WMI" -ClassName "AcerBiosConfigurationTool"
        Write-Log "  Methods:"
        foreach ($m in $cls.CimClassMethods) {
            Write-Log "    Method: $($m.Name)"
            foreach ($p in $m.Parameters) {
                Write-Log "      Param: $($p.Name) [$($p.CimType)]"
            }
            # Try to invoke
            try {
                $inP = $m.Parameters
                $result = $biosInst.InvokeMethod($m.Name, $null, $null)
                Write-Log "    Result: $($result | Out-String)"
            } catch {
                Write-Log "    Invoke error: $($_.Exception.Message)"
            }
        }
    } catch {
        Write-Log "  AcerBiosConfigurationTool ERROR: $($_.Exception.Message)"
    }
    
    # ====================================
    # TEST 4: SetGamingLED exploration with byte arrays
    # ====================================
    Write-Log ""
    Write-Log "=== TEST 4: SetGamingLED with various byte arrays ==="
    
    # Test battery health bytes via SetGamingLED
    $testArrays = @(
        @{name="Battery enable health (1,1,1,0..0)"; data=@(0x01,0x01,0x01,0x00,0x00,0x00,0x00,0x00)},
        @{name="Battery disable health (1,1,0,0..0)"; data=@(0x01,0x01,0x00,0x00,0x00,0x00,0x00,0x00)},
        @{name="Battery query health (1,1,0..0)"; data=@(0x01,0x01,0x01,0x00,0x00,0x00,0x00)}
    )
    
    foreach ($test in $testArrays) {
        Write-Log "  Testing: $($test.name)"
        try {
            $byteArray = [byte[]]::new($test.data.Length)
            for ($i = 0; $i -lt $test.data.Length; $i++) {
                $byteArray[$i] = $test.data[$i]
            }
            # Convert to UInt8 array format
            # SetGamingLED takes UInt8 but the error says it can't cast byte to Array
            # Let's try both byte and byte[] 
            $result = $inst.SetGamingLED([byte[]]$byteArray)
            Write-Log "    SetGamingLED ret=$($result.gmOutput)"
        } catch {
            Write-Log "    SetGamingLED ERROR: $($_.Exception.Message)"
        }
        Start-Sleep -Milliseconds 300
    }
    
    # ====================================
    # TEST 5: GetGamingKBBacklight - check all output bytes
    # ====================================
    Write-Log ""
    Write-Log "=== TEST 5: GetGamingKBBacklight full output ==="
    try {
        $result = $inst.GetGamingKBBacklight([uint32]0)
        if ($result.gmOutput -is [byte[]]) {
            $bytes = $result.gmOutput
            Write-Log "  Output bytes ($($bytes.Length) total):"
            for ($i = 0; $i -lt $bytes.Length; $i++) {
                Write-Log "    byte[$i] = 0x$('{0:X2}' -f $bytes[$i]) ($($bytes[$i]))"
            }
        } else {
            Write-Log "  Output type: $($result.gmOutput.GetType())"
            Write-Log "  Value: $($result.gmOutput)"
        }
    } catch {
        Write-Log "  ERROR: $($_.Exception.Message)"
    }
    
    # ====================================
    # TEST 6: Broad SetGamingFanBehavior scan (0-1000)
    # ====================================
    Write-Log ""
    Write-Log "=== TEST 6: SetGamingFanBehavior 0-1024 (step 16) ==="
    for ($i = 0; $i -le 1024; $i += 16) {
        try {
            $result = $inst.SetGamingFanBehavior([uint64]$i)
            if ($result.gmOutput -eq 0) {
                Write-Log "  SetGamingFanBehavior(0x$('{0:X}' -f $i)): ret=0 (OK)"
            }
        } catch {}
        Start-Sleep -Milliseconds 50
    }
    
    # ====================================
    # TEST 7: SetGamingFanBehavior - test known Linux fan modes
    # ====================================
    Write-Log ""
    Write-Log "=== TEST 7: Known Linux fan modes ==="
    $knownModes = @(
        @{val=0x410009; name="Auto"},
        @{val=0x820009; name="Max"},
        @{val=0xC30009; name="Custom Mixed"},
        @{val=0x400008; name="Custom CPU step1"},
        @{val=0x30001; name="Custom CPU step2"},
        @{val=0x10001; name="Custom GPU step1"},
        @{val=0xC00008; name="Custom GPU step2"},
        @{val=0x410001; name="Auto variant"},
        @{val=0x820001; name="Max variant"},
        @{val=0xC30001; name="Custom variant"},
        @{val=0x0001; name="Mode 1"},
        @{val=0x0004; name="Mode 4"},
        @{val=0x0008; name="Mode 8"},
        @{val=0x0009; name="Mode 9"},
        @{val=0x010009; name="Mode 0x10009"},
        @{val=0x020009; name="Mode 0x20009"},
        @{val=0x030009; name="Mode 0x30009"},
        @{val=0x040009; name="Mode 0x40009"},
        @{val=0x050009; name="Mode 0x50009"},
        @{val=0x060009; name="Mode 0x60009"},
        @{val=0x070009; name="Mode 0x70009"},
        @{val=0x080009; name="Mode 0x80009"},
        @{val=0x090009; name="Mode 0x90009"},
        @{val=0x0A0009; name="Mode 0xA0009"},
        @{val=0x0B0009; name="Mode 0xB0009"},
        @{val=0x0C0009; name="Mode 0xC0009"},
        @{val=0x0D0009; name="Mode 0xD0009"},
        @{val=0x0E0009; name="Mode 0xE0009"},
        @{val=0x0F0009; name="Mode 0xF0009"}
    )
    foreach ($mode in $knownModes) {
        try {
            $result = $inst.SetGamingFanBehavior([uint64]$mode.val)
            Write-Log "  $($mode.name) (0x$('{0:X}' -f $mode.val)): ret=$($result.gmOutput)"
        } catch {
            Write-Log "  $($mode.name) (0x$('{0:X}' -f $mode.val)): ERROR"
        }
        Start-Sleep -Milliseconds 100
    }
    
    # ====================================
    # TEST 8: SetGamingFanBehavior - extended patterns
    # ====================================
    Write-Log ""
    Write-Log "=== TEST 8: SetGamingFanBehavior masked patterns ==="
    $patterns = @()
    # Try all 0xNN0009 patterns
    for ($n = 0x00; $n -le 0xFF; $n++) {
        $patterns += 0x100 * $n + 0x09
    }
    foreach ($p in $patterns) {
        try {
            $result = $inst.SetGamingFanBehavior([uint64]$p)
            if ($result.gmOutput -eq 0) {
                Write-Log "  SetGamingFanBehavior(0x$('{0:X}' -f $p)): ret=0 (OK)"
            }
        } catch {}
        Start-Sleep -Milliseconds 30
    }
    
    # Restore Auto mode
    $inst.SetGamingFanBehavior([uint64]0x410009)
    Write-Log ""
    Write-Log "Restored to Auto fan mode"
    
} catch {
    Write-Log "Global ERROR: $($_.Exception.Message)"
}

Write-Log ""
Write-Log "=========================================="
Write-Log "ALL EXTENDED TESTS COMPLETE"
Write-Log "=========================================="
