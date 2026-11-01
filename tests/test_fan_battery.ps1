Write-Host "=== Test 1: SetGamingFanBehavior 0-30 ==="
$inst = Get-WmiObject -Namespace "ROOT\WMI" -Class "AcerGamingFunction"

for ($i = 0; $i -le 30; $i++) {
    try {
        $result = $inst.SetGamingFanBehavior([uint64]$i)
        $hex = [System.Convert]::ToString($result.gmOutput, 16)
        Write-Host "SetFanBehavior $i : result=$($result.gmOutput) (hex: $hex)"
    } catch {
        Write-Host "SetFanBehavior $i : ERROR"
    }
    Start-Sleep -Milliseconds 200
}

Write-Host ""
Write-Host "=== Test 2: SetGamingFanBehavior special values ==="
$specialBehavior = @(
    @("Auto (0x410009)", [uint64]0x410009),
    @("Max (0x820009)", [uint64]0x820009),
    @("Custom GPU (0x10001)", [uint64]0x10001),
    @("Custom CPU+GPU (0xC30009)", [uint64]0xC30009),
    @("Custom CPU (0x400008)", [uint64]0x400008),
    @("Custom step2 (0x30001)", [uint64]0x30001),
    @("Custom step2 GPU (0xC00008)", [uint64]0xC00008)
)
foreach ($sv in $specialBehavior) {
    try {
        $result = $inst.SetGamingFanBehavior($sv[1])
        Write-Host "$($sv[0]): result=$($result.gmOutput)"
    } catch {
        Write-Host "$($sv[0]): ERROR"
    }
    Start-Sleep -Milliseconds 300
}

Write-Host ""
Write-Host "=== Test 3: SetGamingFanSpeed with percentage values ==="
for ($pct = 0; $pct -le 100; $pct += 10) {
    $cpuVal = (($pct * 25600) / 100) -band 0xFF00
    $cpuWithIndex = [uint64]($cpuVal + 1)  # CPU fan index = 1
    try {
        $result = $inst.SetGamingFanSpeed($cpuWithIndex)
        Write-Host "CPU fan ${pct}%: value=0x$($cpuWithIndex.ToString('X')) result=$($result.gmOutput)"
    } catch {
        Write-Host "CPU fan ${pct}%: value=0x$($cpuWithIndex.ToString('X')) ERROR"
    }
    Start-Sleep -Milliseconds 200
}

Write-Host ""
Write-Host "=== Test 4: SetGamingFanSpeed special values ==="
$specialSpeed = @(
    @("Auto (0x410009)", [uint64]0x410009),
    @("Max (0x820009)", [uint64]0x820009),
    @("50% CPU (0x320001)", [uint64]0x320001),
    @("100% CPU (0x640001)", [uint64]0x640001),
    @("75% CPU (0x4B0001)", [uint64]0x4B0001),
    @("Auto variant (0x410001)", [uint64]0x410001),
    @("Max variant (0x820001)", [uint64]0x820001)
)
foreach ($sv in $specialSpeed) {
    try {
        $result = $inst.SetGamingFanSpeed($sv[1])
        Write-Host "$($sv[0]): result=$($result.gmOutput)"
    } catch {
        Write-Host "$($sv[0]): ERROR"
    }
    Start-Sleep -Milliseconds 300
}
