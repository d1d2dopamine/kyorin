//! A native Rust installer and version screen, sharing the game's Vulkan renderer.
use crate::ha_launcher::catalog::{Catalog, Page};
use crate::ha_launcher::game::{self, Renderer};
use crate::ha_launcher::skin_head::AvatarHead as _;
#[path = "chooser.rs"]
mod chooser;
#[path = "feedback.rs"]
mod feedback;
#[path = "launcher_gesture.rs"]
mod gesture;
#[path = "login.rs"]
mod login;
#[path = "launcher_pacing.rs"]
mod pacing;
#[path = "launcher_pages.rs"]
mod pages;
#[path = "launcher_result.rs"]
mod task_result;
#[path = "wardrobe.rs"]
mod wardrobe;
use crate::ha_launcher::client::{
    Result,
    hud::{HudAtlas, HudBatch},
    ui_theme::{Face, Ui},
};
use std::{
    path::PathBuf,
    sync::{Arc, Mutex, mpsc},
    time::{Duration, Instant},
};
use winit::{
    application::ApplicationHandler,
    event::{DeviceEvent, DeviceId, ElementState, MouseButton, TouchPhase, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow},
    window::{Window, WindowId},
};

pub(super) struct Launcher {
    home: PathBuf,
    app_version: String,
    controller_edges: crate::ha_launcher::client::gamepad::Edges,
    controller_repeat: Option<(crate::ha_launcher::client::gamepad::Button, Instant, bool)>,
    window: Option<Arc<Window>>,
    renderer: Option<Renderer>,
    gui: Option<game::UiResources>,
    gui_loader: Option<std::thread::JoinHandle<std::result::Result<game::UiResources, String>>>,
    pub(super) audio: Option<crate::ha_launcher::client::audio::Audio>,
    last_cue: Option<Instant>,
    cursor: (f64, f64),
    mouse_down: bool,
    unfocused: bool,
    frame_clock: pacing::FrameClock,
    feedback: Option<(pages::Action, Instant)>,
    install: Arc<Mutex<crate::ha_launcher::client::official_install::InstallProgress>>,
    install_paused: Arc<std::sync::atomic::AtomicBool>,
    install_cancelled: Arc<std::sync::atomic::AtomicBool>,
    install_transfer: crate::ha_launcher::catalog::TransferTracker,
    pub(super) anim: pages::AnimState,
    pub(super) control_editor: Option<crate::ha_launcher::client::touch::TouchControls>,
    worker: Option<mpsc::Receiver<std::result::Result<(), String>>>,
    error: Option<String>,
    catalog: Catalog,
    targets: Vec<([f32; 4], pages::Action)>,
    list_targets: Vec<([f32; 4], pages::Action)>,
    list_view: Option<[f32; 3]>,
    pending_focus: Option<pages::Action>,
    drag: Option<gesture::Drag>,
    primary_touch: Option<u64>,
    chooser: Option<chooser::Chooser>,
    exit_confirmation: bool,
    setup_destination_open: bool,
    login: login::Login,
    wardrobe: wardrobe::Wardrobe,
    pub(super) launching: bool,
    pub(super) launch_pending_tick: bool,
    pub(super) benchmark_pending: bool,
    diagnostic_details: bool,
    pub(super) diagnostics_modal_open: bool,
    focus: Option<usize>,
    diagnostic_export: Option<mpsc::Receiver<std::result::Result<String, String>>>,
    /// Kyorin: event-driven redraw flag (0% idle GPU/CPU when nothing animates).
    pub(super) dirty: bool,
    pub(super) cached_settings: Option<(
        PathBuf,
        Instant,
        crate::ha_launcher::client::settings::Settings,
        crate::ha_launcher::client::touch::Settings,
    )>,
    pub(super) cached_diag_modal: Option<(Instant, String, String)>,
    pub(super) shader_crash: Option<crate::ha_launcher::kyorin_tools::ShaderCrashInfo>,
    // Home shows the latest local save, not a promise to resume an exact session.
    save_profile: Option<u32>,
    save_scan: Option<mpsc::Receiver<std::result::Result<Option<String>, String>>>,
    latest_save: Option<String>,
    pub(super) worlds_cache: Vec<crate::ha_launcher::kyorin_tools::WorldSummary>,
    pub(super) backup_export: Option<mpsc::Receiver<std::result::Result<(String, String), String>>>,
    update_check: Option<
        mpsc::Receiver<std::result::Result<Option<crate::starling_releases::Update>, String>>,
    >,
    pub(super) available_update: Option<crate::starling_releases::Update>,
    pub(super) update_download: Option<mpsc::Receiver<std::result::Result<String, String>>>,
    pub(super) health_line: String,
    last_health_at: Option<Instant>,
}

impl Launcher {
    pub(super) fn refresh_wardrobe_account(&mut self) {
        if self.catalog.page == Page::Skins {
            self.catalog.scroll = 0.0;
        }
        // The header shows this appearance even when another page is open.
        self.wardrobe.open(
            &self.catalog.config.name,
            &self.catalog.config.microsoft_client_id,
        );
    }

    fn edit_text(&mut self, output: crate::ha_launcher::client::osk::Output) {
        if let Some(tc) = &mut self.control_editor
            && crate::ha_launcher::client::touch_ui::apply_editor_or_preset_output(
                tc.editor.as_mut(),
                None,
                &output,
            )
        {
            let game_home = self.catalog.config.game_home(&self.home);
            let _ = tc.settings.save_to(&game_home.join("sunrise-touch.json"));
            if crate::ha_launcher::client::touch_ui::output_dismisses(&output) {
                crate::ha_launcher::platform::hide();
            }
            return;
        }
        // A late IME commit after Back must not fall through to Catalog's
        // default search field. Android Back is a dismissal, not a submission.
        if self.catalog.editing.is_none() {
            return;
        }
        if matches!(output, crate::ha_launcher::client::osk::Output::Close) {
            self.catalog.editing = None;
            crate::ha_launcher::platform::hide();
            self.cancel_launcher_pointer();
            return;
        }
        if self.login.edit(self.catalog.editing, &output) {
            if matches!(output, crate::ha_launcher::client::osk::Output::Enter) {
                self.catalog.editing = None;
                crate::ha_launcher::platform::hide();
            }
        } else {
            self.catalog.edit(output, &self.home);
        }
    }

    pub(super) fn new(home: PathBuf) -> Self {
        // Upgrade existing installations and pre-verify structure transforms in the background
        // so pressing Play launches immediately without main-thread I/O stalls.
        let cleanup_home = home.clone();
        std::thread::spawn(move || {
            if let Err(error) =
                crate::ha_launcher::client::official_install::cleanup_completed_downloads(
                    &cleanup_home,
                )
            {
                log::warn!("Could not clean completed Minecraft downloads: {error}");
            }
            if crate::ha_launcher::client::official_install::ready(&cleanup_home) {
                let _ = crate::ha_launcher::client::android_resources::repair_structure_transforms(
                    &cleanup_home.join("engine-data.zip"),
                    &cleanup_home
                        .join(".local/sunrise-client")
                        .join(sunrise_core::VANILLA_VERSION),
                );
            }
        });
        let mut catalog = Catalog::new(&home);
        if crate::ha_launcher::diagnostics::previous_unclean(&home) {
            catalog.status = crate::ha_launcher::diagnostics::summary(&home);
        }
        crate::ha_launcher::client::android_runtime::graphics_startup::configure(home.clone());
        // Vulkan compatibility is Vulkan too (only OpenGL ES opens another API), so a driver that
        // died opening it goes to OpenGL ES.
        if crate::ha_launcher::client::android_runtime::graphics_startup::recover(&home)
            && catalog.config.renderer != crate::ha_launcher::catalog::RendererMode::OpenGl
        {
            catalog.config.renderer = crate::ha_launcher::catalog::RendererMode::OpenGl;
            if let Err(error) = catalog.config.save(&home) {
                log::warn!("Could not save graphics recovery choice: {error}");
            }
            catalog.status = "Kyorin closed in the graphics driver last time. Using OpenGL ES; you can change Rendering mode in Settings.".into();
        }
        crate::ha_launcher::configure_input_mode(catalog.config.input_host);
        crate::ha_launcher::client::ui_theme::set_ui_scale_percent(catalog.config.ui_scale_percent);
        crate::ha_launcher::client::ui_theme::motion::set_launcher_animations_disabled(
            catalog.config.disable_launcher_animations,
        );
        crate::ha_launcher::client::ui_theme::motion::set_game_animations_disabled(
            catalog.config.disable_game_animations,
        );
        // First run: ensure independent MCPE and GoyControl storage directories exist,
        // and initialize MCPE Controls as the default active control system on fresh installs.
        let game_home = catalog.config.game_home(&home);
        crate::ha_launcher::client::touch::Settings::ensure_system_storage(
            &game_home,
            crate::ha_launcher::client::touch::ControlStyle::Mcpe,
        );
        crate::ha_launcher::client::touch::Settings::ensure_system_storage(
            &game_home,
            crate::ha_launcher::client::touch::ControlStyle::GoyControl,
        );
        let touch_file = game_home.join("sunrise-touch.json");
        if !touch_file.exists() {
            let touch = crate::ha_launcher::client::touch::Settings::default_mcpe();
            if let Some(dir) = touch_file.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            if let Err(error) = touch.save_to(&touch_file) {
                log::warn!("Cannot write the factory touch layout: {error}");
            }
        }
        // Load the selected wardrobe and its last head before the first draw:
        // the account pill must have the real face instantly, not after a page visit.
        let mut wardrobe = wardrobe::Wardrobe::new(&home);
        wardrobe.open(&catalog.config.name, &catalog.config.microsoft_client_id);
        let app_version = crate::android::app_version()
            .map_or_else(String::new, |(version, _)| version);
        let shader_crash = crate::ha_launcher::kyorin_tools::detect_shader_crash(
            &crate::logging::private_home(),
            &game_home,
        );
        let update_check = if !app_version.is_empty() {
            let ver = app_version.clone();
            let (tx, rx) = mpsc::channel();
            std::thread::spawn(move || {
                let _ = tx.send(crate::ha_launcher::kyorin_tools::check_update(&ver));
            });
            Some(rx)
        } else {
            None
        };
        let health_line = crate::ha_launcher::kyorin_tools::device_health_line(None);
        Self {
            wardrobe,
            home,
            app_version,
            controller_edges: Default::default(),
            controller_repeat: None,
            window: None,
            renderer: None,
            gui: None,
            gui_loader: None,
            audio: None,
            last_cue: None,
            cursor: (0.0, 0.0),
            mouse_down: false,
            unfocused: false,
            frame_clock: Default::default(),
            feedback: None,
            install: Arc::default(),
            install_paused: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            install_cancelled: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            install_transfer: Default::default(),
            anim: Default::default(),
            control_editor: None,
            worker: None,
            error: None,
            catalog,
            targets: vec![],
            list_targets: vec![],
            list_view: None,
            pending_focus: None,
            drag: None,
            primary_touch: None,
            chooser: None,
            exit_confirmation: false,
            setup_destination_open: false,
            login: login::Login::new(),
            launching: false,
            launch_pending_tick: false,
            benchmark_pending: false,
            diagnostics_modal_open: false,
            diagnostic_details: false,
            focus: None,
            diagnostic_export: None,
            dirty: true,
            cached_settings: None,
            cached_diag_modal: None,
            shader_crash,
            save_profile: None,
            save_scan: None,
            latest_save: None,
            worlds_cache: Vec::new(),
            backup_export: None,
            update_check,
            available_update: None,
            update_download: None,
            health_line,
            last_health_at: Some(Instant::now()),
        }
    }

    pub(super) fn configure_screen(&self) {
        crate::android::apply_display_settings(&self.catalog.config.game_settings(&self.home));
    }
    fn fail(&mut self, error: impl std::fmt::Display) {
        log::error!("{error}");
        self.launching = false;
        self.launch_pending_tick = false;
        self.benchmark_pending = false;
        crate::ha_launcher::diagnostics::record_error(&error.to_string());
        self.error = Some(error.to_string());
        let _ = std::fs::write(self.home.join("android-error.txt"), error.to_string());
    }

    fn open(&mut self, events: &ActiveEventLoop) -> Result<()> {
        self.configure_screen();
        crate::ha_launcher::client::ui_theme::set_android_dpi(
            crate::ha_launcher::platform::display_density(),
        );
        crate::ha_launcher::client::ui_theme::set_ui_scale_percent(
            self.catalog.config.ui_scale_percent,
        );
        crate::ha_launcher::client::android_runtime::configure_gpu(false);
        if let (Some(renderer), Some(window)) = (&mut self.renderer, &self.window) {
            if let Some(size) = crate::ha_launcher::display::prepare(window)? {
                renderer.resize(size[0], size[1]);
            }
            renderer.recreate_surface()?;
            let size = window.inner_size();
            renderer.resize(size.width, size.height);
            return Ok(());
        }
        let window =
            Arc::new(events.create_window(Window::default_attributes().with_title("Kyorin"))?);
        crate::ha_launcher::display::prepare(&window)?;
        // Starling's prepared resources, when there are any yet: the launcher shows before the
        // first preparing, with the theme's own faces (the boot screen's atlas).
        let resources = crate::ha_launcher::client::logging::private_home().join("resources");
        let source = resources
            .join("assets/minecraft/textures/gui")
            .is_dir()
            .then(|| {
                crate::ha_launcher::client::resource_source::ResourceSource::directory(resources)
            });
        let opengl =
            self.catalog.config.renderer == crate::ha_launcher::catalog::RendererMode::OpenGl;
        // Vulkan's start leaves a marker until its first frame is on screen (`graphics_startup`).
        let marker = (!opengl).then(|| {
            let marker = self
                .home
                .join(crate::ha_launcher::client::android_runtime::graphics_startup::MARKER);
            let _ = std::fs::write(&marker, "the launcher's renderer was starting\n");
            marker
        });
        let mut renderer = game::loading_renderer(
            window.clone(),
            false,
            None,
            None,
            None,
            if opengl {
                crate::ha_launcher::client::graphics::GraphicsApi::OpenGl
            } else {
                crate::ha_launcher::client::graphics::GraphicsApi::Auto
            },
        )?;
        if let Some(marker) = marker {
            renderer.forget_start_marker(marker);
        }
        let panorama = Arc::new(crate::ha_launcher::client::gfx::panorama::Faces::colour([
            0, 0, 0, 255,
        ]));
        let gui = game::UiResources {
            atlas: HudAtlas::boot(),
            panorama: panorama.clone(),
            sounds: None,
        };
        self.gui_loader = source.and_then(|source| {
            std::thread::Builder::new()
                .name("launcher-assets".into())
                .spawn(move || {
                    Ok(game::UiResources {
                        atlas: HudAtlas::build(&source).map_err(|error| error.to_string())?,
                        panorama,
                        sounds: Some(
                            crate::ha_launcher::client::sound_events::SoundRegistry::load(&source),
                        ),
                    })
                })
                .inspect_err(|error| {
                    log::warn!("Launcher: could not start UI asset loading: {error}")
                })
                .ok()
        });
        renderer.set_loading_ui(&gui.atlas, gui.panorama.as_ref())?;
        self.renderer = Some(renderer);
        self.window = Some(window);
        self.gui = Some(gui);
        Ok(())
    }

    fn poll_gui_assets(&mut self) {
        let Some(renderer) = &mut self.renderer else {
            return;
        };
        if !renderer.has_presented()
            || self
                .gui_loader
                .as_ref()
                .is_none_or(|worker| !worker.is_finished())
        {
            return;
        }
        let Some(worker) = self.gui_loader.take() else {
            return;
        };
        match worker.join() {
            Ok(Ok(gui)) => match renderer.set_loading_ui(&gui.atlas, gui.panorama.as_ref()) {
                Ok(()) => {
                    crate::ha_launcher::client::ui_theme::reset_atlas();
                    self.gui = Some(gui);
                }
                Err(error) => log::warn!("Launcher: could not use the prepared GUI atlas: {error}"),
            },
            Ok(Err(error)) => {
                log::warn!("Launcher: could not load the prepared GUI atlas: {error}")
            }
            Err(_) => log::warn!("Launcher: GUI asset loading stopped unexpectedly"),
        }
    }

    fn play_launch_sound(&mut self) {
        if !self.catalog.config.launch_sound_enabled
            || self.unfocused
            || self
                .renderer
                .as_ref()
                .is_none_or(|renderer| renderer.suspended)
        {
            return;
        }
        let master = self.catalog.config.game_settings(&self.home).volumes[0] as f32;
        if !master.is_finite() || master <= 0.0 {
            self.quiet_launcher();
            return;
        }
        let audio = self
            .audio
            .get_or_insert_with(crate::ha_launcher::client::audio::Audio::for_launcher);
        audio.master = master.min(1.0);
        audio.resume_output();
        audio.play_samples(feedback::launch_samples(), feedback::RATE, 1.0);
        self.last_cue = Some(Instant::now());
    }

    fn quiet_launcher(&mut self) {
        self.last_cue = None;
        // Don't resume a half-played confirmation after focus returns.
        self.audio = None;
    }

    fn poll_latest_save(&mut self) {
        if self.catalog.page != Page::Play {
            return;
        }
        let profile = self.catalog.config.profile;
        if self.save_profile != Some(profile) {
            self.save_profile = Some(profile);
            self.latest_save = None;
            let home = self.catalog.config.game_home(&self.home);
            let (send, receive) = mpsc::channel();
            // Replacing the receiver discards stale results after a profile switch.
            self.save_scan = Some(receive);
            let _ = std::thread::Builder::new().name("kyorin-saves".into()).spawn(move || {
                let latest = crate::ha_launcher::kyorin_tools::list_worlds(&home)
                    .into_iter().next().map(|world| world.folder);
                let _ = send.send(Ok(latest));
            });
        }
        if let Some(result) = task_result::take(&mut self.save_scan) {
            self.latest_save = result.ok().flatten();
            self.dirty = true;
        }
    }

    // A release from the old layout must never activate a new target or move
    // a slider using the old pixel coordinates. Redraw rebuilds the hit map.
    fn cancel_launcher_pointer(&mut self) {
        self.primary_touch = None;
        self.mouse_down = false;
        self.drag = None;
        pages::clear_slider_input();
        self.wardrobe.cancel_gesture();
        self.targets.clear();
        self.list_targets.clear();
    }

    fn request_back(&mut self) {
        if crate::ha_launcher::documents::busy() {
            crate::ha_launcher::documents::cancel();
            return;
        }
        if crate::ha_launcher::platform::active() && self.control_editor.is_some() {
            crate::ha_launcher::platform::hide();
            return;
        }
        crate::ha_launcher::platform::hide();
        if let Some(tc) = &mut self.control_editor {
            let game_home = self.catalog.config.game_home(&self.home);
            if tc.request_editor_back() {
                let _ = tc.settings.save_to(&game_home.join("sunrise-touch.json"));
                self.control_editor = None;
            }
            return;
        }
        if self.diagnostics_modal_open {
            self.diagnostics_modal_open = false;
        } else if self.setup_destination_open {
            self.setup_destination_open = false;
        } else if self.exit_confirmation {
            self.exit_confirmation = false;
        } else if (self.login.visible || self.catalog.fm_modal.is_some())
            && self.catalog.editing.take().is_some()
        {
            // Escape and controller Back close the editor before its form.
        } else if self.catalog.fm_modal.take().is_some() {
            self.catalog.editing = None;
        } else if self.catalog.project_modal.take().is_some() {
            self.catalog.modal_worker = None;
        } else if self.login.visible {
            self.login.hide();
            self.catalog.editing = None;
        } else if self.chooser.take().is_some() {
            // Back dismisses the current dialog, including the exit question.
        } else if self.catalog.editing.take().is_some() {
            // Dismiss the keyboard before leaving its page.
        } else if self.catalog.page == Page::Installed
            && self.catalog.installed_sub_tab
                == crate::ha_launcher::catalog::InstalledSubTab::FileManager
            && self.catalog.fm_back(&self.home)
        {
            // Back in File Manager pops the directory history stack.
        } else if self.catalog.page == Page::Settings
            && self.catalog.settings_category
                != crate::ha_launcher::catalog::SettingsCategory::Overview
        {
            self.catalog.settings_category = if self.catalog.settings_category
                == crate::ha_launcher::catalog::SettingsCategory::Theme
            {
                crate::ha_launcher::catalog::SettingsCategory::Launcher
            } else {
                crate::ha_launcher::catalog::SettingsCategory::Overview
            };
            self.catalog.scroll = 0.0;
            self.anim.trigger_page_transition();
        } else if self.catalog.page.is_catalog()
            || (self.catalog.page == Page::Installed
                && self.catalog.installed_sub_tab == crate::ha_launcher::catalog::InstalledSubTab::FileManager)
        {
            self.catalog.page = Page::Installed;
            self.catalog.installed_sub_tab = crate::ha_launcher::catalog::InstalledSubTab::Library;
            self.catalog.scroll = 0.0;
            self.catalog.browse(&self.home);
        } else if self.catalog.page != Page::Play {
            self.catalog.page = Page::Play;
            self.catalog.scroll = 0.0;
            self.save_profile = None;
            self.catalog.browse(&self.home);
        } else {
            self.exit_confirmation = true;
        }
        self.focus = None;
        self.pending_focus = self.exit_confirmation.then_some(pages::Action::Dismiss);
        self.cancel_launcher_pointer();
        if let Err(error) = self.catalog.config.save(&self.home) {
            self.fail(error);
        }
    }

    fn action(&mut self, _events: &ActiveEventLoop) -> Result<()> {
        self.request_launch(false)
    }

    fn request_launch(&mut self, benchmark: bool) -> Result<()> {
        if self.exit_confirmation
            || self.setup_destination_open
            || self.chooser.is_some()
            || self.worker.is_some()
            || self.launching
            || (self.login.pending() && self.login.visible)
        {
            return Ok(());
        }
        // A sign-in the player left (its panel closed, the code never entered) no longer keeps Play
        // dead until the code expires: Play drops it and plays as the saved account.
        if self.login.pending() {
            self.login.close();
        }
        // The online build's owner gate, as Sunrise's launcher gates Play: without a Microsoft
        // account that owns the game, Play opens the sign-in instead of the game.
        if !crate::accounts::has_owner() {
            // Signing in is a prerequisite, not a failed launch. A stale
            // error here would leave "Try again" on Play after browser success.
            self.error = None;
            self.login.refresh_status();
            self.login.providers = true;
            self.login.choosing = false;
            self.login.offline = false;
            self.login.ely = false;
            self.login.visible = true;
            return Ok(());
        }
        let installed = crate::ha_launcher::client::official_install::ready(&self.home);
        if benchmark && !installed {
            crate::android::benchmark_install_first();
            return Ok(());
        }
        if !installed
            && matches!(
                self.catalog.config.onboarding,
                crate::ha_launcher::catalog::OnboardingState::Unseen
                    | crate::ha_launcher::catalog::OnboardingState::Pending
            )
        {
            self.focus = None;
            self.setup_destination_open = true;
            return Ok(());
        }
        crate::ha_launcher::diagnostics::heartbeat(
            "play_requested",
            || serde_json::json!({"renderer":self.catalog.config.renderer.label(),"resolution_percent":self.catalog.config.game_render_scale(&self.home).percent()}),
        );
        self.launching = true;
        self.error = None;
        self.benchmark_pending = benchmark;
        self.launch_pending_tick = true;
        if installed && !benchmark {
            self.play_launch_sound();
        }
        if let Some(window) = &self.window {
            window.request_redraw();
        }
        Ok(())
    }

    fn launch_game(&mut self) -> Result<()> {
        let installed = crate::ha_launcher::client::official_install::ready(&self.home);
        // The manifest can disappear between the click and this deferred launch.
        if self.benchmark_pending && !installed {
            self.launching = false;
            self.benchmark_pending = false;
            crate::android::benchmark_install_first();
            return Ok(());
        }
        crate::ha_launcher::configure_input_mode(self.catalog.config.input_host);
        crate::ha_launcher::platform::hide();
        self.catalog.config.save(&self.home)?;
        if installed {
            self.catalog.config.apply_experimental_to_game(&self.home);
            let game_home = self.catalog.config.game_home(&self.home);
            std::fs::create_dir_all(&game_home)?;
            // Migrate the earlier launcher preset once; subsequent edits belong to Key Binds.
            let keypad_path = game_home.join("sunrise-keypad.json");
            if self.catalog.config.keypad_controls && !keypad_path.exists() {
                crate::ha_launcher::client::keypad::Settings {
                    enabled: true,
                    ..Default::default()
                }
                .save(&keypad_path)?;
            }
            self.catalog.config.keypad_controls = false;
            if crate::ha_launcher::account::Accounts::load()
                .selected()
                .is_none()
            {
                crate::ha_launcher::appearance::play_offline(&self.catalog.config.name);
            }
            // Use local choices and any appearance already in memory. The game renews the
            // selected account itself, so a background wardrobe request never blocks Play.
            if let Err(error) = self
                .wardrobe
                .prepare_game(&self.catalog.config.name, &game_home)
            {
                log::warn!("Launcher: could not apply wardrobe choice: {error}");
            }
            // Registry files taken down since they were installed go off before the game reads
            // its mod list, by the index kept last time: Play never waits on the network.
            crate::ha_launcher::browser::sunrise::before_play(&game_home);
            self.controller_edges = Default::default();
            self.controller_repeat = None;
        }
        crate::ha_launcher::play(installed, std::mem::take(&mut self.benchmark_pending))?;
        let _ = std::fs::remove_file(self.home.join("android-error.txt"));
        Ok(())
    }
}

impl ApplicationHandler for Launcher {
    fn resumed(&mut self, events: &ActiveEventLoop) {
        crate::benchmark::mobile::reload_detail_setting();
        self.dirty = true;
        self.configure_screen();
        if let Err(error) = self.open(events) {
            self.fail(error);
            events.exit();
        }
    }
    fn suspended(&mut self, _events: &ActiveEventLoop) {
        crate::ha_launcher::diagnostics::heartbeat("suspended", || serde_json::json!({}));
        self.cancel_launcher_pointer();
        self.quiet_launcher();
        if let Some(renderer) = &mut self.renderer {
            renderer.suspend_surface();
        }
    }
    fn window_event(&mut self, events: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        if !matches!(event, WindowEvent::RedrawRequested) {
            self.dirty = true;
        }
        if crate::ha_launcher::documents::handle_event(&event) {
            return;
        }
        if matches!(event, WindowEvent::Resized(_)) {
            let _ = crate::ha_launcher::native_ime::viewport_bottom();
        }
        if let WindowEvent::Focused(focused) = &event {
            self.unfocused = !*focused;
        }
        if matches!(event, WindowEvent::Focused(true)) {
            self.configure_screen();
        }
        let result = match event {
            WindowEvent::CloseRequested => {
                self.request_back();
                Ok(())
            }
            WindowEvent::Resized(size) => {
                self.cancel_launcher_pointer();
                if let Some(r) = &mut self.renderer {
                    r.resize(size.width, size.height);
                }
                Ok(())
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.focus = None;
                self.pending_focus = None;
                self.cursor = (position.x, position.y);
                Ok(())
            }
            WindowEvent::Touch(touch) => self.touch_event(events, touch),
            WindowEvent::Focused(false) => {
                self.quiet_launcher();
                crate::ha_launcher::diagnostics::heartbeat("launcher_background", || {
                    serde_json::json!({})
                });
                crate::ha_launcher::client::android_runtime::clear_gamepads();
                self.controller_repeat = None;
                self.cancel_launcher_pointer();
                Ok(())
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => {
                if state == ElementState::Pressed {
                    self.mouse_down = true;
                    Ok(())
                } else if std::mem::take(&mut self.mouse_down) {
                    self.activate(events)
                } else {
                    Ok(())
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                if self.exit_confirmation {
                    return;
                }
                let y = match delta {
                    winit::event::MouseScrollDelta::LineDelta(_, y) => y * 42.0,
                    winit::event::MouseScrollDelta::PixelDelta(p) => p.y as f32 / self.ui_density(),
                };
                if let Some(chooser) = &mut self.chooser {
                    chooser.scroll = (chooser.scroll - y).max(0.0);
                } else {
                    self.catalog.scroll = (self.catalog.scroll - y).max(0.0);
                }
                Ok(())
            }
            WindowEvent::RedrawRequested => {
                // Android can deliver the redraw in the same turn as a touch
                // or resize, before about_to_wait. This frame covers that input.
                // Changes during drawing or later worker polls still count.
                self.dirty = false;
                self.frame_clock.drawn(Instant::now());
                self.draw_pages()
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                if event.physical_key
                    == winit::keyboard::PhysicalKey::Code(winit::keyboard::KeyCode::Escape)
                    || event.logical_key
                        == winit::keyboard::Key::Named(winit::keyboard::NamedKey::BrowserBack)
                {
                    self.type_key(event);
                    Ok(())
                } else if self.navigate(&event) {
                    Ok(())
                } else if self.catalog.editing.is_none()
                    && !event.repeat
                    && matches!(
                        event.logical_key,
                        winit::keyboard::Key::Named(winit::keyboard::NamedKey::Enter)
                    )
                {
                    self.activate(events)
                } else {
                    self.type_key(event);
                    Ok(())
                }
            }
            WindowEvent::Ime(winit::event::Ime::Commit(text)) => {
                self.edit_text(crate::ha_launcher::client::osk::Output::Text(text));
                Ok(())
            }
            _ => Ok(()),
        };
        if let Err(error) = result {
            self.fail(error);
        }
    }
    fn device_event(&mut self, events: &ActiveEventLoop, id: DeviceId, event: DeviceEvent) {
        if matches!(event, DeviceEvent::Removed) {
            self.primary_touch = None;
            pages::clear_slider_input();
            self.dirty = true;
            self.mouse_down = false;
            self.drag = None;
        }
        let _ = (events, id);
    }
    fn about_to_wait(&mut self, events: &ActiveEventLoop) {
        // TerminateWindow removes the surface. The next InitWindow wakes the
        // loop, marks it dirty and collects worker results before drawing.
        if self.renderer.as_ref().is_some_and(|r| r.suspended) {
            events.set_control_flow(ControlFlow::Wait);
            return;
        }
        crate::ha_launcher::diagnostics::heartbeat("launcher", || serde_json::json!({}));
        self.poll_gui_assets();
        if let Some(result) = task_result::take(&mut self.diagnostic_export) {
            self.dirty = true;
            self.catalog.status = match result {
                Ok(name) => {
                    // The share sheet, as the game's Diagnostics opens it: the report is in the
                    // app's own files, which the player can't reach otherwise.
                    let shared = crate::android::share_diagnostic(&name);
                    match (crate::ha_launcher::launcher_locale::is_ru(), shared) {
                        (true, true) => "ZIP создан. Выберите, куда его отправить.",
                        (true, false) => "ZIP создан, но меню отправки не открылось.",
                        (false, true) => "ZIP created. Choose where to share it.",
                        (false, false) => "ZIP created, but the share menu did not open.",
                    }
                    .into()
                }
                Err(error) => {
                    log::warn!("Diagnostic export failed: {error}");
                    if crate::ha_launcher::launcher_locale::is_ru() {
                        "Не удалось создать ZIP. Проверьте свободное место.".into()
                    } else {
                        "Couldn't create the ZIP. Check available storage.".into()
                    }
                }
            };
        }
        if let Some(result) = task_result::take(&mut self.backup_export) {
            self.dirty = true;
            self.catalog.status = match result {
                Ok((name, label)) => {
                    if self.catalog.config.launcher_haptics {
                        crate::android::ui_pulse(true);
                    }
                    let _ = crate::android::share_export(&name);
                    format!("Exported {label} ({name}). Choose where to save or share it.")
                }
                Err(error) => format!("Backup failed: {error}"),
            };
        }
        if let Some(result) = task_result::take(&mut self.update_check) {
            match result {
                Ok(Some(release)) => {
                    self.available_update = Some(release);
                    self.dirty = true;
                }
                Ok(None) => {}
                Err(error) => log::warn!("Launcher update check failed: {error}"),
            }
        }
        if let Some(result) = task_result::take(&mut self.update_download) {
            self.dirty = true;
            self.catalog.status = match result {
                Ok(apk_name) => {
                    if crate::android::install_update(&apk_name) {
                        format!("Opening Android installer for {apk_name}…")
                    } else {
                        format!("Downloaded {apk_name}, but Android installer could not be opened.")
                    }
                }
                Err(error) => format!("Update download failed: {error}"),
            };
        }
        self.poll_latest_save();
        // Match the Play status strip. Hidden RAM/temperature changes must
        // not scan sysfs or dirty an unfocused or covered launcher.
        if self.catalog.page == Page::Play
            && self.gui.is_some()
            && self.control_editor.is_none()
            && self.worker.is_none()
            && !(self.catalog.downloading.is_some() && self.catalog.busy())
            && pacing::health_due(
                !self.unfocused,
                self.error.as_deref().unwrap_or(&self.catalog.status),
                self.last_health_at,
                Instant::now(),
            )
        {
            let gpu = self.renderer.as_ref().map(|r| r.info.name.as_str());
            let next_line = crate::ha_launcher::kyorin_tools::device_health_line(gpu);
            if next_line != self.health_line {
                self.health_line = next_line;
                self.dirty = true;
            }
            self.last_health_at = Some(Instant::now());
        }
        crate::ha_launcher::platform::poll_gamepad_connections();
        if let Err(error) = self.controller_frame(events) {
            self.fail(error);
            self.dirty = true;
        }
        if let (Some(window), Some(renderer)) = (&self.window, &mut self.renderer)
            && let Err(error) = crate::ha_launcher::display::apply(window, renderer)
        {
            self.fail(error);
            self.dirty = true;
        }
        if let Some(result) = task_result::take(&mut self.worker) {
            self.dirty = true;
            if let Err(error) = result {
                let message = error.to_string();
                if message.contains("Dns Failed") || message.contains("lookup address") {
                    self.fail("Minecraft download interrupted: DNS could not resolve the download host. Check your connection, VPN or Private DNS, then retry Download. Completed files are kept.");
                } else {
                    self.fail(error);
                }
            }
        }
        if let Some(tc) = &mut self.control_editor
            && let Some(ed) = &mut tc.editor
            && std::mem::take(&mut ed.keyboard_request)
        {
            let text = if ed.editing_save_desc {
                ed.save_desc_input.clone()
            } else {
                ed.save_name_input.clone()
            };
            crate::ha_launcher::platform::show(&text);
            self.dirty = true;
        }
        for out in crate::ha_launcher::platform::poll() {
            if matches!(out, crate::ha_launcher::client::osk::Output::Enter) {
                crate::ha_launcher::platform::hide();
            }
            self.edit_text(out);
            self.dirty = true;
        }
        if let Some(audio) = &mut self.audio
            && let Some(since) = self.last_cue
        {
            // Leave room for device buffering without mixing silence on an idle launcher.
            if since.elapsed() >= Duration::from_millis(250) {
                self.quiet_launcher();
            } else {
                audio.tick(false, &Default::default());
            }
        }
        // A paused transfer still needs its terminal message (including
        // cancellation), but its progress panel isn't an animation.
        let was_busy = self.catalog.busy();
        self.dirty |= self.catalog.poll(&self.home);
        self.dirty |= was_busy && !self.catalog.busy();
        self.wardrobe.poll();
        if let Some(notice) = crate::ha_launcher::documents::poll() {
            self.save_profile = None;
            if notice.restored_config {
                self.catalog.config = crate::ha_launcher::catalog::Config::load(&self.home);
                self.catalog.config.apply_launcher_language(&self.home);
                self.audio = None;
                self.last_cue = None;
                crate::ha_launcher::configure_input_mode(self.catalog.config.input_host);
                crate::ha_launcher::client::ui_theme::set_ui_scale_percent(
                    self.catalog.config.ui_scale_percent,
                );
                self.configure_screen();
            }
            self.wardrobe.reload();
            self.catalog.status = notice.text;
            self.cached_settings = None;
            self.dirty = true;
            if notice.changed {
                self.catalog.refresh(&self.home);
                self.catalog.show_installed(notice.kind);
            }
        }
        for result in crate::ha_launcher::gallery::poll() {
            self.catalog.status = result.unwrap_or_else(|e| format!("File export failed: {e}"));
            self.dirty = true;
        }
        if self.login.poll(&mut self.dirty) {
            self.refresh_wardrobe_account();
            self.dirty = true;
        }

        // The Android restart finishes this Activity and drops its output. Give the
        // optional 48 ms cue one short buffer window without blocking the UI thread.
        if self.launch_pending_tick
            && (self.benchmark_pending
                || self.last_cue.is_none_or(|t| t.elapsed() >= Duration::from_millis(90)))
        {
            self.launch_pending_tick = false;
            self.dirty = true;
            if let Err(error) = self.launch_game() {
                self.fail(error);
            }
        }
        let animating = (self.worker.is_some()
            && !self.install_paused.load(std::sync::atomic::Ordering::Relaxed))
            || self.launching
            || (self.catalog.busy() && !self.catalog.is_paused())
            || self.control_editor.is_some()
            || self.gui.is_none()
            || self.gui_loader.is_some()
            || crate::ha_launcher::documents::busy()
            || self
                .catalog
                .project_modal
                .as_ref()
                .is_some_and(|m| m.loading)
            || self.anim.is_active()
            || (self.catalog.page == Page::Skins && self.wardrobe.is_animating());
        // Waiting for a result is not an animation. Keep foreground completion
        // latency at one frame without submitting unchanged frames to the GPU.
        let now = Instant::now();
        // Touch events already dirty the view. A stationary finger and the
        // solid tap highlight need no animation, just a paint when it clears.
        let highlight_until = self.feedback.map(|(_, start)| start + pacing::HIGHLIGHT);
        if highlight_until.is_some_and(|end| now >= end) {
            self.feedback = None;
            self.dirty = true;
        }
        let (redraw, mut next) = self
            .frame_clock
            .schedule(now, animating, self.dirty, !self.unfocused);
        if !self.unfocused
            && !animating
            && (self.login.pending()
                || self.diagnostic_export.is_some()
                || self.backup_export.is_some()
                || self.update_download.is_some())
        {
            next = next.min(now + Duration::from_nanos(1_000_000_000 / 60));
        }
        if let Some(end) = highlight_until.filter(|&end| end > now) {
            next = next.min(end);
        }
        if redraw && let Some(window) = &self.window {
            window.request_redraw();
            self.dirty = false;
        }
        events.set_control_flow(ControlFlow::WaitUntil(next));
    }
    fn exiting(&mut self, _events: &ActiveEventLoop) {}
}

impl Launcher {
    fn controller_frame(&mut self, events: &ActiveEventLoop) -> Result<()> {
        use crate::ha_launcher::client::gamepad::Button;
        use winit::keyboard::{Key, NamedKey};
        let mut state = crate::ha_launcher::client::android_runtime::gamepad_state();
        for (b, held) in [
            (Button::DPadLeft, state.left[0] < -0.55),
            (Button::DPadRight, state.left[0] > 0.55),
            (Button::DPadUp, state.left[1] > 0.55),
            (Button::DPadDown, state.left[1] < -0.55),
        ] {
            state.set(b, held || state.held(b));
        }
        let now = Instant::now();
        let mut pressed: Vec<_> = self
            .controller_edges
            .update(&state, 0.5)
            .into_iter()
            .filter_map(|(b, down)| down.then_some(b))
            .collect();
        if let Some((button, last, repeating)) = self.controller_repeat {
            if !state.held(button) {
                self.controller_repeat = None;
            } else if now.duration_since(last).as_secs_f32() >= if repeating { 0.09 } else { 0.35 }
            {
                pressed.push(button);
                self.controller_repeat = Some((button, now, true));
            }
        }
        for b in pressed {
            self.dirty = true;
            let direction = match b {
                Button::DPadUp => Some(NamedKey::ArrowUp),
                Button::DPadDown => Some(NamedKey::ArrowDown),
                Button::DPadLeft => Some(NamedKey::ArrowLeft),
                Button::DPadRight => Some(NamedKey::ArrowRight),
                _ => None,
            };
            if let Some(key) = direction {
                self.navigate_key(&Key::Named(key));
                if self.controller_repeat.is_none_or(|(old, _, _)| old != b) {
                    self.controller_repeat = Some((b, now, false));
                }
            } else if b == Button::South {
                self.activate(events)?;
            } else if b == Button::East {
                self.request_back();
            }
        }
        Ok(())
    }
}
