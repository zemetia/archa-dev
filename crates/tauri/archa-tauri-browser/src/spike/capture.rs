//! Real screen capture (what the person sees, native views included) through PowerShell + System.Drawing, so the
//! harness needs no `unsafe` of its own. Windows only; elsewhere it reports an error.

use std::path::Path;
use std::process::Command;

/// A pixel position on the screen.
#[derive(Clone, Copy, Debug)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    /// Close enough to `other` to be "the same colour" after compression and colour management.
    #[must_use]
    pub fn near(self, other: Rgb) -> bool {
        let d = |a: u8, b: u8| a.abs_diff(b) <= 24;
        d(self.0, other.0) && d(self.1, other.1) && d(self.2, other.2)
    }
}

const SCRIPT: &str = r#"
param([string]$Path, [int]$X, [int]$Y, [int]$W, [int]$H, [string]$Points)
Add-Type -AssemblyName System.Drawing
Add-Type -TypeDefinition 'using System.Runtime.InteropServices; public static class Dpi { [DllImport("user32.dll")] public static extern bool SetProcessDPIAware(); }'
[void][Dpi]::SetProcessDPIAware()
$bmp = New-Object System.Drawing.Bitmap($W, $H)
$g = [System.Drawing.Graphics]::FromImage($bmp)
$g.CopyFromScreen($X, $Y, 0, 0, $bmp.Size)
if ($Path) { $bmp.Save($Path, [System.Drawing.Imaging.ImageFormat]::Png) }
foreach ($p in $Points.Split(';')) {
  if (-not $p) { continue }
  $xy = $p.Split(',')
  $c = $bmp.GetPixel([int]$xy[0], [int]$xy[1])
  Write-Output ("{0},{1},{2}" -f $c.R, $c.G, $c.B)
}
$g.Dispose(); $bmp.Dispose()
"#;

/// Captures the screen rectangle (`x`, `y`, `w`, `h` in physical pixels), optionally saves it as PNG and returns the
/// colour at each of `points` (offsets inside the rectangle).
pub fn screen(
    save_as: Option<&Path>,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    points: &[Point],
) -> Result<Vec<Rgb>, String> {
    let script_path = std::env::temp_dir().join("archa-spike-capture.ps1");
    std::fs::write(&script_path, SCRIPT).map_err(|e| e.to_string())?;
    let points_arg = points
        .iter()
        .map(|p| format!("{},{}", p.x, p.y))
        .collect::<Vec<_>>()
        .join(";");
    let output = Command::new("powershell")
        .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"])
        .arg(&script_path)
        .arg("-Path")
        .arg(save_as.map(|p| p.display().to_string()).unwrap_or_default())
        .args(["-X", &x.to_string(), "-Y", &y.to_string()])
        .args(["-W", &w.to_string(), "-H", &h.to_string()])
        .arg("-Points")
        .arg(&points_arg)
        .output()
        .map_err(|e| format!("could not run powershell: {e}"))?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).into_owned());
    }
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|line| {
            let parts: Vec<u8> = line
                .trim()
                .split(',')
                .filter_map(|n| n.parse().ok())
                .collect();
            match parts.as_slice() {
                [r, g, b] => Ok(Rgb(*r, *g, *b)),
                _ => Err(format!("unexpected pixel line: {line}")),
            }
        })
        .collect()
}
