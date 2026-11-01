# Test SetGamingLEDColor - try different UInt64 encodings for zone+RGB
# Run as admin

# First, let's try reading current LED color
$cls = [wmiclass]'root\wmi:AcerGamingFunction'

# Try GetGamingLEDColor with input 0
Write-Host "=== GetGamingLEDColor(0) ==="
try {
    $inst = (Get-WmiObject -Namespace 'root\wmi' -Class 'AcerGamingFunction')
    $inParams = $inst.GetMethodParameters('GetGamingLEDColor')
    $inParams['gmInput'] = [uint32]0
    $outParams = $inst.InvokeMethod('GetGamingLEDColor', $inParams, $null)
    $result = $outParams['gmOutput']
    Write-Host "Result: $result (0x$($result.ToString('X16')))"
} catch {
    Write-Host "Error: $($_.Exception.Message)"
}

# Try GetGamingLEDBehavior with input 0
Write-Host "`n=== GetGamingLEDBehavior(0) ==="
try {
    $inst = (Get-WmiObject -Namespace 'root\wmi' -Class 'AcerGamingFunction')
    $inParams = $inst.GetMethodParameters('GetGamingLEDBehavior')
    $inParams['gmInput'] = [uint32]0
    $outParams = $inst.InvokeMethod('GetGamingLEDBehavior', $inParams, $null)
    $result = $outParams['gmOutput']
    Write-Host "Result: $result (0x$($result.ToString('X16')))"
} catch {
    Write-Host "Error: $($_.Exception.Message)"
}

# Test SetGamingLEDColor with red (format: zone=1 | R=255 << 8)
Write-Host "`n=== SetGamingLEDColor zone1 RED (zone|R<<8|G<<16|B<<24) ==="
try {
    $inst = (Get-WmiObject -Namespace 'root\wmi' -Class 'AcerGamingFunction')
    $inParams = $inst.GetMethodParameters('SetGamingLEDColor')
    # Pack: zone=1 in byte0, R=255 in byte1
    $val = [uint64]([uint64]1 -bor ([uint64]255 -shl 8))
    $inParams['gmInput'] = $val
    $outParams = $inst.InvokeMethod('SetGamingLEDColor', $inParams, $null)
    Write-Host "SetGamingLEDColor(0x$($val.ToString('X16'))) returned: $($outParams['gmOutput'])"
} catch {
    Write-Host "Error: $($_.Exception.Message)"
}

# Test SetGamingLEDBehavior with mode=0 (static)
Write-Host "`n=== SetGamingLEDBehavior(0) ==="
try {
    $inst = (Get-WmiObject -Namespace 'root\wmi' -Class 'AcerGamingFunction')
    $inParams = $inst.GetMethodParameters('SetGamingLEDBehavior')
    $inParams['gmInput'] = [uint64]0
    $outParams = $inst.InvokeMethod('SetGamingLEDBehavior', $inParams, $null)
    Write-Host "SetGamingLEDBehavior(0) returned: $($outParams['gmOutput'])"
} catch {
    Write-Host "Error: $($_.Exception.Message)"
}

# Also read current state after changes
Write-Host "`n=== GetGamingLEDColor(0) after set ==="
try {
    $inst = (Get-WmiObject -Namespace 'root\wmi' -Class 'AcerGamingFunction')
    $inParams = $inst.GetMethodParameters('GetGamingLEDColor')
    $inParams['gmInput'] = [uint32]0
    $outParams = $inst.InvokeMethod('GetGamingLEDColor', $inParams, $null)
    $result = $outParams['gmOutput']
    Write-Host "Result: $result (0x$($result.ToString('X16')))"
} catch {
    Write-Host "Error: $($_.Exception.Message)"
}
