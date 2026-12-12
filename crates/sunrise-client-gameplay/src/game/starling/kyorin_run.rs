//! Interactive, local-only run. No CLI benchmark callback, remote server or report upload.
use super::*;
use std::sync::mpsc::{self, TryRecvError};
use sunrise_client::{
    benchmark::mobile::{self, Capture, Frame},
    hud::HudBatch,
    ui_theme::{Face, Ui},
};
use sunrise_core::geometry::Vec3;
use sunrise_gameplay_common::game::owner_link::{ControlRequest, OwnerRequest};
use winit::{
    event::{ElementState, MouseButton, TouchPhase, WindowEvent},
    keyboard::{Key, NamedKey},
};

#[path = "kyorin_route.rs"]
mod route;
const WORLD: &str = "kyorin-local-benchmark";
const TAG: &[u8] = b"Kyorin mobile benchmark v1\n";
type Outcome = mpsc::Receiver<(Vec<String>, Option<(bool, i32)>)>;

#[derive(Default)]
struct CancelPointer(Option<(f64, f64)>);

impl CancelPointer {
    fn pressed(&self, left_down: bool, [l, t, r, b]: [f32; 4]) -> bool {
        left_down
            && self
                .0
                .is_some_and(|(x, y)| (l..r).contains(&(x as f32)) && (t..b).contains(&(y as f32)))
    }
}

#[cfg(test)]
#[test]
fn cancel_requires_a_position_and_left_press_inside_the_drawn_button() {
    let area = [20., 80., 320., 120.];
    let mut pointer = CancelPointer::default();
    assert!(!pointer.pressed(true, area));
    pointer.0 = Some((20., 80.));
    assert!(pointer.pressed(true, area));
    assert!(!pointer.pressed(false, area));
    for position in [
        (19., 90.),
        (320., 90.),
        (24., 79.),
        (24., 120.),
        (f64::NAN, 90.),
    ] {
        pointer.0 = Some(position);
        assert!(!pointer.pressed(true, area));
    }
}

pub(super) struct Run {
    saves: PathBuf,
    folder: String,
    requested: Instant,
    started: Option<Instant>,
    capture: Capture,
    event: usize,
    replies: Vec<Outcome>,
    cancelled: bool,
    closing: bool,
    finished_ms: Option<u64>,
    device: Value,
    graphics: Value,
    button: [f32; 4],
    mouse_button: [f32; 4],
    pointer: CancelPointer,
    hud: Vec<String>,
    refreshed: Option<Instant>,
}

pub(in crate::game::client_side) fn temporary_world(folder: &str, dir: &Path) -> bool {
    let marker = dir.join(benchmark::MARKER);
    (folder == WORLD
        || folder
            .strip_prefix("kyorin-local-benchmark-")
            .is_some_and(|suffix| suffix.len() == 2 && suffix.bytes().all(|c| c.is_ascii_digit())))
        && dir.file_name().and_then(|n| n.to_str()) == Some(folder)
        && dir.symlink_metadata().is_ok_and(|m| m.is_dir())
        && marker
            .symlink_metadata()
            .is_ok_and(|m| m.is_file() && m.len() == TAG.len() as u64)
        && std::fs::read(marker).as_deref().ok() == Some(TAG)
}

fn cleanup(saves: &Path, folder: &str) -> Result<(), String> {
    let dir = saves.join(folder);
    if !saves.symlink_metadata().is_ok_and(|m| m.is_dir()) {
        return Err("invalid saves directory".into());
    }
    if !dir.try_exists().map_err(|e| e.to_string())? {
        return Ok(());
    }
    if !temporary_world(folder, &dir) {
        return Err("reserved world name already in use".into());
    }
    sunrise_client::title::world_management::delete(saves, folder).map_err(|e| e.to_string())
}

fn prepare(saves: &Path) -> Result<String, String> {
    use std::io::{ErrorKind, Write};
    std::fs::create_dir_all(saves).map_err(|e| e.to_string())?;
    if !saves.symlink_metadata().is_ok_and(|m| m.is_dir()) {
        return Err("invalid saves directory".into());
    }
    // A crash between mkdir and a complete marker leaves an unprovable directory.
    // Never adopt or erase it. Reserve a different name exclusively instead.
    for slot in 0..=99 {
        let folder = if slot == 0 {
            WORLD.to_owned()
        } else {
            format!("{WORLD}-{slot:02}")
        };
        let dir = saves.join(&folder);
        if temporary_world(&folder, &dir) {
            cleanup(saves, &folder)?;
        }
        match std::fs::create_dir(&dir) {
            Ok(()) => {}
            Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.to_string()),
        }
        let marker = dir.join(benchmark::MARKER);
        let mut file = std::fs::File::create_new(&marker).map_err(|e| e.to_string())?;
        if let Err(e) = file.write_all(TAG).and_then(|_| file.sync_all()) {
            drop(file);
            let _ = std::fs::remove_file(marker);
            let _ = std::fs::remove_dir(&dir);
            return Err(e.to_string());
        }
        return Ok(folder);
    }
    Err("no free benchmark world slot".into())
}

fn notice(key: &'static str) {
    super::super::diagnostics::benchmark_notice(key);
    #[cfg(target_os = "android")]
    crate::android::benchmark_message(&lang::get(key));
}
impl crate::game::ClientGame<'_> {
    pub(in crate::game) fn kyorin_benchmark_active(&self) -> bool {
        self.client.perf_lab.run.is_some()
    }
    pub(in crate::game) fn kyorin_benchmark_suspended(&mut self) {
        if let Some(run) = &mut self.client.perf_lab.run
            && !run.closing
        {
            run.cancelled = true;
        }
    }

    pub(in crate::game) fn kyorin_benchmark_input(&mut self, event: &WindowEvent) {
        let Some(run) = self.client.perf_lab.run.as_mut() else {
            return;
        };
        let [l, t, r, b] = run.button;
        run.cancelled |= match event {
            WindowEvent::CursorMoved { position, .. } => {
                run.pointer.0 = Some((position.x, position.y));
                false
            }
            WindowEvent::MouseInput { button, state, .. } => run.pointer.pressed(
                *button == MouseButton::Left && *state == ElementState::Pressed,
                run.mouse_button,
            ),
            WindowEvent::Touch(touch) if touch.phase == TouchPhase::Started => {
                (l..r).contains(&(touch.location.x as f32))
                    && (t..b).contains(&(touch.location.y as f32))
            }
            WindowEvent::KeyboardInput { event, .. } => matches!(
                event.logical_key,
                Key::Named(NamedKey::BrowserBack | NamedKey::Escape)
            ),
            WindowEvent::Focused(false) => true,
            _ => false,
        };
    }

    fn local_benchmark_world(&self, folder: &str) -> bool {
        self.client
            .integrated
            .as_ref()
            .is_some_and(|s| s.save_folder == folder && s.published().is_none())
    }

    pub(in crate::game) fn kyorin_bench_tick(&mut self) {
        if self
            .client
            .perf_lab
            .finishing
            .as_ref()
            .is_some_and(|h| h.is_finished())
        {
            let handle = self.client.perf_lab.finishing.take().unwrap();
            match handle.join() {
                Ok(Ok(true)) => {
                    #[cfg(target_os = "android")]
                    crate::android::show_benchmarks();
                }
                Ok(Ok(false)) => notice("kyorin.benchmark.cancelled"),
                result => {
                    log::warn!("Benchmark finalization: {result:?}");
                    notice("kyorin.benchmark.failed");
                }
            }
        }
        let Some(mut run) = self.client.perf_lab.run.take() else {
            if !mobile::take_request() {
                return;
            }
            if self.client.integrated.is_some()
                || self.client.integrated_starting.is_some()
                || self.client.perf_lab.calibration.is_some()
                || self.client.perf_lab.finishing.is_some()
                || self.client.title.0.is_none()
                || self.player.is_some()
                || self.client.pending_entry.0.is_some()
            {
                notice("kyorin.benchmark.leave");
                return;
            }
            if !self.res.rest_ready() || !self.client.focused {
                mobile::request();
                return;
            }
            if self.client.screen == Screen::Options
                && self
                    .handle_option_events(vec![sunrise_client::options_ui::Event::Close])
                    .is_err()
            {
                notice("kyorin.benchmark.failed");
                return;
            }
            let Ok(dir) = std::env::current_dir() else {
                notice("kyorin.benchmark.failed");
                return;
            };
            let saves = dir.join("saves");
            let folder = match prepare(&saves) {
                Ok(folder) => folder,
                Err(e) => {
                    log::warn!("Benchmark prepare: {e}");
                    notice("kyorin.benchmark.failed");
                    return;
                }
            };
            if let Err(e) = self.open_world(&folder, Some(WORLD), Some(benchmark::SEED), true, None)
            {
                log::warn!("Benchmark open: {e}");
                let _ = cleanup(&saves, &folder);
                notice("kyorin.benchmark.failed");
                return;
            }
            self.client.perf_lab.run = Some(Box::new(Run {
                saves,
                folder,
                requested: Instant::now(),
                started: None,
                capture: Capture::with_details(mobile::detail_enabled()),
                event: 0,
                replies: vec![],
                cancelled: false,
                closing: false,
                finished_ms: None,
                device: Value::Null,
                graphics: Value::Null,
                button: [0.; 4],
                mouse_button: [0.; 4],
                pointer: CancelPointer::default(),
                hud: vec![],
                refreshed: None,
            }));
            return;
        };
        self.client.last_input = Instant::now();
        // Android consumes physical mouse events before winit. Drain them here so a
        // click never reaches gameplay or replays on the title screen after the run.
        #[cfg(target_os = "android")]
        {
            use crate::android::MouseEvent;
            if self.client.captured {
                self.capture(false);
                run.pointer.0 = None;
            }
            for event in crate::android::take_mouse_events() {
                match event {
                    MouseEvent::Moved(x, y) => run.pointer.0 = Some((x, y)),
                    MouseEvent::Button(button, down) => {
                        run.cancelled |= run
                            .pointer
                            .pressed(button == MouseButton::Left && down, run.mouse_button);
                    }
                    _ => {}
                }
            }
        }
        if (self.client.integrated.is_some() && !self.local_benchmark_world(&run.folder))
            || self
                .client
                .integrated_starting
                .as_ref()
                .is_some_and(|s| s.folder != run.folder)
            || (self.client.integrated.is_none() && self.client.remote.is_some())
        {
            notice("kyorin.benchmark.failed");
            return;
        }
        if self.client.title.0.is_some()
            && self.client.integrated.is_none()
            && self.client.integrated_starting.is_none()
            && self.client.pending_entry.0.is_none()
        {
            if !run.closing {
                run.cancelled = true;
            }
            #[cfg(target_os = "android")]
            let version = crate::android::app_version()
                .map(|(v, _)| v)
                .unwrap_or_else(|| "unknown".into());
            #[cfg(not(target_os = "android"))]
            let version = String::from(env!("CARGO_PKG_VERSION"));
            match thread::Builder::new()
                .name("Kyorin benchmark archive".into())
                .spawn(move || {
                    cleanup(&run.saves, &run.folder)?;
                    if run.cancelled {
                        return Ok(false);
                    }
                    let elapsed = run.finished_ms.ok_or("benchmark did not complete")?;
                    run.capture
                        .save(&version, &run.device, &run.graphics, elapsed)?;
                    Ok(true)
                }) {
                Ok(h) => self.client.perf_lab.finishing = Some(h),
                Err(_) => notice("kyorin.benchmark.failed"),
            }
            return;
        }
        if !self.client.focused || self.system_sample().thermal_status.is_some_and(|s| s >= 4) {
            run.cancelled = true;
        }
        if !run.closing && self.local_benchmark_world(&run.folder) && self.client.title.0.is_none()
        {
            let ready = self.player.is_some()
                && !self.remote_loading()
                && !self.pause
                && self.client.screen == Screen::Playing;
            if run.started.is_none() && ready && !run.cancelled {
                run.device = self.perf_lab_device();
                #[cfg(target_os = "android")]
                {
                    run.device["model"] = json!(crate::android::benchmark_device());
                }
                run.graphics = self.perf_lab_setup();
                if let Some(o) = run.graphics.as_object_mut() {
                    o.remove("shader_profile");
                    if let Some(pack) = o.remove("shader_pack") {
                        o.insert(
                            "custom_shader".into(),
                            json!(pack.as_str().is_some_and(|p| !p.is_empty())),
                        );
                    }
                }
                let settings = &self.client.settings;
                // Take only the graphics serializer's fixed options, never optional pack names,
                // renderer failure notes, map servers or driver-specific paths.
                let saved = settings.sunrise.serialize();
                run.graphics["graphics_options"] = Value::Object(
                    saved
                        .lines()
                        .filter_map(|line| line.split_once(':'))
                        .take_while(|(k, _)| *k != "rayTracing")
                        .filter(|(k, _)| !matches!(*k, "pickedShaderPack" | "shadersProfile"))
                        .map(|(k, v)| (k.to_owned(), Value::String(v.to_owned())))
                        .collect(),
                );
                let g = &settings.sunrise;
                run.graphics["display"] = json!({
                    "fov":settings.fov,"view_bobbing":settings.view_bobbing,
                    "gamma":settings.gamma,"gui_scale":settings.gui_scale,
                    "entity_shadows":settings.entity_shadows,"cloud_range":settings.cloud_range,
                    "weather_radius":settings.weather_radius,"chunk_fade":settings.chunk_fade,
                    "cutout_leaves":settings.cutout_leaves,"improved_transparency":settings.improved_transparency,
                    "prioritize_chunk_updates":settings.prioritize_chunk_updates,
                    "dynamic_lights":settings.extras.dynamic_lights,"ray_tracing":g.ray_tracing,
                    "submit_thread":g.submit_thread,"mali_fast_terrain":g.mali_fast_terrain,
                    "android_multi_draw":g.android_multi_draw
                });
                run.started = Some(Instant::now());
            }
            if let Some(start) = run.started {
                run.cancelled |= self.pause || self.client.screen != Screen::Playing;
                let elapsed = start.elapsed().as_millis() as u64;
                let ms = u32::try_from(elapsed).unwrap_or(u32::MAX);
                let waiting = !run.replies.is_empty();
                let mut failed = false;
                run.replies.retain(|rx| match rx.try_recv() {
                    Ok((_, Some((true, _)))) => false,
                    Err(TryRecvError::Empty) => true,
                    _ => {
                        failed = true;
                        false
                    }
                });
                if failed {
                    log::warn!("Benchmark scene command failed (event {})", run.event);
                    run.cancelled = true;
                } else if waiting && run.replies.is_empty() {
                    run.capture.scene_replies_seen(ms);
                }
                if !run.cancelled
                    && run.replies.is_empty()
                    && let Some(&due) = route::EVENTS.get(run.event)
                    && ms >= due
                {
                    let server = self.client.integrated.as_ref().unwrap();
                    for command in route::commands(run.event) {
                        let (reply, rx) = mpsc::sync_channel(1);
                        if !server.tell(OwnerRequest::Control(ControlRequest::ConsoleCommand {
                            command,
                            reply,
                        })) {
                            run.cancelled = true;
                            break;
                        }
                        run.replies.push(rx);
                    }
                    if !run.cancelled {
                        run.capture
                            .scene_dispatched(due, ms, self.client.pending_uploads.0.len());
                    }
                    run.event += 1;
                }
                if ms >= mobile::DURATION_MS {
                    run.cancelled |= run.event != route::EVENTS.len() || !run.replies.is_empty();
                    run.finished_ms = Some(elapsed);
                    run.closing = true;
                }
            } else if run.requested.elapsed() > Duration::from_secs(120) {
                run.cancelled = true;
            }
            if run.closing || run.cancelled {
                run.closing = true;
                if let Err(e) = self.close_world() {
                    log::warn!("Benchmark close: {e}");
                    notice("kyorin.benchmark.failed");
                    return;
                }
            }
        }
        self.client.perf_lab.run = Some(run);
    }

    pub(in crate::game) fn kyorin_benchmark_camera(&mut self) {
        let Some(run) = self
            .client
            .perf_lab
            .run
            .as_ref()
            .filter(|r| !r.cancelled && !r.closing && self.local_benchmark_world(&r.folder))
        else {
            return;
        };
        let Some(start) = run.started else { return };
        let ms = start
            .elapsed()
            .as_millis()
            .min(u128::from(mobile::DURATION_MS - 1)) as u32;
        let ([x, y, z], yaw, pitch) = route::camera(ms);
        let at = Vec3::new(x, y, z);
        self.common.yaw = yaw;
        self.common.pitch = pitch;
        if let Some(player) = self.common.player.as_mut() {
            player.position = at;
            player.velocity = Vec3::new(0., 0., 0.);
            player.fall_distance = 0.;
            player.flying = true;
            self.common.previous_position = at;
            if let Some(run) = self.client.perf_lab.run.as_mut() {
                run.capture.record_camera(ms, || {
                    (
                        self.client.pending_uploads.0.len(),
                        self.client.streaming.terrain_loading(),
                    )
                });
            }
        }
    }

    pub(super) fn kyorin_bench_sample(
        &mut self,
        sample: Option<(f32, f32, Option<f32>)>,
        timing: mobile::RedrawTiming,
    ) {
        let Some((frame_ms, cpu_ms, gpu_ms)) = sample else {
            return;
        };
        let sys = self.system_sample();
        let Some(run) = self.client.perf_lab.run.as_mut() else {
            return;
        };
        let Some(start) = run.started else { return };
        let t_ms = start.elapsed().as_millis() as u32;
        let Some(stage) = mobile::stage(t_ms) else {
            return;
        };
        let renderer = self.client.renderer.0.as_ref();
        let frame = Frame {
            t_ms,
            stage: stage + 1,
            frame_ms,
            cpu_ms,
            gpu_ms,
            battery_c: sys.battery_celsius,
            thermal_status: sys.thermal_status,
            rss_mib: sys.rss_bytes.map(|n| n >> 20),
            section_draw_calls: renderer.map_or(0, |r| r.section_draw_calls as u64),
            mobs: self.common.entities.mobs.len(),
        };
        #[cfg(target_os = "android")]
        if let Some(log) = run.capture.detailed_thermal() {
            log.observe(
                start,
                t_ms,
                sys.sampled_at,
                sys.battery_celsius,
                sys.cpu_celsius,
                sys.thermal_status,
                crate::android::thermal_guard_observation(),
            );
        }
        if !run.capture.record_redraw(
            frame,
            timing,
            renderer.map(|r| r.last_wait.as_secs_f32() * 1000.),
            renderer.and_then(|r| r.benchmark_wait.phases()),
        ) {
            run.cancelled = true;
        }
    }

    pub(in crate::game) fn kyorin_benchmark_draw(&mut self, batch: &mut HudBatch) {
        let [left, top, ..] = self.hud_safe_insets(batch);
        let scale = batch.scale;
        let Some(run) = self.client.perf_lab.run.as_mut() else {
            return;
        };
        let mut ui = Ui::new(&self.client.gui.atlas, batch, (-1., -1.));
        let x = left * scale / ui.density + 8.;
        let y = top * scale / ui.density + 8.;
        let frames = run.capture.recent();
        if run
            .refreshed
            .is_none_or(|t| t.elapsed() >= Duration::from_millis(250))
        {
            run.refreshed = Some(Instant::now());
            if let Some(f) = frames.last() {
                let mut sorted = frames.iter().map(|f| f.frame_ms).collect::<Vec<_>>();
                sorted.sort_unstable_by(f32::total_cmp);
                let (fps, low) = mobile::sorted_frame_rates(&sorted);
                let num = |n: Option<f32>| n.map_or_else(|| "-".into(), |v| format!("{v:.1}"));
                let t = f.t_ms / 1000;
                let name = lang::get(&format!(
                    "kyorin.benchmark.{}",
                    mobile::STAGES[usize::from(f.stage - 1)]
                ));
                run.hud = vec![
                    format!("{}/5  {name}  {:02}:{:02} / 04:45", f.stage, t / 60, t % 60),
                    format!("{fps:.1} FPS   1% Low {low:.1}   {:.1} ms", f.frame_ms),
                    format!("CPU {:.1} ms    GPU {} ms", f.cpu_ms, num(f.gpu_ms)),
                    format!(
                        "{} °C   {}   {} MiB",
                        num(f.battery_c),
                        f.thermal_status
                            .map_or("-", sunrise_client::system_stats::thermal_name),
                        f.rss_mib.map_or_else(|| "-".into(), |n| n.to_string())
                    ),
                ];
            } else {
                run.hud = vec![lang::get("kyorin.benchmark.loading")];
            }
        }
        ui.fill(x, y, 318., 153., 0xc0000000);
        for (i, line) in run.hud.iter().enumerate() {
            ui.text(
                Face::Regular,
                15.,
                x + 9.,
                y + 6. + i as f32 * 19.,
                0xffffffff,
                line,
            );
        }
        for (i, f) in frames.iter().enumerate() {
            let h = (f.frame_ms * 0.45).clamp(1., 25.);
            ui.fill(x + 9. + i as f32 * 2.5, y + 108. - h, 2., h, 0xff85e9ad);
        }
        ui.fill(x + 5., y + 112., 308., 36., 0xff474747);
        ui.text(
            Face::Semibold,
            16.,
            x + 10.,
            y + 119.,
            0xffffffff,
            &lang::get("gui.cancel"),
        );
        run.mouse_button = [x + 5., y + 112., x + 313., y + 148.].map(|v| v * ui.density);
        run.button = [x, y + 110., x + 318., y + 153.].map(|v| v * ui.density);
        ui.finish();
    }
}
