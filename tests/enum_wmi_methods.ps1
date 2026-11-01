$cls = [wmiclass]'root\wmi:AcerGamingFunction'
$methods = @('SetGamingLEDColor','GetGamingLEDColor','SetGamingLEDBehavior','GetGamingLEDBehavior','SetGamingKBBacklight','SetGamingLED','GetGamingLED')
foreach ($m in $methods) {
    $method = $cls.Methods[$m]
    Write-Host "$m :"
    if ($method.InParameters) {
        foreach ($p in $method.InParameters.Properties) {
            Write-Host "  IN: $($p.Name) type=$($p.Type) cimType=$($p.Origin)"
        }
    } else {
        Write-Host "  InParameters: none"
    }
    if ($method.OutParameters) {
        foreach ($p in $method.OutParameters.Properties) {
            Write-Host "  OUT: $($p.Name) type=$($p.Type)"
        }
    } else {
        Write-Host "  OutParameters: none"
    }
}
