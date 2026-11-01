# Check what Acer WMI classes are available and their methods
Write-Host "=== Check AcerGamingFunction methods ==="
$cls = Get-CimClass -Namespace "ROOT/WMI" -ClassName "AcerGamingFunction"
Write-Host "Class: $($cls.CimClassName)"
foreach ($m in $cls.CimClassMethods) {
    Write-Host "  Method: $($m.Name)"
    foreach ($p in $m.Parameters) {
        Write-Host "    Param: $($p.Name) [$($p.CimType)] qualifiers:"
    }
}

Write-Host ""
Write-Host "=== Test SetGamingFanBehavior via CIM method ==="
$inst = Get-CimInstance -Namespace "ROOT/WMI" -ClassName "AcerGamingFunction"

# Try SetGamingFanBehavior with special values
$testVals = @(
    @{Name="Auto (0x410009)"; Value=[UInt64]0x410009},
    @{Name="Max (0x820009)"; Value=[UInt64]0x820009},
    @{Name="Custom (0xC30009)"; Value=[UInt64]0xC30009},
    @{Name="Value 1"; Value=[UInt64]1},
    @{Name="Value 2"; Value=[UInt64]2},
    @{Name="Value 0x10001"; Value=[UInt64]0x10001},
    @{Name="Value 0x400008"; Value=[UInt64]0x400008}
)

foreach ($tv in $testVals) {
    try {
        $result = Invoke-CimMethod -InputObject $inst -MethodName "SetGamingFanBehavior" -Arguments @{gmInput = $tv.Value}
        $hex = [System.Convert]::ToString($result.gmOutput, 16)
        Write-Host "$($tv.Name): result=$($result.gmOutput) (hex: $hex)"
    } catch {
        Write-Host "$($tv.Name): ERROR - $($_.Exception.Message)"
    }
    Start-Sleep -Milliseconds 300
}

Write-Host ""
Write-Host "=== Test SetGamingFanSpeed via CIM method ==="
# Try percentage values
$pctValues = @(0, 25, 50, 75, 100)
foreach ($pct in $pctValues) {
    $cpuVal = [uint64]((($pct * 25600) / 100) -band 0xFF00)
    $cpuWithIndex = $cpuVal + 1  # CPU fan index = 1
    $hexVal = $cpuWithIndex.ToString('X')
    try {
        $result = Invoke-CimMethod -InputObject $inst -MethodName "SetGamingFanSpeed" -Arguments @{gmInput = $cpuWithIndex}
        Write-Host "CPU fan ${pct}%: value=0x${hexVal} result=$($result.gmOutput)"
    } catch {
        Write-Host "CPU fan ${pct}%: value=0x${hexVal} ERROR - $($_.Exception.Message)"
    }
    Start-Sleep -Milliseconds 200
}

Write-Host ""
Write-Host "=== Test SetGamingFanBehavior 0-15 ==="
for ($i = 0; $i -le 15; $i++) {
    try {
        $result = Invoke-CimMethod -InputObject $inst -MethodName "SetGamingFanBehavior" -Arguments @{gmInput = [UInt64]$i}
        $hex = [System.Convert]::ToString($result.gmOutput, 16)
        Write-Host "SetFanBehavior $i : result=$($result.gmOutput) (hex: $hex)"
    } catch {
        Write-Host "SetFanBehavior $i : ERROR - $($_.Exception.Message)"
    }
    Start-Sleep -Milliseconds 200
}

Write-Host ""
Write-Host "=== Test SetGamingFanSpeed special values ==="
$speedVals = @(
    @{Name="0x320001 (50%)"; Value=[UInt64]0x320001},
    @{Name="0x640001 (100%)"; Value=[UInt64]0x640001},
    @{Name="0x4B0001 (75%)"; Value=[UInt64]0x4B0001},
    @{Name="0x0001 (0%)"; Value=[UInt64]0x0001}
)
foreach ($sv in $speedVals) {
    try {
        $result = Invoke-CimMethod -InputObject $inst -MethodName "SetGamingFanSpeed" -Arguments @{gmInput = $sv.Value}
        Write-Host "$($sv.Name): result=$($result.gmOutput)"
    } catch {
        Write-Host "$($sv.Name): ERROR"
    }
    Start-Sleep -Milliseconds 200
}
