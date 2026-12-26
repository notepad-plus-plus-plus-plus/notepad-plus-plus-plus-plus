# Captures the installer's and uninstaller's visual states as PNGs
# (packaging/windows/capture-installer-visuals.ps1).
#
# The release job runs this on a real Windows desktop after the smoke
# suite: it drives the interactive pages the passive smoke can only
# assert by text - the main page's fresh/upgrade/reinstall/downgrade
# states, the location dialog, the cancel confirmation, the progress
# surface, the finish page, the dark-theme variants, the uninstaller's
# pages, and the file-conflict failure path - and saves one screenshot
# per state into the output directory. The workflow uploads the folder
# as an artifact, so the rendered pages are reviewed directly instead
# of being trusted from their source.

[CmdletBinding()]
param(
  [Parameter(Mandatory = $true)][string] $Setup,
  [Parameter(Mandatory = $true)][string] $OutDir
)

$ErrorActionPreference = 'Stop'
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
using System.Text;
public static class NotepadVis {
  [DllImport("user32.dll", CharSet = CharSet.Unicode)]
  public static extern IntPtr FindWindowW(string cls, string title);
  [DllImport("user32.dll")]
  public static extern bool EnumChildWindows(IntPtr hwnd, EnumProc cb, IntPtr lp);
  [DllImport("user32.dll")]
  public static extern bool EnumWindows(EnumProc cb, IntPtr lp);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)]
  public static extern int GetWindowText(IntPtr h, StringBuilder sb, int max);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)]
  public static extern int GetClassName(IntPtr h, StringBuilder sb, int max);
  [DllImport("user32.dll")]
  public static extern int GetDlgCtrlID(IntPtr h);
  [DllImport("user32.dll")]
  public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")]
  public static extern IntPtr GetWindow(IntPtr h, uint cmd);
  [DllImport("user32.dll")]
  public static extern IntPtr GetAncestor(IntPtr h, uint flags);
  [DllImport("user32.dll")]
  public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")]
  public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")]
  public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")]
  public static extern bool PrintWindow(IntPtr h, IntPtr dc, uint flags);
  [DllImport("user32.dll")]
  public static extern bool PostMessageW(IntPtr h, uint msg, IntPtr wp, IntPtr lp);
  [StructLayout(LayoutKind.Sequential)]
  public struct RECT { public int L, T, R, B; }
  public delegate bool EnumProc(IntPtr h, IntPtr lp);
  public const uint GA_ROOT = 2;
  public const uint WM_COMMAND = 0x111;
  public static string Text(IntPtr h) {
    var sb = new StringBuilder(512);
    GetWindowText(h, sb, 512);
    return sb.ToString();
  }
}
'@
Add-Type -AssemblyName System.Drawing

$WM_COMMAND = 0x111

function Get-InstallerWindow {
  # The caption matches by prefix: NSIS renders the title with a
  # trailing space, which an exact FindWindow would miss.
  param([string] $Title, [int] $TimeoutSeconds = 30)
  $deadline = (Get-Date).AddSeconds($TimeoutSeconds)
  while ((Get-Date) -lt $deadline) {
    $cb = [NotepadVis+EnumProc]{
      param($h, $lp)
      if (-not [NotepadVis]::IsWindowVisible($h)) { return $true }
      $t = [NotepadVis]::Text($h)
      if ($t.TrimEnd().StartsWith($script:wantTitle)) { $script:found = $h; return $false }
      return $true
    }
    $script:wantTitle = $Title
    $script:found = [IntPtr]::Zero
    [void][NotepadVis]::EnumWindows($cb, [IntPtr]::Zero)
    if ($script:found -ne [IntPtr]::Zero) { return $script:found }
    Start-Sleep -Milliseconds 200
  }
  return [IntPtr]::Zero
}

function Get-ChildInfo {
  # Returns the window's child texts plus one info record per button.
  param([IntPtr] $Window)
  $texts = New-Object 'System.Collections.Generic.List[string]'
  $buttons = @()
  $cb = [NotepadVis+EnumProc]{
    param($h, $lp)
    $t = [NotepadVis]::Text($h)
    if ($t.Length -gt 0) { $texts.Add($t) }
    $cls = New-Object System.Text.StringBuilder 256
    [void][NotepadVis]::GetClassName($h, $cls, 256)
    if ($cls.ToString() -eq 'Button') {
      $script:buttons += [pscustomobject]@{ Handle = $h; Id = [NotepadVis]::GetDlgCtrlID($h); Text = $t }
    }
    return $true
  }
  $script:buttons = @()
  [void][NotepadVis]::EnumChildWindows($Window, $cb, [IntPtr]::Zero)
  [pscustomobject]@{ Texts = $texts; Buttons = $script:buttons }
}

function Find-ChildButton {
  param([IntPtr] $Window, [string[]] $Texts)
  $info = Get-ChildInfo -Window $Window
  foreach ($want in $Texts) {
    foreach ($b in $info.Buttons) {
      if ($b.Text.TrimEnd() -eq $want) { return $b }
    }
  }
  return $null
}

function Invoke-ChildClick {
  # Posts BN_CLICKED for the button to its parent dialog. A miss (the
  # caller did not find the button) is a no-op, so one missing control
  # cannot crash the remaining stages.
  param([pscustomobject] $Button)
  if ($null -eq $Button -or -not $Button.Handle -or $Button.Handle -eq [IntPtr]::Zero) {
    Write-Warning "no button to click"
    return
  }
  $parent = [NotepadVis]::GetAncestor($Button.Handle, [NotepadVis]::GA_ROOT)
  $wp = [IntPtr]((($Button.Id -shl 16) -bor 0) -band 0xFFFFFFFF)
  [void][NotepadVis]::PostMessageW($parent, $WM_COMMAND, $wp, $Button.Handle)
}

function Save-WindowShot {
  param([IntPtr] $Window, [string] $Name)
  $rect = New-Object NotepadVis+RECT
  if (-not [NotepadVis]::GetWindowRect($Window, [ref]$rect)) {
    Write-Error "GetWindowRect failed for '$Name'"; exit 1
  }
  $w = $rect.R - $rect.L
  $h = $rect.B - $rect.T
  if ($w -le 0 -or $h -le 0) { Write-Error "empty window rect for '$Name'"; exit 1 }
  $bmp = New-Object System.Drawing.Bitmap $w, $h
  $g = [System.Drawing.Graphics]::FromImage($bmp)
  $dc = $g.GetHdc()
  # PW_RENDERFULLCONTENT renders the window into our DC without needing
  # it on top; the screen copy below is the fallback for windows that
  # refuse the print request.
  $ok = [NotepadVis]::PrintWindow($Window, $dc, 2)
  $g.ReleaseHdc($dc)
  $g.Dispose()
  if (-not $ok) {
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.CopyFromScreen($rect.L, $rect.T, 0, 0, $bmp.Size)
    $g.Dispose()
  }
  # A uniform capture means the window never painted: report it instead
  # of uploading a blank that would look like a pass.
  $colors = @{}
  for ($x = 5; $x -lt $w; $x += [Math]::Max(7, [int]($w / 40))) {
    for ($y = 5; $y -lt $h; $y += [Math]::Max(7, [int]($h / 40))) {
      $colors[$bmp.GetPixel($x, $y).ToArgb()] = $true
      if ($colors.Count -gt 8) { break }
    }
    if ($colors.Count -gt 8) { break }
  }
  if ($colors.Count -le 2) {
    Write-Warning "the capture of '$Name' looks uniform ($($colors.Count) distinct colors); the window may not have painted"
  }
  $bmp.Save((Join-Path $OutDir "$Name.png"), [System.Drawing.Imaging.ImageFormat]::Png)
  $bmp.Dispose()
  Write-Host "captured $Name ($w x $h)"
}

function Wait-ChildText {
  param([IntPtr] $Window, [string] $Pattern, [int] $TimeoutSeconds = 15)
  $deadline = (Get-Date).AddSeconds($TimeoutSeconds)
  while ((Get-Date) -lt $deadline) {
    if (-not $Window -or $Window -eq [IntPtr]::Zero) { return $false }
    $info = Get-ChildInfo -Window $Window
    foreach ($t in $info.Texts) {
      if ($t -match $Pattern) { return $true }
    }
    Start-Sleep -Milliseconds 150
  }
  return $false
}

function Wait-ModalDialog {
  # A visible #32770 other than the installer's own window (NSIS's
  # wizard window is itself class #32770, so it is excluded by handle):
  # the abort warning, the folder picker, the file-error prompt.
  param([int] $TimeoutSeconds = 15, [IntPtr] $Exclude = [IntPtr]::Zero)
  $deadline = (Get-Date).AddSeconds($TimeoutSeconds)
  while ((Get-Date) -lt $deadline) {
    $cb = [NotepadVis+EnumProc]{
      param($h, $lp)
      if (-not [NotepadVis]::IsWindowVisible($h)) { return $true }
      if ($h -eq $script:excludeWindow) { return $true }
      $cls = New-Object System.Text.StringBuilder 64
      [void][NotepadVis]::GetClassName($h, $cls, 64)
      if ($cls.ToString() -eq '#32770') { $script:found = $h; return $false }
      return $true
    }
    $script:excludeWindow = $Exclude
    $script:found = [IntPtr]::Zero
    [void][NotepadVis]::EnumWindows($cb, [IntPtr]::Zero)
    if ($script:found -ne [IntPtr]::Zero) { return $script:found }
    Start-Sleep -Milliseconds 200
  }
  return [IntPtr]::Zero
}

function Send-DialogResult {
  param([IntPtr] $Dialog, [int] $Id)
  [void][NotepadVis]::PostMessageW($Dialog, $WM_COMMAND, [IntPtr]$Id, [IntPtr]::Zero)
}

function Stop-Installer {
  Get-Process -Name 'Notepad_0.1.0-dev*' -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
  Get-Process -Name 'Notepad_*x64-setup' -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
  Get-Process | Where-Object { $_.Path -like '*-setup.exe' } | Stop-Process -Force -ErrorAction SilentlyContinue
  Start-Sleep -Milliseconds 800
}

function Wait-ProcessExit {
  param($Process, [int] $TimeoutSeconds = 20)
  if ($null -eq $Process) { return }
  if (-not $Process.WaitForExit($TimeoutSeconds * 1000)) {
    Write-Warning "the process did not exit within ${TimeoutSeconds}s; killing it"
    Stop-Process -Id $Process.Id -Force -ErrorAction SilentlyContinue
  }
}

function Get-ChildDump {
  # One line of "text | text | ..." for the window's child controls:
  # what a page actually contains when a button goes missing.
  param([IntPtr] $Window)
  $info = Get-ChildInfo -Window $Window
  return ($info.Texts -join ' | ')
}

function Get-ChildGeometry {
  # One line per top-level child: class, id, and screen rect. The band
  # hunt needs shapes, not just texts.
  param([IntPtr] $Window)
  $lines = New-Object 'System.Collections.Generic.List[string]'
  $cb = [NotepadVis+EnumProc]{
    param($h, $lp)
    $cls = New-Object System.Text.StringBuilder 64
    [void][NotepadVis]::GetClassName($h, $cls, 64)
    $r = New-Object NotepadVis+RECT
    [void][NotepadVis]::GetWindowRect($h, [ref]$r)
    $lines.Add(("id={0} class={1} rect=({2},{3})-({4},{5})" -f [NotepadVis]::GetDlgCtrlID($h), $cls.ToString(), $r.L, $r.T, $r.R, $r.B))
    return $true
  }
  [void][NotepadVis]::EnumChildWindows($Window, $cb, [IntPtr]::Zero)
  return ($lines -join '; ')
}

$script:captureFailures = 0

function Note-CaptureFailure {
  param([string] $Message, [IntPtr] $Window)
  $script:captureFailures++
  if ($Window -and $Window -ne [IntPtr]::Zero) {
    Write-Warning "$Message; child texts: $(Get-ChildDump -Window $Window)"
  } else {
    Write-Warning $Message
  }
}

function Clean-RegistryState {
  Remove-Item 'HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Notepad' -Recurse -Force -ErrorAction SilentlyContinue
  Remove-Item 'HKLM:\Software\notepadrust' -Recurse -Force -ErrorAction SilentlyContinue
}

function Set-RegistryState {
  param([string] $DisplayVersion, [string] $InstallLocation)
  $key = 'HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Notepad'
  New-Item -Path $key -Force | Out-Null
  New-ItemProperty -Path $key -Name DisplayName -Value 'Notepad' -Force | Out-Null
  New-ItemProperty -Path $key -Name DisplayVersion -Value $DisplayVersion -Force | Out-Null
  New-ItemProperty -Path $key -Name InstallLocation -Value $InstallLocation -Force | Out-Null
  New-ItemProperty -Path $key -Name UninstallString -Value "$InstallLocation\uninstall.exe" -Force | Out-Null
}

function Set-Theme {
  param([int] $Light)
  $key = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize'
  New-Item -Path $key -Force | Out-Null
  New-ItemProperty -Path $key -Name AppsUseLightTheme -Value $Light -PropertyType DWord -Force | Out-Null
}

$setupFull = (Resolve-Path $Setup).Path
New-Item -ItemType Directory -Path $OutDir -Force | Out-Null
[void][NotepadVis]::SetProcessDPIAware()
$progFiles = $env:ProgramFiles
$defaultDir = Join-Path $progFiles 'Notepad'

# --- The fresh-install journey (light theme) ---------------------------
Clean-RegistryState
Set-Theme 1
Stop-Installer
$p = Start-Process -PassThru -FilePath $setupFull
$win = Get-InstallerWindow -Title 'Notepad Setup'
if ($win -eq [IntPtr]::Zero) { Note-CaptureFailure "the installer window never appeared" [IntPtr]::Zero }
[void][NotepadVis]::SetForegroundWindow($win)
Start-Sleep -Milliseconds 700
Save-WindowShot $win '01-main-fresh-light'
Write-Host "main page children: $(Get-ChildGeometry -Window $win)" 

# The Change action opens the folder picker.
$change = Find-ChildButton -Window $win -Texts @('Change...')
if (-not $change) { Note-CaptureFailure "the Change button is missing on the main page" $win }
Invoke-ChildClick $change
$dlg = Wait-ModalDialog -TimeoutSeconds 15 -Exclude $win
if ($dlg -eq [IntPtr]::Zero) { Note-CaptureFailure "the folder picker never appeared" $win }
Start-Sleep -Milliseconds 500
Save-WindowShot $dlg '02-change-location-dialog'
Send-DialogResult $dlg 2   # IDCANCEL

# Cancel asks the abort warning; OK quits.
Start-Sleep -Milliseconds 600
$cancel = Find-ChildButton -Window $win -Texts @('Cancel')
if (-not $cancel) { Note-CaptureFailure "the Cancel button is missing on the main page" $win }
Invoke-ChildClick $cancel
$dlg = Wait-ModalDialog -TimeoutSeconds 15 -Exclude $win
if ($dlg -eq [IntPtr]::Zero) { Note-CaptureFailure "the cancel confirmation never appeared" $win }
Start-Sleep -Milliseconds 400
Save-WindowShot $dlg '03-cancel-warning'
Send-DialogResult $dlg 1   # IDOK
Wait-ProcessExit $p 20
Start-Sleep -Milliseconds 800

# Install through to the finish page, catching the progress surface.
$p = Start-Process -PassThru -FilePath $setupFull
$win = Get-InstallerWindow -Title 'Notepad Setup'
if ($win -eq [IntPtr]::Zero) { Note-CaptureFailure "the installer window did not come back" [IntPtr]::Zero }
[void][NotepadVis]::SetForegroundWindow($win)
Start-Sleep -Milliseconds 700
$primary = Find-ChildButton -Window $win -Texts @('Install', 'Upgrade', 'Reinstall')
if (-not $primary) { Note-CaptureFailure "the primary action is missing on the main page" $win }
Invoke-ChildClick $primary
for ($i = 1; $i -le 4; $i++) {
  Start-Sleep -Milliseconds 350
  $still = Get-InstallerWindow -Title 'Notepad Setup' -TimeoutSeconds 1
  if ($still -eq [IntPtr]::Zero) { break }
  Save-WindowShot $still ("04-progress-$i")
  if (Wait-ChildText -Window $still -Pattern '^Notepad is installed$' -TimeoutSeconds 1) { break }
}
$win = Get-InstallerWindow -Title 'Notepad Setup' -TimeoutSeconds 20
if ($win -eq [IntPtr]::Zero) { Note-CaptureFailure "the installer closed before the finish page" [IntPtr]::Zero }
Start-Sleep -Milliseconds 700
Save-WindowShot $win '05-finish-light'
$close = Find-ChildButton -Window $win -Texts @('Close')
if (-not $close) { Note-CaptureFailure "the Close button is missing on the finish page" $win }
Invoke-ChildClick $close
Wait-ProcessExit $p 20
Start-Sleep -Milliseconds 800

# --- The main page's installation states ------------------------------
Set-RegistryState '0.1.0-dev.70' $defaultDir
$p = Start-Process -PassThru -FilePath $setupFull
$win = Get-InstallerWindow -Title 'Notepad Setup'
if ($win -eq [IntPtr]::Zero) { Note-CaptureFailure "no installer window (upgrade state)" [IntPtr]::Zero }
Start-Sleep -Milliseconds 700
Save-WindowShot $win '06-main-upgrade-light'
Stop-Installer

Set-RegistryState '0.1.0-dev.79' $defaultDir
$p = Start-Process -PassThru -FilePath $setupFull
$win = Get-InstallerWindow -Title 'Notepad Setup'
if ($win -eq [IntPtr]::Zero) { Note-CaptureFailure "no installer window (reinstall state)" [IntPtr]::Zero }
Start-Sleep -Milliseconds 700
Save-WindowShot $win '07-main-reinstall-light'
Stop-Installer

Set-RegistryState '9.9.9' $defaultDir
$p = Start-Process -PassThru -FilePath $setupFull
$win = Get-InstallerWindow -Title 'Notepad Setup'
if ($win -eq [IntPtr]::Zero) { Note-CaptureFailure "no installer window (downgrade state)" [IntPtr]::Zero }
Start-Sleep -Milliseconds 700
Save-WindowShot $win '08-main-downgrade-light'
Stop-Installer
Clean-RegistryState

# --- The dark theme ----------------------------------------------------
Set-Theme 0
$p = Start-Process -PassThru -FilePath $setupFull
$win = Get-InstallerWindow -Title 'Notepad Setup'
if ($win -eq [IntPtr]::Zero) { Note-CaptureFailure "no installer window (dark)" [IntPtr]::Zero }
[void][NotepadVis]::SetForegroundWindow($win)
Start-Sleep -Milliseconds 900
Save-WindowShot $win '09-main-fresh-dark'
$primary = Find-ChildButton -Window $win -Texts @('Install')
if (-not $primary) { Note-CaptureFailure "the Install button is missing (dark)" $win }
Invoke-ChildClick $primary
if (-not (Wait-ChildText -Window $win -Pattern '^Notepad is installed$' -TimeoutSeconds 30)) {
  Note-CaptureFailure "the finish page never appeared (dark)" $win
}
Start-Sleep -Milliseconds 700
Save-WindowShot $win '10-finish-dark'
Stop-Installer
Set-Theme 1
Start-Sleep -Milliseconds 400

# --- The uninstaller ---------------------------------------------------
$unDir = Join-Path $env:RUNNER_TEMP 'notepad-visuals-uninstall'
if (Test-Path $unDir) { Remove-Item -Recurse -Force $unDir }
$p = Start-Process -Wait -PassThru -FilePath $setupFull -ArgumentList "/S", "/D=$unDir"
if ($p.ExitCode -ne 0) { Note-CaptureFailure "the silent pre-install for the uninstaller exited $($p.ExitCode)" [IntPtr]::Zero }
$p = Start-Process -PassThru -FilePath (Join-Path $unDir 'uninstall.exe') -ArgumentList "_?=$unDir"
$win = Get-InstallerWindow -Title 'Notepad Uninstall'
if ($win -eq [IntPtr]::Zero) { Note-CaptureFailure "the uninstaller window never appeared" [IntPtr]::Zero }
Start-Sleep -Milliseconds 700
Save-WindowShot $win '11-uninstall-confirm-light'
$primary = Find-ChildButton -Window $win -Texts @('Uninstall')
if (-not $primary) { Note-CaptureFailure "the Uninstall button is missing" $win }
Invoke-ChildClick $primary
for ($i = 1; $i -le 3; $i++) {
  Start-Sleep -Milliseconds 300
  $still = Get-InstallerWindow -Title 'Notepad Uninstall' -TimeoutSeconds 1
  if ($still -eq [IntPtr]::Zero) { break }
  if (Wait-ChildText -Window $still -Pattern '^Notepad is uninstalled$' -TimeoutSeconds 1) { break }
  Save-WindowShot $still ("12-uninstall-progress-$i")
}
$win = Get-InstallerWindow -Title 'Notepad Uninstall' -TimeoutSeconds 20
if ($win -ne [IntPtr]::Zero) {
  Start-Sleep -Milliseconds 700
  Save-WindowShot $win '13-uninstall-done-light'
  $close = Find-ChildButton -Window $win -Texts @('Close')
  if ($close) { Invoke-ChildClick $close }
}
Wait-ProcessExit $p 30
Start-Sleep -Milliseconds 500

# --- The file-conflict failure path -----------------------------------
$failDir = Join-Path $env:RUNNER_TEMP 'notepad-visuals-fail'
if (Test-Path $failDir) { Remove-Item -Recurse -Force $failDir }
New-Item -ItemType Directory -Path $failDir -Force | Out-Null
Set-Content -Path (Join-Path $failDir 'notepad.exe') -Value 'locked placeholder'
$lock = [System.IO.File]::Open((Join-Path $failDir 'notepad.exe'), 'Open', 'Read', 'None')
New-Item -Path 'HKLM:\Software\notepadrust\Notepad' -Force | Out-Null
Set-ItemProperty -Path 'HKLM:\Software\notepadrust\Notepad' -Name '(default)' -Value $failDir
$p = Start-Process -PassThru -FilePath $setupFull
$win = Get-InstallerWindow -Title 'Notepad Setup'
if ($win -eq [IntPtr]::Zero) { Note-CaptureFailure "no installer window (failure path)" [IntPtr]::Zero }
Start-Sleep -Milliseconds 700
$primary = Find-ChildButton -Window $win -Texts @('Install')
if (-not $primary) { Write-Error "the Install button is missing (failure path)"; exit 1 }
Invoke-ChildClick $primary
$dlg = Wait-ModalDialog -TimeoutSeconds 25 -Exclude $win
if ($dlg -eq [IntPtr]::Zero) { Note-CaptureFailure "the file-error dialog never appeared" $win }
Start-Sleep -Milliseconds 500
Save-WindowShot $dlg '14-error-file-locked'
# Cancel the retry prompt: the installation aborts into .onInstFailed.
$info = Get-ChildInfo -Window $dlg
$chosen = $null
foreach ($b in $info.Buttons) { if ($b.Text -match 'Cancel|Abort') { $chosen = $b; break } }
if ($chosen) { Invoke-ChildClick $chosen } else { Send-DialogResult $dlg 2 }
$dlg2 = Wait-ModalDialog -TimeoutSeconds 15
if ($dlg2 -ne [IntPtr]::Zero) {
  Start-Sleep -Milliseconds 500
  Save-WindowShot $dlg2 '15-error-failed-message'
  Send-DialogResult $dlg2 1
}
$lock.Dispose()
Wait-ProcessExit $p 20
Clean-RegistryState
Stop-Installer
Start-Sleep -Milliseconds 400
if ($script:captureFailures -gt 0) {
  Write-Error "$($script:captureFailures) capture stage(s) failed; the artifact still carries what rendered"
  exit 1
}
Write-Host "capture complete"
