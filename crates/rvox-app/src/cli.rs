//! Command-line definition (clap). The GUI and all headless commands live in
//! the one `rvox` binary.

use crate::update::UpdateCommand;
use clap::{Args, Parser, Subcommand};
use rvox_camera::StandardView;
use rvox_core::{Lighting, RenderMode};
use rvox_session::GpuBackend;
use std::path::PathBuf;
use std::str::FromStr;

/// Image size `WIDTHxHEIGHT`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ImageSize {
    pub width: u32,
    pub height: u32,
}

impl FromStr for ImageSize {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, String> {
        let t = s.trim().to_ascii_lowercase().replace(['*', ','], "x");
        let (w, h) = t.split_once('x').ok_or_else(|| format!("size must look like 1920x1080, got {s:?}"))?;
        let w: u32 = w.trim().parse().map_err(|_| format!("bad width in size {s:?}"))?;
        let h: u32 = h.trim().parse().map_err(|_| format!("bad height in size {s:?}"))?;
        if !(1..=16384).contains(&w) || !(1..=16384).contains(&h) {
            return Err(format!("size {s:?} out of range (1..16384 per side)"));
        }
        Ok(ImageSize { width: w, height: h })
    }
}

pub fn parse_size(s: &str) -> Result<ImageSize, String> {
    s.parse()
}

pub fn parse_mode(s: &str) -> Result<RenderMode, String> {
    match s.trim().to_ascii_lowercase().as_str() {
        "composite" | "comp" => Ok(RenderMode::Composite),
        "mip" | "max" => Ok(RenderMode::Mip),
        "minip" | "min" => Ok(RenderMode::MinIp),
        "average" | "avg" | "xray" => Ok(RenderMode::Average),
        "iso" | "isosurface" => Ok(RenderMode::Isosurface),
        _ => Err(format!("unknown mode {s:?} (use composite, mip, minip, average or iso)")),
    }
}

pub fn parse_view(s: &str) -> Result<StandardView, String> {
    match s.trim().to_ascii_lowercase().as_str() {
        "front" => Ok(StandardView::Front),
        "back" => Ok(StandardView::Back),
        "left" => Ok(StandardView::Left),
        "right" => Ok(StandardView::Right),
        "top" => Ok(StandardView::Top),
        "bottom" => Ok(StandardView::Bottom),
        "iso" | "isometric" => Ok(StandardView::Isometric),
        "slice" => Ok(StandardView::Slice),
        _ => Err(format!("unknown view {s:?} (front, back, left, right, top, bottom, iso, slice)")),
    }
}

pub fn parse_backend(s: &str) -> Result<GpuBackend, String> {
    match s.trim().to_ascii_lowercase().as_str() {
        "auto" => Ok(GpuBackend::Auto),
        "vulkan" | "vk" => Ok(GpuBackend::Vulkan),
        "dx12" | "d3d12" => Ok(GpuBackend::Dx12),
        _ => Err(format!("unknown backend {s:?} (auto, vulkan, dx12)")),
    }
}

/// Direction of the light in degrees, `AZIMUTH,ELEVATION` as in the Lighting controls.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LightAngles {
    /// Left or right, -180..180; 0 = from the viewer, positive = from the right.
    pub azimuth: f32,
    /// Down or up, -90..90; positive = from above.
    pub elevation: f32,
}

pub fn parse_light(s: &str) -> Result<LightAngles, String> {
    let bad = || format!("light must be AZIMUTH,ELEVATION in degrees (-180..180 and -90..90), e.g. -45,45, got {s:?}");
    let (a, e) = s.split_once(',').ok_or_else(bad)?;
    let azimuth: f32 = a.trim().parse().map_err(|_| bad())?;
    let elevation: f32 = e.trim().parse().map_err(|_| bad())?;
    if !(-180.0..=180.0).contains(&azimuth) || !(-90.0..=90.0).contains(&elevation) {
        return Err(bad());
    }
    Ok(LightAngles { azimuth, elevation })
}

pub fn parse_light_intensity(s: &str) -> Result<f32, String> {
    match s.trim().parse::<f32>() {
        Ok(v) if (0.0..=Lighting::MAX_INTENSITY).contains(&v) => Ok(v),
        _ => Err(format!("light intensity must be a number from 0 to {}, got {s:?}", Lighting::MAX_INTENSITY)),
    }
}

/// Options shared by every command that renders.
#[derive(Args, Debug, Clone, PartialEq)]
pub struct RenderArgs {
    /// Image size, e.g. 1920x1080.
    #[arg(long, value_parser = parse_size)]
    pub size: Option<ImageSize>,
    /// Render mode: composite, mip, minip, average, iso.
    #[arg(long, value_parser = parse_mode, default_value = "composite")]
    pub mode: RenderMode,
    /// Transfer-function preset name (see the transfer-function panel).
    #[arg(long)]
    pub preset: Option<String>,
    /// Standard view: front, back, left, right, top, bottom, iso, slice.
    #[arg(long, value_parser = parse_view)]
    pub view: Option<StandardView>,
    /// Light direction as AZIMUTH,ELEVATION in degrees, e.g. -45,45 (from above and the left).
    #[arg(long, value_parser = parse_light, value_name = "AZ,EL", allow_hyphen_values = true)]
    pub light: Option<LightAngles>,
    /// Brightness of the light, 0 to 3 (1 is the normal value).
    #[arg(long, value_parser = parse_light_intensity, value_name = "X")]
    pub light_intensity: Option<f32>,
}

/// Options shared by every command that loads a dataset.
#[derive(Args, Debug, Clone, PartialEq, Eq)]
pub struct LoadArgs {
    /// Fixed decimation step (1 = full resolution); default is automatic.
    #[arg(long)]
    pub step: Option<u32>,
    /// Do not read or write the on-disk volume cache.
    #[arg(long)]
    pub no_cache: bool,
}

#[derive(Subcommand, Debug, Clone, PartialEq)]
pub enum Command {
    /// Load a dataset, render one image and save it (no window).
    Render {
        /// Dataset folder, a slice file in it, or a volume file.
        path: PathBuf,
        /// Picture to write (.png, .tif, .jpg or .bmp).
        #[arg(long, short = 'o')]
        out: PathBuf,
        #[command(flatten)]
        render: RenderArgs,
        #[command(flatten)]
        load: LoadArgs,
    },
    /// Render a turntable movie (.mp4 = H.264, .avi = Motion JPEG; no window).
    Turntable {
        /// Dataset folder, a slice file in it, or a volume file.
        path: PathBuf,
        /// Movie to write (.mp4 or .avi).
        #[arg(long, short = 'o')]
        out: PathBuf,
        /// Duration of one full turn in seconds.
        #[arg(long, default_value_t = 6.0)]
        seconds: f32,
        /// Frames per second of the movie.
        #[arg(long, default_value_t = 30.0)]
        fps: f32,
        #[command(flatten)]
        render: RenderArgs,
        #[command(flatten)]
        load: LoadArgs,
    },
    /// Print dataset information and load statistics.
    Info {
        /// Dataset folder, a slice file in it, or a volume file.
        path: PathBuf,
        #[command(flatten)]
        load: LoadArgs,
    },
    /// Print the GPU / system diagnostics report.
    Diagnostics {
        /// Also measure the speed of the graphics card and the processor (synthetic data,
        /// less than a minute).
        #[arg(long)]
        benchmark: bool,
        /// Graphics API: auto, vulkan, dx12 (default: from the settings file).
        #[arg(long, value_parser = parse_backend)]
        backend: Option<GpuBackend>,
    },
    /// Play an exported MP4 movie in the default web browser.
    Play {
        /// The MP4 movie to play.
        movie: PathBuf,
        /// Only write the player page and print its path.
        #[arg(long)]
        no_open: bool,
    },
    /// Draw numbered callouts, arrows and notes on a screenshot (no window).
    Annotate {
        /// The picture to annotate.
        input: PathBuf,
        /// JSON file naming the controls to point at (see docs/dev/tour-scripting.md).
        #[arg(long)]
        spec: PathBuf,
        #[arg(long, short = 'o')]
        out: PathBuf,
    },
    /// Put two pictures side by side (or stacked) with labels and an arrow (no window).
    Compose {
        a: PathBuf,
        b: PathBuf,
        #[arg(long, short = 'o')]
        out: PathBuf,
        /// Two texts, e.g. --labels Before After.
        #[arg(long, num_args = 2, value_names = ["FIRST", "SECOND"])]
        labels: Option<Vec<String>>,
        /// Draw an arrow from the first to the second picture.
        #[arg(long)]
        arrow: bool,
    },
    /// Look for a new version, install it, or go back to the version before (no window).
    Update {
        #[command(subcommand)]
        action: UpdateCommand,
    },
    /// Render the built-in phantom volume (works without any dataset).
    Demo {
        #[arg(long, short = 'o')]
        out: PathBuf,
        #[command(flatten)]
        render: RenderArgs,
    },
}

/// `rvox [PATH]` starts the GUI; the subcommands run headless.
#[derive(Parser, Debug, Clone, PartialEq)]
#[command(name = "rvox", version, about = "RVox: fast GPU volume viewer for CT slice stacks", args_conflicts_with_subcommands = true)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Option<Command>,
    /// Dataset folder, slice file, volume file or project (*.json) to open.
    pub path: Option<PathBuf>,
    /// Graphics API: auto, vulkan, dx12 (default: from the settings file).
    #[arg(long, value_parser = parse_backend)]
    pub backend: Option<GpuBackend>,
    /// Debug: save a screenshot of the window after loading, then exit.
    #[arg(long, value_name = "PNG", hide = true)]
    pub screenshot_and_exit: Option<PathBuf>,
    /// Debug: open these windows at start (slices = open the Slice tab, diagnostics, export, about, log).
    #[arg(long, hide = true, value_delimiter = ',')]
    pub show: Vec<String>,
    /// Debug: open the built-in phantom (N^3 voxels) instead of a dataset.
    #[arg(long, value_name = "N", hide = true)]
    pub phantom: Option<u32>,
    /// Debug: start with one clip-box face moved and highlighted, e.g. `z:max:0.55`.
    #[arg(long, value_name = "AXIS:SIDE:POS", hide = true)]
    pub carve: Option<String>,
    /// Debug: force all side-panel sections `open` or `closed` (default: remembered state).
    #[arg(long, value_name = "open|closed|default", hide = true)]
    pub sections: Option<String>,
    /// Debug: start on this tab, `3d` or `slice`.
    #[arg(long, value_name = "3d|slice", hide = true)]
    pub tab: Option<String>,
    /// Debug: start the Slice tab on this plane, `xy`, `xz`, `yz`, or `ortho` (all three).
    #[arg(long, value_name = "xy|xz|yz|ortho", hide = true)]
    pub plane: Option<String>,
    /// Debug: once the volume is loaded, add demo measurements (four on the middle XY slice,
    /// one on the middle XZ and one on the middle YZ slice).
    #[arg(long, hide = true)]
    pub demo_measurements: bool,
    /// Debug: start the measurement list in this view, `all` or `bylabel`.
    #[arg(long, value_name = "all|bylabel", hide = true)]
    pub measure_view: Option<String>,
    /// Debug: start the orthogonal views with the crosshair at this voxel, `x,y,z`.
    #[arg(long, value_name = "X,Y,Z", hide = true)]
    pub cross: Option<String>,
    /// Debug: show the tooltip of this help topic as if the pointer rested on its control, e.g. `render.quality`.
    #[arg(long, value_name = "TOPIC-ID", hide = true)]
    pub hover: Option<String>,
    /// Run a tour script: the application is driven by injected mouse and keyboard events.
    #[arg(long, value_name = "SCRIPT")]
    pub tour: Option<PathBuf>,
    /// Folder for the pictures, data and videos a tour writes (default: `tour-out`).
    #[arg(long, value_name = "DIR", requires = "tour")]
    pub tour_out: Option<PathBuf>,
    /// Longest time of a tour in seconds; the program then stops with an error, also when its
    /// window does not react. 0: no limit.
    #[arg(long, value_name = "SECONDS", requires = "tour", default_value_t = crate::app::tour::watchdog::DEFAULT_TIMEOUT)]
    pub tour_timeout: u64,
    /// Only parse and validate the tour script, then exit (no window).
    #[arg(long, requires = "tour")]
    pub tour_check: bool,
    /// Debug: while recording, also save every n-th video frame as PNG in `<tour-out>/frames`.
    #[arg(long, value_name = "N", hide = true, requires = "tour")]
    pub tour_frames: Option<u64>,
}

/// `x,y,z` voxel indices for the debug `--cross` flag.
pub fn parse_cross(s: &str) -> Option<[u32; 3]> {
    let v: Vec<u32> = s.split(',').map(|t| t.trim().parse().ok()).collect::<Option<_>>()?;
    <[u32; 3]>::try_from(v).ok()
}

impl Cli {
    pub fn parse_from_args<I, T>(args: I) -> Result<Cli, clap::Error>
    where
        I: IntoIterator<Item = T>,
        T: Into<std::ffi::OsString> + Clone,
    {
        <Cli as Parser>::try_parse_from(args)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(args: &[&str]) -> Result<Cli, clap::Error> {
        Cli::parse_from_args(std::iter::once("rvox").chain(args.iter().copied()))
    }

    #[test]
    fn gui_with_and_without_path() {
        assert_eq!(p(&[]).unwrap().path, None);
        let c = p(&["D:/scans/sample"]).unwrap();
        assert_eq!(c.path, Some(PathBuf::from("D:/scans/sample")));
        assert!(c.command.is_none());
    }

    #[test]
    fn render_command() {
        let c = p(&["render", "data", "--out", "a.png", "--size", "800x600", "--mode", "mip", "--preset", "Bone", "--view", "iso", "--step", "2", "--no-cache"]).unwrap();
        match c.command.unwrap() {
            Command::Render { path, out, render, load } => {
                assert_eq!(path, PathBuf::from("data"));
                assert_eq!(out, PathBuf::from("a.png"));
                assert_eq!(render.size, Some(ImageSize { width: 800, height: 600 }));
                assert_eq!(render.mode, RenderMode::Mip);
                assert_eq!(render.preset.as_deref(), Some("Bone"));
                assert_eq!(render.view, Some(StandardView::Isometric));
                assert_eq!(load, LoadArgs { step: Some(2), no_cache: true });
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn other_commands_and_errors() {
        assert_eq!(p(&["diagnostics"]).unwrap().command, Some(Command::Diagnostics { benchmark: false, backend: None }));
        assert_eq!(
            p(&["diagnostics", "--benchmark", "--backend", "dx12"]).unwrap().command,
            Some(Command::Diagnostics { benchmark: true, backend: Some(GpuBackend::Dx12) })
        );
        assert!(matches!(p(&["info", "x"]).unwrap().command, Some(Command::Info { .. })));
        let t = p(&["turntable", "x", "--out", "m.avi", "--seconds", "3", "--fps", "24"]).unwrap();
        assert!(matches!(t.command, Some(Command::Turntable { seconds, fps, .. }) if seconds == 3.0 && fps == 24.0));
        assert!(matches!(p(&["demo", "--out", "d.png"]).unwrap().command, Some(Command::Demo { .. })));
        assert!(p(&["render", "x"]).is_err(), "--out is required");
        assert!(p(&["render", "x", "--out", "a.png", "--size", "big"]).is_err());
        assert!(p(&["render", "x", "--out", "a.png", "--mode", "xyz"]).is_err());
        assert_eq!(p(&["--backend", "dx12"]).unwrap().backend, Some(GpuBackend::Dx12));
    }

    #[test]
    fn update_commands() {
        for (word, action) in [("check", UpdateCommand::Check), ("install", UpdateCommand::Install), ("revert", UpdateCommand::Revert), ("status", UpdateCommand::Status)] {
            assert_eq!(p(&["update", word]).unwrap().command, Some(Command::Update { action }));
        }
        assert!(p(&["update"]).is_err());
        assert!(p(&["update", "now"]).is_err());
        // "Restart now" passes the dataset after "--", so any name is a path.
        let c = p(&["--", "update"]).unwrap();
        assert_eq!((c.command, c.path), (None, Some(PathBuf::from("update"))));
    }

    #[test]
    fn debug_flags_for_the_slice_tab() {
        let c = p(&["--phantom", "64", "--tab", "slice", "--plane", "xz", "--demo-measurements"]).unwrap();
        assert_eq!((c.tab.as_deref(), c.plane.as_deref(), c.demo_measurements), (Some("slice"), Some("xz"), true));
        let c = p(&[]).unwrap();
        assert_eq!((c.tab, c.plane, c.demo_measurements, c.cross), (None, None, false, None));
        let c = p(&["--plane", "ortho", "--cross", "10,20,30"]).unwrap();
        assert_eq!((c.plane.as_deref(), c.cross.as_deref()), (Some("ortho"), Some("10,20,30")));
        assert_eq!(parse_cross("10, 20,30"), Some([10, 20, 30]));
        assert_eq!(parse_cross("10,20"), None);
        assert_eq!(parse_cross("a,b,c"), None);
    }

    #[test]
    fn light_options() {
        let c = p(&["render", "x", "--out", "a.png", "--light", "-45,30", "--light-intensity", "1.5"]).unwrap();
        let Some(Command::Render { render, .. }) = c.command else { panic!("not a render command") };
        assert_eq!(render.light, Some(LightAngles { azimuth: -45.0, elevation: 30.0 }));
        assert_eq!(render.light_intensity, Some(1.5));
        let c = p(&["demo", "--out", "d.png"]).unwrap();
        let Some(Command::Demo { render, .. }) = c.command else { panic!("not a demo command") };
        assert_eq!((render.light, render.light_intensity), (None, None));
        for bad in ["45", "a,b", "200,0", "0,91", "nan,0", "1,2,3"] {
            assert!(parse_light(bad).is_err(), "{bad}");
        }
        for bad in ["-1", "3.5", "nan", "x"] {
            assert!(parse_light_intensity(bad).is_err(), "{bad}");
        }
        assert_eq!(parse_light_intensity("0"), Ok(0.0));
    }

    #[test]
    fn size_parsing() {
        assert_eq!("1920X1080".parse::<ImageSize>().unwrap(), ImageSize { width: 1920, height: 1080 });
        assert!("0x10".parse::<ImageSize>().is_err());
        assert!("100".parse::<ImageSize>().is_err());
    }
}
