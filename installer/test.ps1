# Installs, reinstalls and uninstalls Lente in a temporary folder and checks each step.
# Meant for GitHub Actions: it replaces the Lente of the current user, if there is one.
param([Parameter(Mandatory)][string]$Version)
$ErrorActionPreference = 'Stop'

$root = Split-Path $PSScriptRoot
$setup = Join-Path $root 'target\installer\Lente-Setup.exe'
$temp = Join-Path ([IO.Path]::GetTempPath()) "lente-test-$(New-Guid)"
$dir = Join-Path $temp 'app'
$program = Join-Path $dir 'lente.exe'
$key = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\{1E8CB1C6-9A0B-4B52-9F2E-5B0B7F6C3D41}_is1'
$env:LENTE_DATA_DIR = Join-Path $temp 'data'
New-Item -ItemType Directory $temp | Out-Null

Add-Type -Namespace Test -Name Window -MemberDefinition @'
[DllImport("user32.dll", CharSet = CharSet.Unicode)]
public static extern int GetClassName(IntPtr window, System.Text.StringBuilder name, int size);
[DllImport("user32.dll", CharSet = CharSet.Unicode)]
public static extern IntPtr GetDlgItem(IntPtr window, int id);
[DllImport("user32.dll", CharSet = CharSet.Unicode)]
public static extern int GetWindowText(IntPtr window, System.Text.StringBuilder text, int size);
'@

function Assert($condition, $message) {
    if (-not $condition) { throw "FAILED: $message" }
    Write-Host "ok: $message"
}

function Install($name, $options) {
    $log = Join-Path $temp "$name.log"
    $options += '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', "/LOG=`"$log`""
    $process = Start-Process $setup $options -PassThru
    Assert $process.WaitForExit(240000) "$name ends"
    $text = Get-Content $log -Raw
    if ($process.ExitCode) { Write-Host $text }
    Assert ($process.ExitCode -eq 0) "$name works"
    $text
}

function Open-Lente {
    $process = Start-Process $program -PassThru
    Start-Sleep 6
    $process.Refresh()
    Assert (-not $process.HasExited) 'Lente opens and stays open'
    # Errors are message boxes, which have the same title. 0xFFFF is the id of their text.
    $class, $text = [Text.StringBuilder]::new(256), [Text.StringBuilder]::new(1024)
    [void][Test.Window]::GetClassName($process.MainWindowHandle, $class, 256)
    [void][Test.Window]::GetWindowText([Test.Window]::GetDlgItem($process.MainWindowHandle, 0xFFFF), $text, 1024)
    Assert ($process.MainWindowTitle -eq 'Lente' -and "$class" -ne '#32770') "it shows its window, not an error. $class $text"
    $process
}

$bytes = [Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes("$root\target\release\lente.exe"))
Assert ($bytes -notmatch '(?i)vcruntime140|msvcp140') 'the program does not need the Visual C++ runtime'

$log = Install 'first installation, as if WebView2 was missing' "/DIR=`"$dir`"", '/TESTWEBVIEW=1'
Assert ($log -match 'WebView2 installer finished with code (-?\d+)') "it downloads and runs the installer of WebView2 (code $($Matches[1]))"
Assert ((Get-ItemProperty $key).DisplayVersion -eq $Version) 'Windows lists the version'
Open-Lente | ForEach-Object { $_.Kill(); $_.WaitForExit() }

# As after an update made by the program itself, which leaves the old version in the list.
Set-ItemProperty $key DisplayVersion '0.0.1'
$running = Open-Lente
Assert ((Get-ItemProperty $key).DisplayVersion -eq $Version) 'Lente corrects its version in the list'

$log = Install 'installation over Lente while it is open' @()
Assert ($log -match 'WebView2 is already installed') 'it does not install WebView2 again'
Assert ((Get-ItemProperty $key).InstallLocation.TrimEnd('\') -eq $dir) 'it keeps the folder'
Assert ($running.HasExited) 'it closed the open one'
Open-Lente | ForEach-Object { $_.Kill(); $_.WaitForExit() }
Start-Sleep 1
Assert (Test-Path $env:LENTE_DATA_DIR) 'the data is still there'

$process = Start-Process (Join-Path $dir 'unins000.exe') '/VERYSILENT', '/SUPPRESSMSGBOXES' -PassThru
Assert $process.WaitForExit(60000) 'the uninstaller ends'
Start-Sleep 3
Assert (-not (Test-Path $program)) 'it removes the program'
Assert (-not (Test-Path $key)) 'Windows no longer lists it'
