# Captures the Notepad application's rendered states as PNGs
# (packaging/windows/capture-app-visuals.ps1).
#
# The release job runs this on the real Windows desktop after the
# binaries build: it launches the editor with deterministic content
# (-nosession plus sample files) and captures the window for the empty
# document, the populated multi-tab document with syntax highlighting,
# the editor's own find bar, and the dark appearance. A GPU-less
# rendering stack may refuse to present a frame - each capture warns
# and continues, and the workflow uploads whatever rendered, so the
# redesign is reviewed from real pixels rather than trusted from
# source.

[CmdletBinding()]
param(
  [Parameter(Mandatory = $true)][string] $App,
  [Parameter(Mandatory = $true)][string] $OutDir
)

$ErrorActionPreference = 'Stop'
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
using System.Text;
public static class NotepadAppVis {
  [DllImport("user32.dll")]
  public static extern bool EnumWindows(EnumProc cb, IntPtr lp);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)]
  public static extern int GetWindowText(IntPtr h, StringBuilder sb, int max);
  [DllImport("user32.dll")]
  public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")]
  public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")]
  public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")]
  public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")]
  public static extern bool PrintWindow(IntPtr h, IntPtr dc, uint flags);
  [DllImport("user32.dll")]
  public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [StructLayout(LayoutKind.Sequential)]
  public struct RECT { public int L, T, R, B; }
  public delegate bool EnumProc(IntPtr h, IntPtr lp);
  public static string Text(IntPtr h) {
    var sb = new StringBuilder(512);
    GetWindowText(h, sb, 512);
    return sb.ToString();
  }
}
'@
Add-Type -AssemblyName System.Drawing

function Find-AppWindow {
  param([int] $ProcessId, [int] $TimeoutSeconds = 40)
  $deadline = (Get-Date).AddSeconds($TimeoutSeconds)
  while ((Get-Date) -lt $deadline) {
    $found = [IntPtr]::Zero
    $cb = [NotepadAppVis+EnumProc]{
      param($h, $lp)
      if (-not [NotepadAppVis]::IsWindowVisible($h)) { return $true }
      $pid2 = 0
      [void][NotepadAppVis]::GetWindowThreadProcessId($h, [ref]$pid2)
      if ($pid2 -eq $script:wantPid) {
        $t = [NotepadAppVis]::Text($h)
        if ($t.TrimEnd().StartsWith('Notepad')) { $script:found = $h; return $false }
      }
      return $true
    }
    $script:wantPid = $ProcessId
    $script:found = [IntPtr]::Zero
    [void][NotepadAppVis]::EnumWindows($cb, [IntPtr]::Zero)
    if ($script:found -ne [IntPtr]::Zero) { return $script:found }
    Start-Sleep -Milliseconds 250
  }
  return [IntPtr]::Zero
}

function Save-WindowShot {
  param([IntPtr] $Window, [string] $Name)
  $rect = New-Object NotepadAppVis+RECT
  if (-not [NotepadAppVis]::GetWindowRect($Window, [ref]$rect)) {
    Write-Warning "GetWindowRect failed for '$Name'"
    return $false
  }
  $w = $rect.R - $rect.L
  $h = $rect.B - $rect.T
  if ($w -le 0 -or $h -le 0) { Write-Warning "empty window rect for '$Name'"; return $false }
  $bmp = New-Object System.Drawing.Bitmap $w, $h
  $g = [System.Drawing.Graphics]::FromImage($bmp)
  $dc = $g.GetHdc()
  $ok = [NotepadAppVis]::PrintWindow($Window, $dc, 2)
  $g.ReleaseHdc($dc)
  $g.Dispose()
  if (-not $ok) {
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.CopyFromScreen($rect.L, $rect.T, 0, 0, $bmp.Size)
    $g.Dispose()
  }
  $colors = @{}
  for ($x = 5; $x -lt $w; $x += [Math]::Max(7, [int]($w / 40))) {
    for ($y = 5; $y -lt $h; $y += [Math]::Max(7, [int]($h / 40))) {
      $colors[$bmp.GetPixel($x, $y).ToArgb()] = $true
      if ($colors.Count -gt 8) { break }
    }
    if ($colors.Count -gt 8) { break }
  }
  if ($colors.Count -le 2) {
    Write-Warning "the capture of '$Name' looks uniform; the window may not have painted"
  }
  $bmp.Save((Join-Path $OutDir "$Name.png"), [System.Drawing.Imaging.ImageFormat]::Png)
  $bmp.Dispose()
  Write-Host "captured $Name ($w x $h)"
  return $true
}

function Set-Theme {
  param([int] $Light)
  $key = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize'
  New-Item -Path $key -Force | Out-Null
  New-ItemProperty -Path $key -Name AppsUseLightTheme -Value $Light -PropertyType DWord -Force | Out-Null
}

function Stop-App {
  Get-Process -Name 'notepad' -ErrorAction SilentlyContinue |
    Where-Object { $_.Path -like "*notepadrust*" -or $_.Path -like '*\notepad.exe' } |
    Stop-Process -Force -ErrorAction SilentlyContinue
  Start-Sleep -Milliseconds 1200
}

$appFull = (Resolve-Path $App).Path
New-Item -ItemType Directory -Path $OutDir -Force | Out-Null
[void][NotepadAppVis]::SetProcessDPIAware()

# Deterministic sample content: one code file with the syntax surface
# the editor must show, one markdown, one toml - three tabs.
$samples = Join-Path $env:RUNNER_TEMP 'notepad-visual-samples'
if (Test-Path $samples) { Remove-Item -Recurse -Force $samples }
New-Item -ItemType Directory -Path $samples -Force | Out-Null
$codePath = Join-Path $samples 'sample.rs'
@'
//! A sample document for the visual capture pass.
use std::collections::HashMap;

/// Greets everything in the table, twice, with care.
pub fn greet_all(names: &HashMap<String, u32>) -> Vec<String> {
    let mut lines = Vec::new();
    for (name, count) in names {
        for _ in 0..*count {
            lines.push(format!("hello, {name}!"));
        }
    }
    lines
}

const GREETINGS: u32 = 2;

fn main() {
    let mut people = HashMap::new();
    people.insert(String::from("Ada"), GREETINGS);
    people.insert(String::from("Grace"), 1);
    for line in greet_all(&people) {
        println!("{line}");
    }
}
'@ | Set-Content -Path $codePath -Encoding utf8
$docPath = Join-Path $samples 'notes.md'
@'
# Sample notes

The capture pass opens **three tabs** with this file in the middle.

- line numbers on the left
- syntax colours from the theme
- the status bar with the language label
'@ | Set-Content -Path $docPath -Encoding utf8
$tomlPath = Join-Path $samples 'config.toml'
@'
# The editor's own settings sample.
schema_version = 1

[editor]
font_family = "monospace"
font_size = 13.0
tab_size = 4
'@ | Set-Content -Path $tomlPath -Encoding utf8

# --- The empty document, light theme -----------------------------------
Set-Theme 1
Stop-App
$p = Start-Process -PassThru -FilePath $appFull -ArgumentList '-nosession'
$win = Find-AppWindow -ProcessId $p.Id
if ($win -ne [IntPtr]::Zero) {
  [void][NotepadAppVis]::SetForegroundWindow($win)
  Start-Sleep -Seconds 3
  [void](Save-WindowShot $win '01-app-empty-light')
} else {
  Write-Warning "the application window never appeared (empty document)"
}
Stop-App

# --- The populated multi-tab document, light theme ---------------------
$p = Start-Process -PassThru -FilePath $appFull -ArgumentList '-nosession', "`"$codePath`"", "`"$docPath`"", "`"$tomlPath`""
$win = Find-AppWindow -ProcessId $p.Id
if ($win -ne [IntPtr]::Zero) {
  [void][NotepadAppVis]::SetForegroundWindow($win)
  Start-Sleep -Seconds 3
  [void](Save-WindowShot $win '02-app-code-tabs-light')
  # The editor's own find bar answers Ctrl+F the way the keystroke does.
  $shell = New-Object -ComObject WScript.Shell
  [void]$shell.AppActivate($p.Id)
  Start-Sleep -Milliseconds 600
  $shell.SendKeys('^f')
  Start-Sleep -Seconds 2
  [void](Save-WindowShot $win '03-app-find-bar-light')
} else {
  Write-Warning "the application window never appeared (populated documents)"
}
Stop-App

# --- The dark appearance ----------------------------------------------
Set-Theme 0
Start-Sleep -Milliseconds 800
$p = Start-Process -PassThru -FilePath $appFull -ArgumentList '-nosession', "`"$codePath`"", "`"$docPath`"", "`"$tomlPath`""
$win = Find-AppWindow -ProcessId $p.Id
if ($win -ne [IntPtr]::Zero) {
  [void][NotepadAppVis]::SetForegroundWindow($win)
  Start-Sleep -Seconds 3
  [void](Save-WindowShot $win '04-app-code-dark')
} else {
  Write-Warning "the application window never appeared (dark)"
}
Stop-App
Set-Theme 1
Write-Host "application capture complete"
