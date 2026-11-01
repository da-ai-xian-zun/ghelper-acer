# Acer WMI Gaming Profile Diagnostic Script

Write-Host "======================================" -ForegroundColor Cyan
Write-Host "Acer WMI Gaming Profile Diagnostic Tool" -ForegroundColor Cyan
Write-Host "======================================" -ForegroundColor Cyan

# Check admin
$isAdmin = ([Security.Principal.WindowsPrincipal] [Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
if (-not $isAdmin) {
    Write-Host "WARNING: Not running as Administrator. WMI methods may need admin privileges." -ForegroundColor Yellow
} else {
    Write-Host "OK: Running as Administrator" -ForegroundColor Green
}

Write-Host "`n--- Step 1: Enumerate AcerGamingFunction instances ---" -ForegroundColor Yellow

try {
    $instances = Get-WmiObject -Namespace "ROOT\WMI" -Class "AcerGamingFunction" -ErrorAction Stop
    Write-Host "Found $($instances.Count) instance(s)" -ForegroundColor Green
    foreach ($inst in $instances) {
        Write-Host "  Instance: $($inst.__PATH)" -ForegroundColor Gray
    }
} catch {
    Write-Host "ERROR: Cannot enumerate AcerGamingFunction - $_" -ForegroundColor Red
    exit 1
}

if ($instances.Count -eq 0) {
    Write-Host "ERROR: No AcerGamingFunction instances found!" -ForegroundColor Red
    exit 1
}

Write-Host "`n--- Step 2: Read current Gaming Profile ---" -ForegroundColor Yellow

$inst = $instances[0]
try {
    $result = $inst.GetGamingProfile([uint32]0)
    $currentProfile = [int]$result.gmOutput
    Write-Host "Current Gaming Profile: $currentProfile" -ForegroundColor Green
    switch ($currentProfile) {
        0 { Write-Host "  => Eco" -ForegroundColor Blue }
        1 { Write-Host "  => Quiet" -ForegroundColor Blue }
        2 { Write-Host "  => Balanced" -ForegroundColor Blue }
        3 { Write-Host "  => Performance" -ForegroundColor Blue }
        4 { Write-Host "  => Turbo" -ForegroundColor Blue }
        default { Write-Host "  => Unknown mode" -ForegroundColor Red }
    }

    # Show method parameter types
    $inParams = $inst.GetMethodParameters("GetGamingProfile")
    Write-Host "`nGetGamingProfile gmInput type: $($inParams.gmInput.GetType().FullName)" -ForegroundColor DarkGray
    $outResult = $inst.GetGamingProfile([uint32]0)
    Write-Host "GetGamingProfile gmOutput type: $($outResult.gmOutput.GetType().FullName)" -ForegroundColor DarkGray
    Write-Host "GetGamingProfile gmOutput value: $($outResult.gmOutput)" -ForegroundColor DarkGray

} catch {
    Write-Host "ERROR: GetGamingProfile failed - $_" -ForegroundColor Red
}

Write-Host "`n--- Step 3: Test WMI Method Signatures ---" -ForegroundColor Yellow

try {
    $classObj = Get-WmiObject -Namespace "ROOT\WMI" -Class "AcerGamingFunction" -List
    $spMethod = $classObj.Methods | Where-Object { $_.Name -eq "SetGamingProfile" }
    
    if ($spMethod) {
        Write-Host "SetGamingProfile InParameters:" -ForegroundColor DarkGray
        foreach ($prop in $spMethod.InParameters.Properties) {
            Write-Host "  $($prop.Name) : Type=$($prop.Type) CIMType=$($prop.CIMType) IsArray=$($prop.IsArray)" -ForegroundColor DarkGray
        }
        Write-Host "SetGamingProfile OutParameters:" -ForegroundColor DarkGray
        foreach ($prop in $spMethod.OutParameters.Properties) {
            Write-Host "  $($prop.Name) : Type=$($prop.Type) CIMType=$($prop.CIMType) IsArray=$($prop.IsArray)" -ForegroundColor DarkGray
        }
    } else {
        Write-Host "SetGamingProfile method not found in class schema" -ForegroundColor Red
    }
    
    $gpMethod = $classObj.Methods | Where-Object { $_.Name -eq "GetGamingProfile" }
    if ($gpMethod) {
        Write-Host "`nGetGamingProfile InParameters:" -ForegroundColor DarkGray
        foreach ($prop in $gpMethod.InParameters.Properties) {
            Write-Host "  $($prop.Name) : Type=$($prop.Type) CIMType=$($prop.CIMType) IsArray=$($prop.IsArray)" -ForegroundColor DarkGray
        }
        Write-Host "GetGamingProfile OutParameters:" -ForegroundColor DarkGray
        foreach ($prop in $gpMethod.OutParameters.Properties) {
            Write-Host "  $($prop.Name) : Type=$($prop.Type) CIMType=$($prop.CIMType) IsArray=$($prop.IsArray)" -ForegroundColor DarkGray
        }
    }
} catch {
    Write-Host "ERROR: Cannot get method signatures - $_" -ForegroundColor Red
}

Write-Host "`n--- Step 4: Test SetGamingProfile with different parameter types ---" -ForegroundColor Yellow

$testProfiles = @(2, 4, 1)  # Balanced, Turbo, Quiet

foreach ($targetProfile in $testProfiles) {
    Write-Host "`nTrying SetGamingProfile($targetProfile)..." -ForegroundColor Gray
    
    # Method A: uint32
    try {
        Write-Host "  Method A (uint32): " -NoNewline -ForegroundColor Gray
        $inParams = $inst.GetMethodParameters("SetGamingProfile")
        $inParams["gmInput"] = [uint32]$targetProfile
        $outParams = $inst.InvokeMethod("SetGamingProfile", $inParams, $null)
        $resultVal = $outParams.gmOutput
        Write-Host "return=$resultVal" -ForegroundColor $(if ($resultVal -eq 0) { "Green" } else { "Red" })
        
        Start-Sleep -Milliseconds 300
        $verify = $inst.GetGamingProfile([uint32]0)
        $actualProfile = [int]$verify.gmOutput
        Write-Host "    Verify: current=$actualProfile expected=$targetProfile" -ForegroundColor $(if ($actualProfile -eq $targetProfile) { "Green" } else { "Yellow" })
        
        if ($actualProfile -eq $targetProfile) {
            Write-Host "  => SUCCESS with uint32!" -ForegroundColor Green
            continue
        }
    } catch {
        Write-Host "FAILED - $_" -ForegroundColor Red
    }
    
    # Method B: uint64
    try {
        Write-Host "  Method B (uint64): " -NoNewline -ForegroundColor Gray
        $inParams = $inst.GetMethodParameters("SetGamingProfile")
        $inParams["gmInput"] = [uint64]$targetProfile
        $outParams = $inst.InvokeMethod("SetGamingProfile", $inParams, $null)
        $resultVal = $outParams.gmOutput
        Write-Host "return=$resultVal" -ForegroundColor $(if ($resultVal -eq 0) { "Green" } else { "Red" })
        
        Start-Sleep -Milliseconds 300
        $verify = $inst.GetGamingProfile([uint32]0)
        $actualProfile = [int]$verify.gmOutput
        Write-Host "    Verify: current=$actualProfile expected=$targetProfile" -ForegroundColor $(if ($actualProfile -eq $targetProfile) { "Green" } else { "Yellow" })
        
        if ($actualProfile -eq $targetProfile) {
            Write-Host "  => SUCCESS with uint64!" -ForegroundColor Green
            continue
        }
    } catch {
        Write-Host "FAILED - $_" -ForegroundColor Red
    }
}

# Restore original profile
if ($currentProfile -ge 0) {
    Write-Host "`n--- Step 5: Restore original profile ($currentProfile) ---" -ForegroundColor Yellow
    try {
        $inParams = $inst.GetMethodParameters("SetGamingProfile")
        $inParams["gmInput"] = [uint32]$currentProfile
        $inst.InvokeMethod("SetGamingProfile", $inParams, $null)
        Write-Host "Restored" -ForegroundColor Green
    } catch {
        Write-Host "Restore failed - $_" -ForegroundColor Red
    }
}

Write-Host "`n======================================" -ForegroundColor Cyan
Write-Host "Diagnostic Complete" -ForegroundColor Cyan
