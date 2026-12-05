//! Local development integration for the real desktop launcher.
use artcraft_launcher_ui_egui::LauncherUi;
use rust_ui_live_core::{Document, EditSession, Frame, FrameMeta, LiveFile, Runtime, Schema};
use std::{
    collections::BTreeMap,
    fs::{self, File},
    path::PathBuf,
    process::{Command, Stdio},
    sync::{
        Arc,
        atomic::Ordering,
        mpsc::{self, Receiver, Sender},
    },
    time::{SystemTime, UNIX_EPOCH},
};

pub fn source_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

pub fn settings_path() -> PathBuf {
    source_root().join(".local").join("live-ui-profile").join("app.ron")
}

/// The installed test executable starts its own source session when opened normally.
pub fn bootstrap() -> Result<bool, String> {
    if std::env::args_os().len() > 1 {
        return Ok(false);
    }
    let tool = std::env::var_os("RUST_UI_LIVE_DX")
        .or_else(|| option_env!("RUST_UI_LIVE_DX").map(Into::into))
        .map(PathBuf::from)
        .ok_or("The development build has no configured patch tool")?;
    if !tool.is_file() {
        return Err("The configured patch tool is missing".into());
    }
    let root = dunce::canonicalize(source_root()).map_err(|e| e.to_string())?;
    // Reopening TEST BUILD should focus the existing native session rather than
    // start another compiler. The ordinary single-instance path handles showing it.
    let previous = fs::read(root.join(".local").join("live-ui-last-session.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
        .and_then(|value| value["run"].as_str().map(PathBuf::from))
        .and_then(|path| dunce::canonicalize(path).ok());
    if let Some(run) = previous
        && run.starts_with(root.join(".local").join("live-ui-runs"))
        && rust_ui_live_core::call(&run.join("session.json"), rust_ui_live_core::Operation::Inspect, None, BTreeMap::new())
            .is_ok_and(|reply| reply.ok)
    {
        return Ok(false);
    }
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).map_err(|e| e.to_string())?.as_nanos();
    let run = root.join(".local").join("live-ui-runs").join(format!("{stamp}-{}", std::process::id()));
    fs::create_dir_all(&run).map_err(|e| e.to_string())?;
    let log = File::create(run.join("hotpatch.log")).map_err(|e| e.to_string())?;
    let error = File::create(run.join("hotpatch.err.log")).map_err(|e| e.to_string())?;
    let session = run.join("session.json");
    if session.to_string_lossy().chars().any(char::is_whitespace) {
        return Err("This patch tool requires a session path without whitespace".into());
    }
    let mut command = Command::new(&tool);
    command
        .current_dir(&root)
        .args([
            "serve",
            "--hot-patch",
            "--windows",
            "--interactive=false",
            "--locked",
            "--offline",
            "-p",
            "artcraft-launcher",
            "--bin",
            "artcraft-launcher",
            "--features",
            "live-ui-hotpatch",
            "--session-cache-dir",
        ])
        .arg(run.join("cache"))
        .arg(format!("--args=--ui-live-session {}", session.display()))
        .env("CARGO_BUILD_JOBS", "8")
        .env("CARGO_TARGET_DIR", root.join(".local").join("hotpatch-target"))
        .env("RUST_UI_LIVE_DX", &tool)
        .stdout(Stdio::from(log))
        .stderr(Stdio::from(error));
    if let Some(catalog) = option_env!("ARTCRAFT_CATALOG_DIR") {
        command.env("ARTCRAFT_CATALOG_DIR", catalog);
    }
    if let Some(commit) = option_env!("RUST_UI_LIVE_SOURCE_COMMIT") {
        command.env("RUST_UI_LIVE_SOURCE_COMMIT", commit);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    let child = command.spawn().map_err(|e| format!("Cannot start source hot-patching: {e}"))?;
    let info = serde_json::json!({"source":root,"run":run,"runner_pid":child.id(),"mode":"source hot-patching"});
    fs::write(root.join(".local").join("live-ui-last-session.json"), serde_json::to_vec_pretty(&info).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    Ok(true)
}

/// Preserve native hit testing without fitting a restored split-screen window to its monitor.
pub fn before_ui(ctx: &egui::Context, frame: &eframe::Frame) {
    #[cfg(windows)]
    craft_ui::runtime::windows::route_root(ctx, || craft_window::native::NativeWindow::of_handle(frame));
    #[cfg(not(windows))]
    let _ = (ctx, frame);
}

pub struct LiveSession {
    runtime: Runtime,
    captured_patch: Option<u64>,
    frames_tx: Sender<(Frame, FrameMeta)>,
    frames_rx: Receiver<(Frame, FrameMeta)>,
}

impl LiveSession {
    pub fn start(ctx: &egui::Context) -> Result<Option<Self>, String> {
        let mut args = std::env::args_os().skip(1);
        let mut path = None;
        while let Some(arg) = args.next() {
            if arg == "--ui-live-session" {
                path = args.next().map(PathBuf::from);
                break;
            }
        }
        let Some(path) = path else { return Ok(None) };
        let parent = path.parent().ok_or("Session has no directory")?;
        let config = parent.join("host.json");
        // The document is empty: this integration observes real Rust patches, not presentation overrides.
        let baseline = Document { schema_version: 1, values: BTreeMap::new() };
        if !config.exists() {
            fs::write(&config, serde_json::to_vec(&baseline).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        }
        let file = LiveFile::new(config, Schema { schema_version: 1, properties: vec![] }, baseline)?;
        let repaint = ctx.clone();
        let runtime = Runtime::start(EditSession::new(file), false, Some(path), move || repaint.request_repaint())?;
        let patches = runtime.patch_counter();
        let repaint = ctx.clone();
        dioxus_devtools::connect_subsecond();
        subsecond::register_handler(Arc::new(move || {
            patches.fetch_add(1, Ordering::Relaxed);
            repaint.request_repaint();
        }));
        let (frames_tx, frames_rx) = mpsc::channel();
        Ok(Some(Self { runtime, captured_patch: None, frames_tx, frames_rx }))
    }

    pub fn closing(&self) -> bool {
        self.runtime.close_requested()
    }

    pub fn observe(&mut self, ui: &LauncherUi, ctx: &egui::Context) {
        let patch = self.runtime.patch_counter().load(Ordering::Relaxed);
        let window = ctx.input(|input| {
            let viewport = input.viewport();
            let bounds = |rect: egui::Rect| [rect.min.x, rect.min.y, rect.width(), rect.height()];
            serde_json::json!({
                "inner_rect":viewport.inner_rect.map(bounds),
                "outer_rect":viewport.outer_rect.map(bounds),
                "maximized":viewport.maximized,
                "native_pixels_per_point":viewport.native_pixels_per_point
            })
        });
        self.runtime.record_observation(serde_json::json!({
            "kind":"native_launcher_ui_pass", "pid":std::process::id(),
            "version":env!("CARGO_PKG_VERSION"), "source":source_root(),
            "source_commit":option_env!("RUST_UI_LIVE_SOURCE_COMMIT"),
            "view":ui.settings.view, "icon_size":ui.settings.icon_size,
            "window":window, "patches":patch,
            "code_marker":ctx.data(|data| data.get_temp::<u64>(egui::Id::unique("rust-ui-live-code-marker"))),
            "font_marker":ctx.data(|data| data.get_temp::<u64>(egui::Id::unique("rust-ui-live-font-marker"))),
            "capabilities":{"runtime_properties":false,"code_patching":true,"frame_capture":true}
        }));
        self.capture(ctx, patch);
    }

    fn capture(&mut self, ctx: &egui::Context, patch: u64) {
        for (frame, meta) in self.frames_rx.try_iter() {
            self.runtime.record_frame(frame, meta);
        }
        let requested = self.runtime.take_capture_request();
        if self.captured_patch == Some(patch) && !requested {
            return;
        }
        let reason = if requested {
            "request"
        } else if self.captured_patch.is_none() {
            "startup"
        } else {
            "patch"
        };
        self.captured_patch = Some(patch);
        let meta = FrameMeta { ui_revision: 0, patch, reason: reason.into() };
        let frames = self.frames_tx.clone();
        let repaint = ctx.clone();
        ctx.request_screenshot(move |image| {
            if let Ok(frame) = Frame::new(image.size[0] as u32, image.size[1] as u32, image.as_raw().to_vec()) {
                let _ = frames.send((frame, meta));
                repaint.request_repaint();
            }
        });
        ctx.request_repaint();
    }
}
