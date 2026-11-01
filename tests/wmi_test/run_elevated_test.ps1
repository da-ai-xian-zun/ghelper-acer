# Self-elevating WMI test script
# This will auto-elevate to admin and save results to a file

$testRoot = $PSScriptRoot
$logFile = Join-Path $testRoot "wmi_test_results.txt"

# Check if running as admin
$isAdmin = ([Security.Principal.WindowsPrincipal] [Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)

if (-not $isAdmin) {
    # Relaunch as admin
    $psi = New-Object System.Diagnostics.ProcessStartInfo
    $psi.FileName = "powershell.exe"
    $psi.Arguments = "-NoProfile -ExecutionPolicy Bypass -File `"$PSCommandPath`""
    $psi.Verb = "RunAs"
    $psi.UseShellExecute = $true
    [System.Diagnostics.Process]::Start($psi) | Out-Null
    exit
}

# Running as admin now
$exePath = Join-Path $testRoot "bin\Release\net8.0\wmi_test.exe"
$proc = Start-Process -FilePath $exePath -NoNewWindow -RedirectStandardOutput $logFile -Wait -PassThru
Write-Host "Exit code: $($proc.ExitCode)"
Write-Host "Results saved to: $logFile"
