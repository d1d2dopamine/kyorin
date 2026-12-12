use super::*;
use crate::ha_launcher::catalog::SettingsCategory;
use crate::ha_launcher::client::{
    android_display::DisplayOption,
    osk::Output,
    ui_theme::{Icon, color},
};
use crate::ha_launcher::launcher_locale::{is_ru, tr};
#[path = "display_settings.rs"]
mod display_settings;
#[path = "journal.rs"]
mod journal;
#[path = "journal_layout.rs"]
mod journal_layout;
use crate::ha_launcher::game::Renderer;
use std::sync::atomic::Ordering;
use winit::{
    event::{KeyEvent, Touch},
    keyboard::{KeyCode, PhysicalKey},
};

thread_local! {
    static ACTIVE_SLIDER_DRAG: std::cell::Cell<Option<(Action, f32, f32)>> = const { std::cell::Cell::new(None) };
    static SLIDER_TRACK_TARGETS: std::cell::RefCell<Vec<([f32; 4], Action, f32, f32)>> = const { std::cell::RefCell::new(Vec::new()) };
}

pub(super) fn clear_slider_input() {
    ACTIVE_SLIDER_DRAG.with(|c| c.set(None));
    SLIDER_TRACK_TARGETS.with(|t| t.borrow_mut().clear());
}

/// Centralized dynamic theme accessors backed by `crate::ha_launcher::client::ui_theme::active_theme()`.
#[inline]
fn my3_bg() -> u32 {
    crate::ha_launcher::client::ui_theme::active_theme().bg_solid
}
#[inline]
fn my3_surface() -> u32 {
    crate::ha_launcher::client::ui_theme::active_theme().surface
}
#[inline]
fn my3_card_bg() -> u32 {
    crate::ha_launcher::client::ui_theme::active_theme().surface_dim
}
#[inline]
fn my3_card_border() -> u32 {
    crate::ha_launcher::client::ui_theme::active_theme().border
}
#[inline]
fn my3_surface_high() -> u32 {
    crate::ha_launcher::client::ui_theme::active_theme().surface_bright
}
#[inline]
fn my3_border() -> u32 {
    crate::ha_launcher::client::ui_theme::active_theme().border
}
#[inline]
fn my3_nav_active() -> u32 {
    crate::ha_launcher::client::ui_theme::active_theme().surface_selected
}
#[inline]
fn my3_accent() -> u32 {
    crate::ha_launcher::client::ui_theme::active_theme().accent
}
#[inline]
fn my3_accent_soft() -> u32 {
    crate::ha_launcher::client::ui_theme::active_theme().accent_soft
}
#[inline]
fn my3_on_accent() -> u32 {
    crate::ha_launcher::client::ui_theme::active_theme().on_accent
}
#[inline]
fn my3_track() -> u32 {
    crate::ha_launcher::client::ui_theme::active_theme().surface_dim
}
#[inline]
fn my3_text() -> u32 {
    crate::ha_launcher::client::ui_theme::active_theme().text_primary
}
#[inline]
fn my3_muted() -> u32 {
    crate::ha_launcher::client::ui_theme::active_theme().text_muted
}

/// Smooth 60fps UI animation state across navigation, pages, accordions, theme previews, progress bars, and modals.
/// Automatically respects `motion::reduced_motion()` on low-end Android hardware.
pub struct AnimState {
    pub last_tick: std::time::Instant,
    pub last_page: Page,
    pub last_category: SettingsCategory,
    pub last_has_modal: bool,
    pub nav_center_x: f32,
    pub target_nav_x: f32,
    pub page_fade: f32,
    pub page_slide: f32,
    pub modal_anim: f32,
    pub shimmer_phase: f32,
    pub section_expand: [f32; 3],
    pub theme_pulse: f32,
}

impl Default for AnimState {
    fn default() -> Self {
        Self {
            last_tick: std::time::Instant::now(),
            last_page: Page::Play,
            last_category: SettingsCategory::Overview,
            last_has_modal: false,
            nav_center_x: 62.0,
            target_nav_x: 62.0,
            page_fade: 1.0,
            page_slide: 0.0,
            modal_anim: 0.0,
            shimmer_phase: 0.0,
            section_expand: [0.0; 3],
            theme_pulse: 1.0,
        }
    }
}

impl AnimState {
    pub fn step(
        &mut self,
        page: Page,
        category: SettingsCategory,
        target_nav_x: f32,
        has_modal: bool,
        sections: [bool; 3],
    ) {
        let now = std::time::Instant::now();
        let raw_dt = now
            .duration_since(self.last_tick)
            .as_secs_f32()
            .clamp(0.001, 0.08);
        self.last_tick = now;
        self.target_nav_x = target_nav_x;

        if crate::ha_launcher::client::ui_theme::motion::reduced_motion() {
            self.last_page = page;
            self.last_category = category;
            self.last_has_modal = has_modal;
            self.nav_center_x = target_nav_x;
            self.page_fade = 1.0;
            self.page_slide = 0.0;
            self.modal_anim = if has_modal { 1.0 } else { 0.0 };
            self.theme_pulse = 1.0;
            for i in 0..3 {
                self.section_expand[i] = if sections[i] { 1.0 } else { 0.0 };
            }
            return;
        }

        let page_changed =
            page != self.last_page || (page == Page::Settings && category != self.last_category);
        let modal_changed = has_modal != self.last_has_modal;
        self.last_has_modal = has_modal;

        if page_changed {
            self.last_page = page;
            self.last_category = category;
            self.page_fade = 0.0;
            self.page_slide = 18.0;
        }
        if modal_changed && has_modal {
            self.modal_anim = 0.0;
        }

        // Clamp first transition frame dt to 16ms so an idle gap before a tap never
        // consumes most of the entrance animation before the first frame renders.
        let dt = if page_changed || modal_changed {
            raw_dt.min(0.016)
        } else {
            raw_dt
        };

        let speed = (dt * 14.0).min(1.0);
        self.nav_center_x += (target_nav_x - self.nav_center_x) * (dt * 18.0).min(1.0);
        self.page_fade = (self.page_fade + dt * 7.5).min(1.0);
        self.page_slide *= (1.0 - speed).max(0.0);
        let modal_target = if has_modal { 1.0 } else { 0.0 };
        self.modal_anim += (modal_target - self.modal_anim) * (dt * 14.0).min(1.0);
        self.theme_pulse = (self.theme_pulse + dt * 6.5).min(1.0);
        for i in 0..3 {
            let target = if sections[i] { 1.0 } else { 0.0 };
            self.section_expand[i] += (target - self.section_expand[i]) * (dt * 14.0).min(1.0);
        }
        self.shimmer_phase = (self.shimmer_phase + dt * 0.95) % 1.0;
    }

    pub fn trigger_page_transition(&mut self) {
        if !crate::ha_launcher::client::ui_theme::motion::reduced_motion() {
            self.last_tick = std::time::Instant::now();
            self.page_fade = 0.0;
            self.page_slide = 18.0;
        }
    }

    pub fn trigger_theme_pulse(&mut self) {
        if !crate::ha_launcher::client::ui_theme::motion::reduced_motion() {
            self.last_tick = std::time::Instant::now();
            self.theme_pulse = 0.0;
        }
    }

    pub fn is_active(&self) -> bool {
        if crate::ha_launcher::client::ui_theme::motion::reduced_motion() {
            return false;
        }
        self.page_fade < 0.99
            || self.page_slide.abs() > 0.35
            || (self.nav_center_x - self.target_nav_x).abs() > 0.5
            || (self.modal_anim > 0.01 && self.modal_anim < 0.99)
            || self.theme_pulse < 0.99
            || self.section_expand.iter().any(|v| *v > 0.01 && *v < 0.99)
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Action {
    Page(Page),
    SettingsCat(SettingsCategory),
    Play,
    ChooseSetupDestination(bool),
    PauseInstall,
    CancelInstall,
    PauseCatalogDownload,
    CancelCatalogDownload,
    Search,
    ShaderSource(crate::ha_launcher::shader_catalog::Origin),
    ModSource(crate::ha_launcher::shader_catalog::Origin),
    Field(&'static str),
    FinishNameEdit,
    Install(usize),
    OpenProject(usize),
    OpenBundledProject(&'static str),
    CloseProjectModal,
    SelectModalVersion(usize),
    InstallModalProject,
    Import(crate::ha_launcher::client::content_files::Kind),
    OpenFolder(crate::ha_launcher::client::content_files::Kind),
    ToggleSection(usize),
    ToggleLocal(usize),
    DeleteLocal(usize),
    ConfirmDeleteLocal,
    ConfirmExit,
    Next,
    Previous,
    Profile,
    Logs,
    RecordPerformance,
    DiagnosticDetails,
    BenchmarkDetails,
    ExportPerformance,
    ExportDiagnostics,
    Benchmark,
    SavedBenchmarks,
    Account,
    AddAccount,
    SignIn,
    ElySignIn,
    MicrosoftAccount,
    OfflineAccount,
    SubmitEly,
    SavedAccounts,
    SavedPage(bool),
    SelectAccount(usize),
    SelectOffline,
    WardrobeKind(bool),
    WardrobeSelect(usize),
    WardrobeImport,
    WardrobeCloud,
    WardrobeUpload,
    WardrobeActivateCape(usize),
    WardrobeUseCloud,
    WardrobeModel,
    WardrobeRotate(i8),
    WardrobeZoom(bool),
    WardrobeHideCape,
    DeviceSignIn,
    CopyLoginCode,
    CancelLogin,
    ReviewApp,
    Repository,
    Discord,
    SignOut,
    LoginLink,
    CloseLogin,
    Renderer,
    RenderScale,
    ChooseRenderScale(crate::ha_launcher::display::RenderScale),
    UiScale,
    LauncherLanguage,
    ChooseLauncherLanguage(Option<&'static str>),
    ChooseUiScale(u32),
    GameDisplay(DisplayOption),
    InputHost,
    ChooseInputHost(crate::ha_launcher::catalog::InputHost),
    ChooseDisplay(DisplayOption, i32),
    ChooseRenderer(crate::ha_launcher::catalog::RendererMode),
    ChooseProfile(u32),
    /// Starling: a profile's Delete, then its confirmation (the profile's folder goes).
    DeleteProfile(u32),
    ConfirmDeleteProfile(u32),
    Dismiss,
    DisplayMarginDelta(DisplayOption, i32),
    ToggleBundled(&'static str),
    WorldFiles,
    GameFiles,
    WorkerLimit,
    ChooseWorkerLimit(u32),
    GpuProfile,
    // Video settings actions (options.txt)
    RenderScaleDelta(i32),
    RenderDistDelta(i32),
    SimDistDelta(i32),
    CycleMaxFps,
    CycleGraphicsPreset,
    ToggleVsync,
    ToggleSmoothLighting,
    CycleClouds,
    ToggleMenuBlur,
    FovDelta(f32),
    // Animation & Diagnostics Modal actions
    ToggleLauncherAnimations,
    ToggleLauncherSounds,
    ToggleLauncherHaptics,
    ToggleOpenDirectly,
    ToggleGameAnimations,
    CloseDiagnosticsSummary,
    OpenReportsFolder,
    // Experimental settings actions
    ToggleSuperPerf,
    ToggleBatteryPerf,
    ToggleMaxFpsMode,
    ToggleFastChunkUpload,
    ToggleExperimentalLeaves,
    // Controls & Control Editor actions
    OpenControlEditor,
    CloseControlEditor,
    ControlProfileChooser,
    ChooseControlProfile(u32),
    SaveControlProfileAsNew,
    ExportControlProfile,
    ImportControlProfile,
    MouseSensDelta(f32),
    TouchSensDelta(f32),
    VirtualMouseSpeedDelta(f32),
    ButtonScaleDelta(f32),
    ToggleControlScheme,
    SelectControlMode(crate::ha_launcher::client::touch::ControlStyle),
    CopyActivePreset,
    EditActivePresetMeta,
    ToggleSplitControls,
    ToggleSprintLatch,
    ToggleLeftHanded,
    ToggleInvertY,
    ToggleGyro,
    GyroSensDelta(f32),
    ToggleVirtualMouseEnabled,
    PointerSizeDelta(f32),
    CycleJoystickZone,
    ToggleTouchVibrate,
    ToggleTouchUiVibrate,
    ToggleControlHub,
    ToggleAutoJump,
    ToggleInventoryControls,
    // Theme customization actions (Settings -> Launcher Settings -> Theme)
    SelectThemePreset(crate::ha_launcher::client::ui_theme::ThemePreset),
    SetThemeAppearance(crate::ha_launcher::client::ui_theme::ThemeAppearance),
    SetThemeBackgroundMode(crate::ha_launcher::client::ui_theme::BackgroundMode),
    SetGradientDirection(crate::ha_launcher::client::ui_theme::GradientDirection),
    ToggleGradientThreeStops,
    StepGradientMidPos(i8),
    SelectAccentSwatch(u32),
    SelectBgSwatch(u32),
    SelectGradStartSwatch(u32),
    SelectGradEndSwatch(u32),
    ResetTheme,
    Backups,
    SetInstalledSubTab(crate::ha_launcher::catalog::InstalledSubTab),
    SetInstalledFilter(crate::ha_launcher::catalog::InstalledFilter),
    CycleInstalledSort,
    ExportLocal(usize),
    FmNavigateRoot(&'static str),
    FmBreadcrumb(usize),
    FmBack,
    FmForward,
    FmUp,
    FmOpenEntry(usize),
    FmToggleSelect(usize),
    FmSelectAll,
    FmClearSelection,
    FmCopy,
    FmCut,
    FmPaste,
    FmImportHere,
    FmOpenNewFolder,
    FmSubmitNewFolder,
    FmOpenRename(usize),
    FmOpenRenameSelected,
    FmSubmitRename,
    FmRequestDeleteSingle(usize),
    FmRequestDeleteSelected,
    FmConfirmDelete,
    FmOpenDetails(usize),
    FmExportSingle(usize),
    FmExportSelected,
    FmCloseModal,
    // Kyorin Launcher tools: Safe Launch, backups, and APK updates
    DisableCrashedShader,
    BackupWorldChooser,
    ExportWorld(usize),
    ImportWorldZip,
    BackupConfigZip,
    RestoreConfigZip,
    DownloadKyorinUpdate,
}

// A transfer cannot switch accounts. Existing dialogs still need a safe way
// out if a worker starts before the next frame, including a paused download.
fn action_allowed(action: Option<Action>, exit: bool, busy: bool) -> bool {
    if exit {
        return matches!(action, Some(Action::Dismiss | Action::ConfirmExit));
    }
    !busy
        || matches!(
            action,
            Some(
                Action::PauseCatalogDownload
                    | Action::CancelCatalogDownload
                    | Action::Page(_)
                    | Action::CloseLogin
                    | Action::CloseProjectModal
                    | Action::CloseDiagnosticsSummary
                    | Action::FmCloseModal
                    | Action::Dismiss
            )
        )
}

/// One physical pixel at any launcher density; the tap area stays unchanged.
fn slate_corners(ui: &mut Ui, [x, y, w, h]: [f32; 4]) {
    if w < 16.0 || h < 16.0 {
        return;
    }
    let line = 1.0 / ui.density;
    let arm = 6.0;
    let accent = my3_accent();
    for left in [true, false] {
        for top in [true, false] {
            let edge_x = if left { x } else { x + w - line };
            let edge_y = if top { y } else { y + h - line };
            ui.fill(
                if left { x } else { x + w - arm },
                edge_y,
                arm,
                line,
                accent,
            );
            ui.fill(edge_x, if top { y } else { y + h - arm }, line, arm, accent);
        }
    }
}

pub(super) fn button(
    ui: &mut Ui,
    targets: &mut Vec<([f32; 4], Action)>,
    rect: [f32; 4],
    label: &str,
    action: Action,
    accent: bool,
) {
    let radius = 5.0;
    button_rounded(ui, targets, rect, label, action, accent, radius);
}

/// As [`button`], with corners of `radius` (Starling's choosers: squarer than the pills).
pub(super) fn button_rounded(
    ui: &mut Ui,
    targets: &mut Vec<([f32; 4], Action)>,
    rect: [f32; 4],
    label: &str,
    action: Action,
    accent: bool,
    radius: f32,
) {
    let [x, y, w, h] = rect;
    let radius = radius.min(5.0);
    let depressed = ui.pressed.is_some() && ui.pressed == ui.clip_rect(rect);
    let y = if depressed { y + 1.5 } else { y };
    ui.rounded(
        x,
        y,
        w,
        h,
        radius,
        if accent {
            my3_accent()
        } else {
            my3_surface_high()
        },
    );
    let padding = (w * 0.10).clamp(8.0, 14.0);
    let font = if w < 90.0 {
        13.0
    } else if h <= 36.0 {
        14.0
    } else {
        15.0
    };
    // A label ending in " v" opens a list (Horizon Android's convention): the "v" is drawn as a
    // chevron at the right, not as a letter after the text.
    let dropdown = label.strip_suffix(" v");
    let label = tr(dropdown.unwrap_or(label));
    let chevron = if dropdown.is_some() { 12.0 + 6.0 } else { 0.0 };
    let fitted = ui.fit_text(
        Face::Medium,
        font,
        label,
        (w - 2.0 * padding - chevron).max(16.0),
    );
    let text_w = ui.measure(Face::Medium, font, &fitted);
    if dropdown.is_some() {
        ui.icon(
            Icon::ChevronDown,
            x + w - padding - 12.0,
            y + (h - 12.0) * 0.5,
            12.0,
            if accent { my3_on_accent() } else { my3_muted() },
        );
    }
    let left_align = matches!(action, Action::Field(_)) || dropdown.is_some();
    let tx = if left_align {
        x + padding
    } else {
        x + ((w - text_w) * 0.5).max(padding)
    };
    let ty = y + ((h - font * 1.45) * 0.5).max(2.0);
    ui.text(
        Face::Medium,
        font,
        tx,
        ty,
        if accent { my3_on_accent() } else { my3_text() },
        &fitted,
    );
    if let Some(c) = ui.clip_rect(rect) {
        targets.push((c, action));
    }
}

fn toggle(
    ui: &mut Ui,
    targets: &mut Vec<([f32; 4], Action)>,
    rect: [f32; 4],
    on: bool,
    action: Action,
) {
    let [x, y, w, h] = rect;
    let track_x = x + w - 52.0;
    let track_y = y + (h - 26.0) * 0.5;
    ui.rounded(
        track_x,
        track_y,
        50.0,
        26.0,
        13.0,
        if on { my3_accent() } else { my3_track() },
    );
    ui.rounded(
        track_x + if on { 26.0 } else { 4.0 },
        track_y + 3.0,
        20.0,
        20.0,
        10.0,
        if on { my3_on_accent() } else { my3_muted() },
    );
    if let Some(c) = ui.clip_rect([x, y, w, h]) {
        targets.push((c, action));
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_setting_card(
    ui: &mut Ui,
    targets: &mut Vec<([f32; 4], Action)>,
    list_targets: &mut Vec<([f32; 4], Action)>,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    title: &str,
    subtitle: &str,
    right_control: SettingControl<'_>,
) {
    // Register the full row before clipping so a controller can reveal the next
    // item even when there is no visible sliver to focus.
    let visible = ui.clip_rect([x, y, w, h]).is_some();
    let ink = crate::ha_launcher::client::ui_theme::active_theme().text_primary;
    if let SettingControl::SectionHeader(_detail, _icon) = right_control {
        if visible {
            ui.text_clipped(Face::SemiBold, 14.0, x, y + (h - 20.0) * 0.5, w, ink, title);
        }
        return;
    }
    let stacked = w < 360.0 && !matches!(right_control, SettingControl::Toggle(..));
    let cw = if stacked {
        w
    } else {
        match right_control {
            SettingControl::Toggle(..) => 58.0,
            SettingControl::Slider { .. } | SettingControl::Stepper(..) => {
                (w * 0.46).clamp(170.0, 224.0)
            }
            _ => (w * 0.42).min(190.0),
        }
    };
    let cx = x + w - cw;
    let cy = if stacked {
        y + h - 46.0
    } else {
        y + (h - 42.0) * 0.5
    };
    let rect = [cx, cy, cw, 42.0];
    if visible {
        let text_w = if stacked { w } else { w - cw - 12.0 };
        let ty = if stacked {
            y + 3.0
        } else {
            y + (h - 40.0) * 0.5
        };
        ui.fill(x, y + h - 1.0, w, 1.0, my3_border());
        ui.text_clipped(Face::Medium, 15.0, x, ty, text_w, my3_text(), title);
        if !stacked {
            ui.text_clipped(
                Face::Regular,
                12.0,
                x,
                ty + 21.0,
                text_w,
                my3_muted(),
                subtitle,
            );
        }
    }
    match right_control {
        SettingControl::SectionHeader(..) => {}
        SettingControl::Toggle(on, action) => {
            list_targets.push((rect, action));
            if visible {
                toggle(ui, targets, rect, on, action);
            }
        }
        SettingControl::Button(label, action, accent) => {
            list_targets.push((rect, action));
            if visible {
                button(ui, targets, rect, label, action, accent);
            }
        }
        SettingControl::TextField {
            label,
            value,
            hint,
            active,
            action,
        } => {
            list_targets.push((rect, action));
            if visible {
                let field = ui.text_field(cx, cy, cw, 42.0, label, value, hint, active);
                if let Some(hit) = ui.clip_rect(field) {
                    targets.push((hit, action));
                }
            }
        }
        SettingControl::Stepper(value_label, minus_action, plus_action)
        | SettingControl::Slider {
            value_label,
            minus_action,
            plus_action,
            ..
        } => {
            let minus = [cx, cy, 42.0, 42.0];
            let plus = [cx + cw - 42.0, cy, 42.0, 42.0];
            let middle = [cx + 46.0, cy, cw - 92.0, 42.0];
            list_targets.push((minus, minus_action));
            list_targets.push((plus, plus_action));
            if !visible {
                return;
            }
            button(ui, targets, minus, "-", minus_action, false);
            button(ui, targets, plus, "+", plus_action, false);
            if let SettingControl::Slider { fraction, .. } = right_control {
                let [tx, ty, tw, th] = middle;
                ui.centered_fit(
                    Face::Medium,
                    13.0,
                    [tx, ty, tw, 24.0],
                    my3_text(),
                    value_label,
                );
                let bar_x = tx + 4.0;
                let bar_w = tw - 8.0;
                let filled = bar_w * fraction.clamp(0.0, 1.0);
                ui.fill(bar_x, ty + 30.0, bar_w, 3.0, my3_surface_high());
                if filled > 0.0 {
                    ui.fill(bar_x, ty + 30.0, filled, 3.0, my3_accent());
                }
                ui.rounded(
                    bar_x + filled - 3.0,
                    ty + 26.0,
                    6.0,
                    11.0,
                    3.0,
                    my3_accent(),
                );
                if let Some(hit) = ui.clip_rect(middle) {
                    SLIDER_TRACK_TARGETS
                        .with(|t| t.borrow_mut().push((hit, minus_action, bar_x, bar_w)));
                }
                for (offset, action) in [(0.0, minus_action), (tw * 0.5, plus_action)] {
                    if let Some(hit) = ui.clip_rect([tx + offset, ty, tw * 0.5, th]) {
                        targets.push((hit, action));
                    }
                }
            } else {
                ui.centered_fit(Face::Medium, 13.0, middle, my3_text(), value_label);
            }
        }
    }
}

enum SettingControl<'a> {
    SectionHeader(&'a str, Icon),
    Toggle(bool, Action),
    Button(&'a str, Action, bool),
    TextField {
        label: &'a str,
        value: &'a str,
        hint: &'a str,
        active: bool,
        action: Action,
    },
    Stepper(&'a str, Action, Action),
    Slider {
        value_label: &'a str,
        fraction: f32,
        minus_action: Action,
        plus_action: Action,
    },
}

fn page_icon(page: Page) -> Icon {
    match page {
        Page::Play => Icon::Play,
        Page::Mods => Icon::Mods,
        Page::Packs => Icon::Packs,
        Page::Shaders => Icon::Shaders,
        Page::Installed => Icon::Installed,
        Page::Settings => Icon::Settings,
        Page::Skins => Icon::Pencil,
    }
}

fn icon_action_button(
    ui: &mut Ui,
    targets: &mut Vec<([f32; 4], Action)>,
    rect: [f32; 4],
    bg: u32,
    icon: Icon,
    action: Action,
) {
    let [x, y, w, h] = rect;
    ui.rounded(x, y, w, h, 15.0, bg);
    let icon_size = 18.0;
    ui.icon(
        icon,
        x + (w - icon_size) * 0.5,
        y + (h - icon_size) * 0.5,
        icon_size,
        my3_text(),
    );
    targets.push((rect, action));
}

#[allow(clippy::too_many_arguments)]
fn draw_transfer(
    ui: &mut Ui,
    targets: &mut Vec<([f32; 4], Action)>,
    content_x: f32,
    content_w: f32,
    h: f32,
    title: &str,
    subtitle_left: &str,
    subtitle_right: &str,
    speed_label: &str,
    eta_label: &str,
    step_index: usize,
    steps: &[&str],
    fraction: f32,
    stage_text: &str,
    paused: bool,
    controls_enabled: bool,
    pause_action: Action,
    cancel_action: Action,
) {
    let theme = crate::ha_launcher::client::ui_theme::active_theme();
    let compact = h < 330.0;
    let panel_w = content_w.min(620.0);
    let left = content_x + (content_w - panel_w) * 0.5;
    let controls = h - 58.0;
    let top = 62.0 + ((h - 320.0) * 0.45).max(0.0);
    let size = if compact || panel_w < 340.0 {
        20.0
    } else {
        26.0
    };
    let heading = ui.fit_text(
        Face::SemiBold,
        size,
        if paused && !steps.is_empty() {
            "Paused"
        } else {
            title
        },
        panel_w,
    );
    ui.text(Face::SemiBold, size, left, top, my3_text(), &heading);
    let summary = ui.fit_text(Face::Regular, 13.0, subtitle_left, panel_w);
    ui.text(
        Face::Regular,
        13.0,
        left,
        top + size + 5.0,
        my3_muted(),
        &summary,
    );

    let phase = if steps.is_empty() {
        (if paused { "Paused" } else { "Progress" }).to_owned()
    } else {
        let i = step_index.min(steps.len() - 1);
        format!("{} / {}  {}", i + 1, steps.len(), steps[i])
    };
    let phase_y = top + if compact { 50.0 } else { 72.0 };
    let right = ui.fit_text(Face::Medium, 13.0, subtitle_right, panel_w * 0.60);
    let right_w = ui.measure(Face::Medium, 13.0, &right);
    let phase = ui.fit_text(
        Face::Medium,
        13.0,
        &phase,
        (panel_w - right_w - 8.0).max(1.0),
    );
    ui.text(Face::Medium, 13.0, left, phase_y, my3_text(), &phase);
    ui.text(
        Face::Medium,
        13.0,
        left + panel_w - right_w,
        phase_y,
        my3_text(),
        &right,
    );
    let bar_y = phase_y + 22.0;
    ui.fill(left, bar_y, panel_w, 6.0, theme.border);
    ui.fill(
        left,
        bar_y,
        panel_w * fraction.clamp(0.0, 1.0),
        6.0,
        theme.accent,
    );
    let stage = ui.fit_text(Face::Regular, 13.0, stage_text, panel_w);
    ui.text(Face::Regular, 13.0, left, bar_y + 12.0, my3_text(), &stage);
    let metrics = match (speed_label, eta_label) {
        ("", eta) => eta.to_owned(),
        (speed, "") => speed.to_owned(),
        _ => format!("{speed_label}  /  {eta_label}"),
    };
    if !metrics.is_empty() && (!controls_enabled || bar_y + 51.0 <= controls) {
        let detail = ui.fit_text(Face::Medium, 12.0, &metrics, panel_w);
        ui.text(Face::Medium, 12.0, left, bar_y + 33.0, my3_muted(), &detail);
    }
    if !controls_enabled {
        return;
    }
    let width = (panel_w - 8.0) * 0.5;
    button(
        ui,
        targets,
        [left, controls, width, 48.0],
        if paused { "Resume" } else { "Pause" },
        pause_action,
        paused,
    );
    button(
        ui,
        targets,
        [left + width + 8.0, controls, width, 48.0],
        "Cancel",
        cancel_action,
        false,
    );
}

impl Launcher {
    fn first_focus(&self) -> usize {
        self.targets
            .iter()
            .position(|(_, a)| *a == Action::Play)
            .unwrap_or(0)
    }

    /// The same spatial focus algorithm as the game's controller menus.
    pub(super) fn navigate(&mut self, key: &KeyEvent) -> bool {
        self.navigate_key(&key.logical_key)
    }
    pub(super) fn navigate_key(&mut self, key: &winit::keyboard::Key) -> bool {
        use crate::ha_launcher::client::gamepad::{self, Button};
        use winit::keyboard::{Key, NamedKey};
        if self.pending_focus.is_some() {
            return true;
        }
        if self.catalog.editing.is_some() || self.targets.is_empty() {
            return false;
        }
        let button = match key {
            Key::Named(NamedKey::ArrowUp) => Button::DPadUp,
            Key::Named(NamedKey::ArrowDown) => Button::DPadDown,
            Key::Named(NamedKey::ArrowLeft) => Button::DPadLeft,
            Key::Named(NamedKey::ArrowRight) => Button::DPadRight,
            Key::Named(NamedKey::Tab) => {
                self.focus = Some(
                    self.focus
                        .map_or_else(|| self.first_focus(), |i| (i + 1) % self.targets.len()),
                );
                return true;
            }
            _ => return false,
        };
        if matches!(button, Button::DPadUp | Button::DPadDown)
            && let Some((_, action)) = self.focus.and_then(|i| self.targets.get(i))
            && let Some(index) = self.list_targets.iter().position(|(_, a)| a == action)
        {
            let rects: Vec<_> = self.list_targets.iter().map(|(r, _)| *r).collect();
            if let Some(next) = gamepad::focus_step_strict(rects[index], button, &rects)
                && let Some(view) = self.list_view
            {
                let (rect, action) = self.list_targets[next];
                let scroll = if let Some(chooser) = &mut self.chooser {
                    &mut chooser.scroll
                } else if let Some(modal) = &mut self.catalog.project_modal {
                    &mut modal.scroll
                } else {
                    &mut self.catalog.scroll
                };
                *scroll = super::gesture::reveal(*scroll, rect, view);
                self.pending_focus = Some(action);
                self.focus = None;
                if let Some(window) = &self.window {
                    window.request_redraw();
                }
                return true;
            }
        }
        self.focus = Some(
            if let Some(index) = self.focus.filter(|i| *i < self.targets.len()) {
                let rects: Vec<_> = self.targets.iter().map(|(rect, _)| *rect).collect();
                gamepad::focus_step_rect(rects[index], button, &rects).unwrap_or(index)
            } else {
                self.first_focus()
            },
        );
        true
    }

    fn dialog_open(&self) -> bool {
        self.catalog.project_modal.is_some()
            || self.catalog.fm_modal.is_some()
            || self.chooser.is_some()
            || self.login.visible
            || self.setup_destination_open
            || self.diagnostics_modal_open
            || self.exit_confirmation
    }

    pub(super) fn draw_pages(&mut self) -> Result<()> {
        // Page drawing borrows `self` mutably (settings and the project modal do), so lend the
        // renderer and its resources out as plain locals while the frame is built, and put them
        // back whatever the result is.
        let Some(mut r) = self.renderer.take() else {
            return Ok(());
        };
        let Some(gui) = self.gui.take() else {
            self.renderer = Some(r);
            return Ok(());
        };
        let result = self.draw_pages_with(&mut r, &gui);
        self.renderer = Some(r);
        self.gui = Some(gui);
        result
    }

    /// Draws one launcher frame with the renderer lent out (see `draw_pages`).
    fn draw_pages_with(&mut self, r: &mut Renderer, gui: &game::UiResources) -> Result<()> {
        if r.suspended {
            return Ok(());
        }
        SLIDER_TRACK_TARGETS.with(|t| t.borrow_mut().clear());
        self.list_targets.clear();
        self.list_view = None;

        // Fullscreen MCPE + GoyControl Editor with Draggable Floating Menu Pod
        if let Some(tc) = &mut self.control_editor {
            self.targets.clear();
            let game_home = self.catalog.config.game_home(&self.home);
            let prev_cwd = std::env::current_dir().ok();
            let _ = std::env::set_current_dir(&game_home);
            let mut b = HudBatch::scratch([r.config.width, r.config.height]);
            tc.viewport(r.config.width, r.config.height);
            let profile_name = tc.settings.active_profile.clone();
            crate::ha_launcher::client::touch_ui::draw_hud_editor(
                tc,
                &mut b,
                &gui.atlas,
                &profile_name,
                None,
            );
            if let Some(prev) = prev_cwd {
                let _ = std::env::set_current_dir(prev);
            }
            let presented = r.render(&game::loading_frame(&b))?;
            self.frame_clock.surface_result(presented);
            if !presented && !b.patches.is_empty() {
                crate::ha_launcher::client::ui_theme::reset_atlas();
            }
            return Ok(());
        }

        let mut b = HudBatch::scratch([r.config.width, r.config.height]);
        let mut ui = Ui::mobile(&gui.atlas, &mut b, (0.0, 0.0));
        let held = self.mouse_down || self.drag.as_ref().is_some_and(|drag| !drag.moved);
        ui.pressed = if held && !crate::ha_launcher::client::ui_theme::motion::reduced_motion() {
            let density = ui.density;
            let x = self.cursor.0 as f32 / density;
            let y = self.cursor.1 as f32 / density;
            self.targets
                .iter()
                .rev()
                .find(|([l, t, w, h], _)| (*l..*l + *w).contains(&x) && (*t..*t + *h).contains(&y))
                .map(|(r, _)| *r)
        } else {
            None
        };
        self.targets.clear();
        // Keep ui.w and ui.h synchronized with Launcher::ui_density(). When the soft keyboard is
        // active, compute ime_top_dp and bias scroll offsets / modal Y positions instead of shrinking ui.h.
        let ime_top_dp = if self.catalog.editing.is_some() {
            crate::ha_launcher::native_ime::viewport_bottom()
                .map(|bottom_px| (bottom_px as f32 / ui.density).clamp(110.0, ui.h))
        } else {
            None
        };
        let (w, h) = (ui.w, ui.h);
        let active_th = crate::ha_launcher::client::ui_theme::active_theme();
        ui.draw_theme_background(0.0, 0.0, w, h, &active_th);

        let frame = journal_layout::Frame::new(w, h);
        let full_h = h;
        let h = frame.bottom;
        let [nx, ny, nav_w, nav_h] = frame.nav;
        let tab_w = nav_w / 4.0;
        let inset = frame.margin;
        let account_name = self
            .login
            .profile
            .as_deref()
            .unwrap_or(&self.catalog.config.name);
        let max_w = if frame.portrait {
            w - inset * 2.0 - 92.0
        } else {
            w - nx - nav_w - 12.0
        };
        let account_w = if frame.compact {
            48.0
        } else {
            (ui.measure(Face::Medium, 14.0, account_name) + 60.0)
                .clamp(102.0, 202.0)
                .min(max_w)
        };
        let account_x = w - if frame.compact { 8.0 } else { 12.0 } - account_w;
        if !frame.compact {
            ui.text(Face::SemiBold, 19.0, inset, 12.0, my3_text(), "Kyorin");
        }
        let current = if self.catalog.page.is_catalog() {
            Page::Installed
        } else {
            self.catalog.page
        };
        let sections = [
            (Page::Play, "Play"),
            (Page::Installed, "Library"),
            (Page::Skins, "Skins"),
            (Page::Settings, "Settings"),
        ];
        let index = sections
            .iter()
            .position(|(page, _)| *page == current)
            .unwrap_or_default();
        let has_any_modal = self.dialog_open();
        self.anim.step(
            self.catalog.page,
            self.catalog.settings_category,
            nx + tab_w * (index as f32 + 0.5),
            has_any_modal,
            self.catalog.sections,
        );
        ui.fill(0.0, 51.0, w, 1.0, active_th.border);
        if frame.portrait {
            ui.fill(0.0, ny, w, 1.0, active_th.border);
        }
        for (i, (page, label)) in sections.into_iter().enumerate() {
            let rect = [nx + i as f32 * tab_w, ny, tab_w, nav_h];
            let fg = if page == current {
                my3_text()
            } else {
                my3_muted()
            };
            if frame.portrait {
                ui.icon(
                    page_icon(page),
                    rect[0] + tab_w * 0.5 - 9.0,
                    ny + 8.0,
                    18.0,
                    fg,
                );
            }
            let offset = if frame.portrait { 23.0 } else { 0.0 };
            ui.centered_fit(
                if page == current {
                    Face::SemiBold
                } else {
                    Face::Medium
                },
                if is_ru() && tab_w < 76.0 {
                    10.5
                } else if frame.portrait {
                    12.5
                } else {
                    14.0
                },
                [rect[0], ny + offset, tab_w, nav_h - offset],
                fg,
                if is_ru() && page == Page::Installed && tab_w < 94.0 {
                    "Каталог"
                } else {
                    tr(label)
                },
            );
            self.targets.push((rect, Action::Page(page)));
        }
        ui.fill(
            self.anim
                .nav_center_x
                .clamp(nx + tab_w * 0.5, nx + nav_w - tab_w * 0.5)
                - 21.0,
            if frame.portrait { ny } else { 49.0 },
            42.0,
            3.0,
            active_th.accent,
        );
        ui.avatar_head_2d(
            account_x + if frame.compact { 10.0 } else { 4.0 },
            12.0,
            28.0,
            account_name,
        );
        if !frame.compact {
            let name = ui.fit_text(Face::Medium, 14.0, account_name, account_w - 58.0);
            ui.text(
                Face::Medium,
                14.0,
                account_x + 40.0,
                16.0,
                my3_text(),
                &name,
            );
        }
        if !self.catalog.busy() {
            if !frame.compact {
                ui.icon(
                    Icon::ChevronDown,
                    account_x + account_w - 14.0,
                    20.0,
                    12.0,
                    my3_muted(),
                );
            }
            self.targets
                .push(([account_x, 4.0, account_w, 44.0], Action::Account));
        }
        let content_x = frame.margin;
        let content_w = w - 2.0 * frame.margin;
        ui.h = h;
        let compact = content_w < 430.0;
        let page = self.catalog.page;
        let slide_y = self.anim.page_slide.min((h - 310.0).clamp(0.0, 8.0));

        // When any catalog item (Mod, Pack, Shader) is downloading/installing, take the entire
        // middle screen to show the MY3 downloading view with Speed, ETA, and Steps.
        if let Some((source_id, _)) = self
            .catalog
            .downloading
            .as_ref()
            .filter(|_| self.catalog.busy())
        {
            let frac = self.catalog.progress_fraction().clamp(0.0, 1.0);
            // Catalog fractions cover several phases. The per-kind size is an estimate,
            // not a byte counter, so it cannot produce measured MiB/s or an ETA.
            let title = if self.catalog.downloading_title.is_empty() {
                "Downloading add-on...".to_owned()
            } else {
                format!("Installing {}", self.catalog.downloading_title)
            };
            let sub_left = format!(
                "Minecraft 26.3 • {} • Profile {}",
                source_id.label(),
                self.catalog.config.profile + 1
            );
            let sub_right = format!("{:.0}%", frac * 100.0);
            let stage = self.catalog.progress_stage();
            draw_transfer(
                &mut ui,
                &mut self.targets,
                content_x,
                content_w,
                h,
                &title,
                &sub_left,
                &sub_right,
                "",
                "",
                0,
                &[],
                frac,
                &stage,
                self.catalog.is_paused(),
                self.catalog.transfer_controls_enabled(),
                Action::PauseCatalogDownload,
                Action::CancelCatalogDownload,
            );
        } else if page == Page::Play {
            use crate::ha_launcher::client::official_install::InstallStage;
            let installed = crate::ha_launcher::client::official_install::ready(&self.home);
            let installing = self.worker.is_some();
            let progress = *self
                .install
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if installing {
                let current = InstallStage::ALL
                    .iter()
                    .position(|s| *s == progress.stage)
                    .unwrap_or(0);
                let fraction = if progress.total > 0 {
                    progress.done as f32 / progress.total as f32
                } else {
                    0.0
                };
                let overall =
                    (current as f32 + fraction.clamp(0.0, 1.0)) / InstallStage::ALL.len() as f32;
                let paused = self.install_paused.load(Ordering::Relaxed);
                let sub_left = format!(
                    "Minecraft 26.3 • Profile {}",
                    self.catalog.config.profile + 1
                );
                let (sub_right, speed, eta) =
                    if progress.stage == InstallStage::Download && progress.total > 0 {
                        let done = progress.done as f64 / 1_048_576.0;
                        let total = progress.total as f64 / 1_048_576.0;
                        self.install_transfer.observe(done, paused);
                        (
                            format!("{done:.1} / {total:.1} MiB"),
                            self.install_transfer.speed_label(),
                            self.install_transfer.eta_label(done, total),
                        )
                    } else {
                        (String::new(), String::new(), String::new())
                    };
                draw_transfer(
                    &mut ui,
                    &mut self.targets,
                    content_x,
                    content_w,
                    h,
                    "Getting your game ready",
                    &sub_left,
                    &sub_right,
                    &speed,
                    &eta,
                    current,
                    &[
                        "Version", "Download", "Extract", "Worlds", "Controls", "Finish",
                    ],
                    overall,
                    progress.stage.label(),
                    paused,
                    true,
                    Action::PauseInstall,
                    Action::CancelInstall,
                );
            } else {
                self.draw_journal(&mut ui, content_x, content_w, h, installed);
            }
        } else if page == Page::Skins {
            self.wardrobe.draw(
                &mut ui,
                &mut self.targets,
                &mut self.list_targets,
                self.catalog.scroll,
                content_x,
                content_w,
                62.0 + slide_y,
            );
            self.list_view = Some(self.wardrobe.view);
            self.catalog.scroll = self.catalog.scroll.min(self.wardrobe.view[2]);
        } else if page.is_catalog() || page == Page::Installed {
            self.draw_library(&mut ui, content_x, content_w, h, compact, slide_y);
        } else {
            self.draw_settings_page(
                &mut ui, content_x, content_w, h, compact, slide_y, ime_top_dp,
            );
        }

        // Bottom status strip when not in a full-screen progress dialog.
        let in_progress_dialog = (page == Page::Play && self.worker.is_some())
            || (self.catalog.downloading.is_some() && self.catalog.busy());
        if !in_progress_dialog {
            let links = page == Page::Settings
                && self.catalog.settings_category == SettingsCategory::Overview;
            let edit_hud = page == Page::Play && !self.launching && !self.catalog.busy();
            let editor_w = 134.0;
            if edit_hud {
                button(
                    &mut ui,
                    &mut self.targets,
                    [content_x + content_w - editor_w, h - 43.0, editor_w, 42.0],
                    "Edit HUD",
                    Action::OpenControlEditor,
                    false,
                );
            }
            let mut status = self.error.as_deref().unwrap_or(&self.catalog.status);
            if status.is_empty() && page == Page::Play {
                status = &self.health_line;
            }
            if !status.is_empty() && page != Page::Skins {
                let width = if links {
                    (content_w - 164.0).max(60.0)
                } else if edit_hud {
                    content_w - editor_w - 10.0
                } else {
                    content_w
                };
                let fitted = ui.fit_text(Face::Regular, 12.5, status, width);
                if page == Page::Play
                    && fitted != status
                    && let Some(prefix) = fitted.strip_suffix("...")
                    && let Some(split) = prefix.rfind(' ')
                {
                    ui.text(
                        Face::Regular,
                        12.5,
                        content_x,
                        h - 42.0,
                        my3_muted(),
                        &status[..split],
                    );
                    let tail = ui.fit_text(Face::Regular, 12.5, &status[split + 1..], width);
                    ui.text(Face::Regular, 12.5, content_x, h - 24.0, my3_muted(), &tail);
                } else {
                    ui.text(
                        Face::Regular,
                        12.5,
                        content_x,
                        h - 32.0,
                        my3_muted(),
                        &fitted,
                    );
                }
            }
            if links {
                if status.is_empty() && content_w > h && content_w >= 380.0 {
                    ui.text_clipped(
                        Face::Regular,
                        12.0,
                        content_x,
                        h - 30.0,
                        content_w - 164.0,
                        my3_muted(),
                        &format!("Kyorin {}", self.app_version),
                    );
                }
                button(
                    &mut ui,
                    &mut self.targets,
                    [content_x + content_w - 154.0, h - 42.0, 76.0, 42.0],
                    "Discord",
                    Action::Discord,
                    false,
                );
                button(
                    &mut ui,
                    &mut self.targets,
                    [content_x + content_w - 72.0, h - 42.0, 72.0, 42.0],
                    "GitHub",
                    Action::Repository,
                    false,
                );
            }
        }

        // Sheets, confirmation dialogs and their gestures cover both page and navigation.
        ui.h = full_h;
        let h = full_h;
        // The covered page has just rebuilt its slider hit regions.
        if has_any_modal || in_progress_dialog || crate::ha_launcher::documents::busy() {
            clear_slider_input();
        }

        // Material You 3 Project Detail Modal (Versions, Modrinth Description, Gallery Screenshots)
        if self.catalog.project_modal.is_some() {
            self.draw_project_modal(&mut ui, w, h);
        }

        if self.login.visible {
            self.list_targets.clear();
            self.list_view = None;
            self.login.draw(
                &mut ui,
                &mut self.targets,
                &self.catalog.config.name,
                self.catalog.editing,
                self.anim.modal_anim,
            );
        }
        if let Some(chooser) = &mut self.chooser {
            chooser.draw(&mut ui, &mut self.targets, self.anim.modal_anim);
            self.list_targets = chooser.navigation(ui.w);
            self.list_view = Some(chooser.viewport(ui.h));
        }
        if let Some([top, bottom, maximum]) = self.list_view
            && maximum > 0.0
            && bottom > top
            && self.catalog.project_modal.is_none()
        {
            let scroll = self
                .chooser
                .as_ref()
                .map_or(self.catalog.scroll, |c| c.scroll);
            let height = bottom - top;
            let thumb = (height * height / (height + maximum)).max(20.0).min(height);
            let y = top + (height - thumb) * (scroll / maximum).clamp(0.0, 1.0);
            ui.rounded(w - 10.0, top, 4.0, height, 2.0, my3_border());
            ui.rounded(w - 10.0, y, 4.0, thumb, 2.0, my3_muted());
        }
        if self.catalog.fm_modal.is_some() {
            self.draw_fm_modal(&mut ui, w, h, ime_top_dp);
        }
        if self.diagnostics_modal_open {
            self.draw_diagnostics_summary_modal(&mut ui, w, h);
        }
        if self.setup_destination_open {
            self.targets.clear();
            self.list_targets.clear();
            self.list_view = None;
            ui.fill(
                0.0,
                0.0,
                w,
                h,
                crate::ha_launcher::client::hud::rgba(0, 0, 0, 180),
            );
            let split = w >= 460.0 && w > h;
            let width = (w - 24.0).min(if split { 660.0 } else { 420.0 });
            let height = if split { 200.0 } else { 264.0 };
            let x = (w - width) * 0.5;
            let y = (h - height) * 0.5;
            ui.rounded(x, y, width, height, 8.0, my3_surface());
            let bw = if split { width * 0.39 } else { width - 32.0 };
            let bx = x + width - 16.0 - bw;
            let by = y + height - 176.0;
            let left = x + 16.0;
            let top = if split { y + 44.0 } else { y + 12.0 };
            let text_w = if split { bx - left - 12.0 } else { bw };
            let heading = ui.fit_text(Face::SemiBold, 22.0, tr("After installation"), text_w);
            ui.text(Face::SemiBold, 22.0, left, top, my3_text(), &heading);
            for (i, line) in [
                tr("Choose what opens next."),
                tr("Your choice starts the download."),
            ]
            .iter()
            .enumerate()
            {
                ui.text_clipped(
                    Face::Regular,
                    13.0,
                    left,
                    top + 32.0 + i as f32 * 18.0,
                    text_w,
                    my3_muted(),
                    line,
                );
            }
            for (index, (label, action, primary)) in [
                (
                    "Open launcher",
                    Action::ChooseSetupDestination(false),
                    !self.catalog.config.open_directly,
                ),
                (
                    "Start game",
                    Action::ChooseSetupDestination(true),
                    self.catalog.config.open_directly,
                ),
                ("Cancel", Action::Dismiss, false),
            ]
            .into_iter()
            .enumerate()
            {
                button(
                    &mut ui,
                    &mut self.targets,
                    [bx, by + index as f32 * 56.0, bw, 48.0],
                    label,
                    action,
                    primary,
                );
            }
        }
        if self.exit_confirmation {
            self.targets.clear();
            self.list_targets.clear();
            self.list_view = None;
            let modal_t = self.anim.modal_anim.clamp(0.2, 1.0);
            ui.rounded(
                0.0,
                0.0,
                w,
                h,
                0.0,
                crate::ha_launcher::client::hud::rgba(0, 0, 0, (180.0 * modal_t) as u8),
            );
            let scale_in = 0.94 + 0.06 * modal_t;
            let width = (w - 32.0).min(360.0) * scale_in;
            let x = (w - width) * 0.5;
            let y = (h - 160.0) * 0.5 + (1.0 - modal_t) * 8.0;
            ui.rounded(x, y, width, 160.0, 8.0, my3_surface());
            ui.border(x, y, width, 160.0, 8.0, my3_border());
            ui.text(
                Face::SemiBold,
                20.0,
                x + 22.0,
                y + 24.0,
                my3_text(),
                "Exit Kyorin?",
            );
            let bw = (width - 52.0) * 0.5;
            button(
                &mut ui,
                &mut self.targets,
                [x + 20.0, y + 94.0, bw, 42.0],
                "Cancel",
                Action::Dismiss,
                false,
            );
            button(
                &mut ui,
                &mut self.targets,
                [x + 32.0 + bw, y + 94.0, bw, 42.0],
                "Exit",
                Action::ConfirmExit,
                true,
            );
        }
        if let Some(action) = self.pending_focus.take() {
            self.focus = self.targets.iter().position(|(_, a)| *a == action);
        }
        if let Some(index) = self.focus
            && let Some(([x, y, w, h], _)) = self.targets.get(index)
        {
            slate_corners(&mut ui, [*x - 2.0, *y - 2.0, *w + 4.0, *h + 4.0]);
            self.cursor = (
                f64::from((x + w / 2.0) * ui.density),
                f64::from((y + h / 2.0) * ui.density),
            );
        }
        if self.mouse_down || self.drag.as_ref().is_some_and(|drag| !drag.moved) {
            let point = [
                self.cursor.0 as f32 / ui.density,
                self.cursor.1 as f32 / ui.density,
            ];
            if let Some(([x, y, w, h], _)) = self.targets.iter().rev().find(|(rect, _)| {
                point[0] >= rect[0]
                    && point[0] <= rect[0] + rect[2]
                    && point[1] >= rect[1]
                    && point[1] <= rect[1] + rect[3]
            }) {
                ui.rounded(
                    *x,
                    *y,
                    *w,
                    *h,
                    5.0,
                    crate::ha_launcher::client::hud::rgba(255, 255, 255, 20),
                );
            }
        }
        if !self.mouse_down
            && self.drag.is_none()
            && let Some((action, time)) = self.feedback
            && time.elapsed() < super::pacing::HIGHLIGHT
            && let Some(([x, y, w, h], _)) = self.targets.iter().find(|(_, a)| *a == action)
        {
            ui.rounded(
                *x,
                *y,
                *w,
                *h,
                5.0,
                crate::ha_launcher::client::hud::rgba(255, 255, 255, 20),
            );
        }
        crate::ha_launcher::documents::draw_ui(&mut ui);
        ui.finish();

        let presented = r.render(&game::loading_frame(&b))?;
        self.frame_clock.surface_result(presented);
        if !presented && !b.patches.is_empty() {
            // A suspended/lost surface skips the frame, including its glyph
            // uploads. Rebuild them next time instead of caching invisible text.
            crate::ha_launcher::client::ui_theme::reset_atlas();
        }
        Ok(())
    }

    fn draw_library(
        &mut self,
        ui: &mut Ui,
        content_x: f32,
        content_w: f32,
        h: f32,
        compact: bool,
        slide_y: f32,
    ) {
        use crate::ha_launcher::catalog::InstalledSubTab;
        let page = self.catalog.page;
        let files = page == Page::Installed
            && self.catalog.installed_sub_tab == InstalledSubTab::FileManager;
        let header = 52.0 + slide_y;
        let short = content_w < 310.0;
        let tabs = [
            (
                if content_w < 250.0 || (is_ru() && content_w < 440.0) {
                    "Mine"
                } else {
                    "Installed"
                },
                Page::Installed,
                if is_ru() {
                    if content_w < 440.0 { 0.77 } else { 1.45 }
                } else {
                    1.18
                },
            ),
            ("Mods", Page::Mods, 0.90),
            (
                if content_w >= 540.0 {
                    "Resource packs"
                } else {
                    "Packs"
                },
                Page::Packs,
                if content_w >= 540.0 { 1.70 } else { 0.96 },
            ),
            ("Shaders", Page::Shaders, if is_ru() { 1.35 } else { 1.20 }),
            ("Files", Page::Installed, if is_ru() { 1.02 } else { 0.83 }),
        ];
        let unit = content_w.min(650.0) / tabs.iter().map(|t| t.2).sum::<f32>();
        let mut x = content_x;
        ui.fill(content_x, header + 43.0, content_w, 1.0, my3_border());
        for (i, (name, destination, weight)) in tabs.into_iter().enumerate() {
            let rect = [x, header, unit * weight, 44.0];
            let selected = if files {
                i == 4
            } else {
                i != 4 && destination == page
            };
            ui.centered_fit(
                Face::Medium,
                if is_ru() && content_w < 270.0 {
                    10.0
                } else if short {
                    12.0
                } else {
                    14.0
                },
                rect,
                if selected { my3_text() } else { my3_muted() },
                tr(name),
            );
            if selected {
                ui.fill(x, header + 42.0, rect[2], 2.0, my3_accent());
            }
            let action = if i == 4 {
                Action::SetInstalledSubTab(InstalledSubTab::FileManager)
            } else {
                Action::Page(destination)
            };
            self.targets.push((rect, action));
            x += rect[2];
        }
        if page == Page::Installed {
            self.draw_installed(ui, content_x, content_w, h, compact, slide_y);
            return;
        }

        // Browse the active source without replacing the library navigation.
        use crate::ha_launcher::client::content_files::Kind;
        use crate::ha_launcher::shader_catalog::Origin;
        let kind = match page {
            Page::Mods => Kind::Mods,
            Page::Shaders => Kind::Shaders,
            _ => Kind::Packs,
        };
        let low = h < 310.0;
        let search_y = header + if low { 44.0 } else { 52.0 };
        let sources = page == Page::Shaders;
        let controls_w = if sources { 370.0 } else { 174.0 };
        let inline = content_w >= controls_w + 272.0;
        let tools_w = if inline { controls_w } else { content_w };
        let tools_x = content_x + content_w - tools_w;
        let tools_y = if inline {
            search_y
        } else {
            search_y + if low { 40.0 } else { 48.0 }
        };
        let tool_h = if low { 40.0 } else { 44.0 };
        let search_w = if inline {
            content_w - tools_w - 8.0
        } else {
            content_w
        };
        let link = page == Page::Mods && self.catalog.query.trim().starts_with("https://");
        let go_w = if link { 106.0 } else { 78.0 };
        let field = ui.text_field(
            content_x,
            search_y,
            search_w - go_w - 6.0,
            tool_h,
            "",
            &self.catalog.query,
            match page {
                Page::Mods => tr("Search mods or paste a .smod link"),
                Page::Shaders => tr("Search shaders"),
                _ => tr("Search resource packs"),
            },
            self.catalog.editing == Some("search"),
        );
        self.targets.push((field, Action::Field("search")));
        button(
            ui,
            &mut self.targets,
            [content_x + search_w - go_w, search_y, go_w, tool_h],
            if link { "Import .smod" } else { "Search" },
            Action::Search,
            true,
        );
        let source_w = if sources {
            (tools_w * 0.54).min(208.0)
        } else {
            0.0
        };
        if sources {
            for (i, origin) in [Origin::Sunrise, Origin::Modrinth].into_iter().enumerate() {
                let w = source_w * 0.5;
                let active = self.catalog.config.shader_source == origin;
                let rect = [tools_x + i as f32 * w, tools_y, w, tool_h];
                if active {
                    ui.fill(
                        rect[0] + 5.0,
                        tools_y + tool_h - 2.0,
                        w - 10.0,
                        1.0,
                        my3_accent(),
                    );
                }
                ui.centered_fit(
                    Face::Medium,
                    if w < 78.0 { 12.0 } else { 14.0 },
                    rect,
                    if active { my3_accent() } else { my3_muted() },
                    origin.source().label(),
                );
                self.targets.push((rect, Action::ShaderSource(origin)));
            }
        }
        let tool_w = (tools_w - source_w - 6.0) * 0.5;
        for (i, (label, action)) in [
            ("Folder", Action::OpenFolder(kind)),
            ("Import", Action::Import(kind)),
        ]
        .into_iter()
        .enumerate()
        {
            let rect = [
                tools_x + source_w + i as f32 * (tool_w + 6.0),
                tools_y,
                tool_w,
                tool_h,
            ];
            ui.centered_fit(
                Face::Medium,
                if is_ru() && rect[2] < 55.0 {
                    10.5
                } else {
                    13.0
                },
                rect,
                my3_text(),
                tr(label),
            );
            self.targets.push((rect, action));
        }
        let bundled: Vec<_> = if page == Page::Mods && self.catalog.offset == 0 {
            let query = self.catalog.query.to_lowercase();
            crate::ha_launcher::client::mod_list::ANDROID_BUNDLED
                .into_iter()
                .filter(|(id, title, _)| {
                    id.contains(&query) || title.to_lowercase().contains(&query)
                })
                .collect()
        } else {
            Vec::new()
        };
        let catalog_rows: Vec<_> = self
            .catalog
            .results
            .iter()
            .enumerate()
            .filter(|(_, p)| {
                !(page == Page::Mods
                    && p.source == crate::ha_launcher::browser::SourceId::Sunrise
                    && crate::ha_launcher::client::mod_list::ANDROID_BUNDLED
                        .iter()
                        .any(|(id, _, _)| *id == p.id))
            })
            .collect();

        let top = tools_y + tool_h + if low { 2.0 } else { 5.0 };
        let bottom = h - 42.0;
        let row_h = if bottom - top < 67.0 { 50.0 } else { 70.0 };
        let count = bundled.len() + catalog_rows.len();
        let pager = self.catalog.offset > 0 || !self.catalog.results.is_empty();
        let total = count.max(1) as f32 * row_h + if pager { 46.0 } else { 0.0 };
        let max_scroll = (total - (bottom - top)).max(0.0);
        self.catalog.scroll = self.catalog.scroll.clamp(0.0, max_scroll);
        self.list_view = Some([top, bottom, max_scroll]);
        let origin = top - self.catalog.scroll;
        ui.set_clip(Some([content_x, top, content_w, (bottom - top).max(1.0)]));
        if count == 0 {
            let message = if self.catalog.busy() {
                "Searching…"
            } else if link {
                "Tap Import .smod to download this mod."
            } else if self.catalog.offset > 0 {
                "No more results."
            } else if self.catalog.query.is_empty() {
                "No items available."
            } else {
                "No matches. Try another name."
            };
            ui.text_clipped(
                Face::Medium,
                14.0,
                content_x,
                top + 8.0,
                content_w,
                my3_muted(),
                tr(message),
            );
        }
        // Keep the catalogue's original index: built-ins may hide duplicate search results.
        for row in 0..count {
            let y = origin + row as f32 * row_h;
            let (id, title, description, details, install, label, state, source) =
                if let Some(&(id, title, desc)) = bundled.get(row) {
                    let enabled = self.catalog.bundled_enabled.contains(id);
                    (
                        id,
                        title,
                        desc,
                        Action::OpenBundledProject(id),
                        Action::ToggleBundled(id),
                        if enabled { "Disable" } else { "Enable" },
                        None,
                        tr("Built in").to_string(),
                    )
                } else {
                    let (i, p) = catalog_rows[row - bundled.len()];
                    let source = if p.downloads > 0 {
                        if is_ru() {
                            format!("{} · ↓ {}", p.source.label(), format_downloads(p.downloads))
                        } else {
                            format!(
                                "{} · {} downloads",
                                p.source.label(),
                                format_downloads(p.downloads)
                            )
                        }
                    } else {
                        p.source.label().to_string()
                    };
                    (
                        p.id.as_str(),
                        p.title.as_str(),
                        p.summary.as_str(),
                        Action::OpenProject(i),
                        Action::Install(i),
                        self.catalog.install_button(p),
                        self.catalog.download_label(p),
                        source,
                    )
                };
            let action_w = if is_ru() {
                112.0
            } else if short {
                76.0
            } else {
                98.0
            };
            let info_rect = [content_x, y, content_w - action_w - 6.0, row_h - 1.0];
            let action_rect = [
                content_x + content_w - action_w,
                y + (row_h - 44.0) * 0.5,
                action_w,
                44.0,
            ];
            self.list_targets.push((info_rect, details));
            if state.is_none() {
                self.list_targets.push((action_rect, install));
            }
            if y + row_h <= top || y >= bottom {
                continue;
            }
            ui.fill(content_x, y + row_h - 1.0, content_w, 1.0, my3_border());
            let mut tx = content_x;
            if content_w >= 340.0 {
                let side = if row_h < 60.0 { 32.0 } else { 44.0 };
                let iy = y + (row_h - side) * 0.5;
                if !self.catalog.icons.get(id).is_some_and(|(iw, ih, rgba)| {
                    ui.image(id, *iw, *ih, rgba, content_x, iy, side, side)
                }) {
                    ui.icon(
                        page_icon(page),
                        content_x + (side - 20.0) * 0.5,
                        y + (row_h - 20.0) * 0.5,
                        20.0,
                        my3_muted(),
                    );
                }
                tx += side + 10.0;
            }
            let width = action_rect[0] - tx - 8.0;
            ui.text_clipped(Face::SemiBold, 15.0, tx, y + 4.0, width, my3_text(), title);
            if row_h > 60.0 {
                let summary = self
                    .catalog
                    .enriched_summaries
                    .get(id)
                    .map_or(description, String::as_str);
                ui.text_clipped(
                    Face::Regular,
                    12.5,
                    tx,
                    y + 25.0,
                    width,
                    my3_muted(),
                    summary,
                );
            }
            ui.text_clipped(
                Face::Regular,
                12.0,
                tx,
                y + row_h - 23.0,
                width,
                my3_muted(),
                &source,
            );
            if let Some(c) = ui.clip_rect(info_rect) {
                self.targets.push((c, details));
            }
            if let Some(state) = state {
                ui.centered_fit(Face::Medium, 12.0, action_rect, my3_muted(), tr(&state));
                if let Some(c) = ui.clip_rect(action_rect) {
                    self.targets.push((c, details));
                }
            } else {
                button(ui, &mut self.targets, action_rect, label, install, false);
            }
        }
        if pager {
            let y = origin + count.max(1) as f32 * row_h + 4.0;
            let width = (content_w * 0.4).min(118.0);
            let page_no = self.catalog.offset / 12 + 1;
            ui.centered_fit(
                Face::Medium,
                13.0,
                [content_x + width, y, content_w - 2.0 * width, 38.0],
                my3_muted(),
                &page_no.to_string(),
            );
            for (x, label, action, available) in [
                (
                    content_x,
                    "Previous",
                    Action::Previous,
                    self.catalog.offset > 0,
                ),
                (
                    content_x + content_w - width,
                    "Next",
                    Action::Next,
                    !self.catalog.results.is_empty(),
                ),
            ] {
                if available {
                    let rect = [x, y, width, 38.0];
                    self.list_targets.push((rect, action));
                    button(ui, &mut self.targets, rect, label, action, false);
                }
            }
        }
        ui.set_clip(None);
    }

    fn draw_installed(
        &mut self,
        ui: &mut Ui,
        content_x: f32,
        content_w: f32,
        h: f32,
        compact: bool,
        slide_y: f32,
    ) {
        use crate::ha_launcher::catalog::{InstalledFilter, InstalledSubTab};
        use crate::ha_launcher::client::content_files::Kind;

        if self.catalog.installed_sub_tab == InstalledSubTab::Library {
            let row1_y = 106.0 + slide_y;
            let inline = content_w >= 388.0;
            let tools_y = if inline { row1_y } else { row1_y + 44.0 };
            let tools_w = if inline {
                (content_w * 0.6).min(332.0)
            } else {
                content_w
            };
            let search_w = if inline {
                content_w - tools_w - 8.0
            } else {
                content_w
            };
            let search = ui.text_field(
                content_x,
                row1_y,
                search_w,
                38.0,
                "",
                &self.catalog.installed_query,
                tr("Search installed"),
                self.catalog.editing == Some("installed_search"),
            );
            self.targets
                .push((search, Action::Field("installed_search")));
            let sort = self.catalog.installed_sort.label();
            let filter = self.catalog.installed_filter;
            let filters = InstalledFilter::ALL;
            let current = filters
                .iter()
                .position(|f| *f == filter)
                .unwrap_or_default();
            let next = filters[(current + 1) % filters.len()];
            let kind = match filter {
                InstalledFilter::Mods | InstalledFilter::All => Kind::Mods,
                InstalledFilter::Packs => Kind::Packs,
                InstalledFilter::Shaders => Kind::Shaders,
            };
            let name = if filter == InstalledFilter::Packs {
                "Packs"
            } else {
                filter.label()
            };
            let filter_label = if tools_w < 298.0 {
                if filter == InstalledFilter::All {
                    "All types"
                } else {
                    name
                }
                .to_string()
            } else {
                if is_ru() {
                    format!("Тип: {}", tr(name))
                } else {
                    format!("Type: {name}")
                }
            };
            let sort_label = if tools_w < 298.0 {
                sort.strip_prefix("Sort: ").unwrap_or(sort)
            } else {
                sort
            };
            let x = content_x + content_w - tools_w;
            let imp_w = if tools_w < 298.0 { 64.0 } else { 78.0 };
            let cell = (tools_w - imp_w - 12.0) * 0.5;
            for (i, (label, action)) in [
                (filter_label.as_str(), Action::SetInstalledFilter(next)),
                (sort_label, Action::CycleInstalledSort),
            ]
            .into_iter()
            .enumerate()
            {
                let rect = [x + i as f32 * (cell + 6.0), tools_y, cell, 38.0];
                ui.centered_fit(
                    Face::Medium,
                    if is_ru() && rect[2] < 55.0 {
                        10.5
                    } else {
                        13.0
                    },
                    rect,
                    my3_text(),
                    tr(label),
                );
                self.targets.push((rect, action));
            }
            button(
                ui,
                &mut self.targets,
                [x + tools_w - imp_w, tools_y, imp_w, 38.0],
                "Import",
                Action::Import(kind),
                false,
            );
            // Filtered items list
            let q = self.catalog.installed_query.trim().to_lowercase();
            let filtered: Vec<_> = self
                .catalog
                .local
                .iter()
                .enumerate()
                .filter(|(_, item)| {
                    self.catalog.installed_filter.matches(item.kind)
                        && (q.is_empty()
                            || item.title.to_lowercase().contains(&q)
                            || item.file.to_lowercase().contains(&q)
                            || item.subtitle.to_lowercase().contains(&q))
                })
                .collect();

            let top = tools_y + 44.0;
            let bottom = h - 42.0;
            if filtered.is_empty() {
                self.list_view = None;
                let (title, hint) = if self.catalog.local.is_empty() {
                    ("No add-ons installed", "Pick a type and import a file.")
                } else {
                    ("No matches", "Change the name or file type.")
                };
                ui.text_clipped(
                    Face::Medium,
                    15.0,
                    content_x,
                    top + 5.0,
                    content_w,
                    my3_text(),
                    tr(title),
                );
                ui.text_clipped(
                    Face::Regular,
                    12.0,
                    content_x,
                    top + 27.0,
                    content_w,
                    my3_muted(),
                    tr(hint),
                );
                if self.catalog.local.is_empty() && bottom - top >= 94.0 {
                    let (label, destination) = match filter {
                        InstalledFilter::All | InstalledFilter::Mods => ("Browse mods", Page::Mods),
                        InstalledFilter::Packs => ("Browse resource packs", Page::Packs),
                        InstalledFilter::Shaders => ("Browse shaders", Page::Shaders),
                    };
                    button(
                        ui,
                        &mut self.targets,
                        [content_x, top + 54.0, content_w.min(208.0), 40.0],
                        label,
                        Action::Page(destination),
                        true,
                    );
                }
                return;
            }

            let stacked = content_w < 388.0;
            let row_h = if stacked { 94.0 } else { 60.0 };
            let total_h = filtered.len() as f32 * row_h;
            let max_scroll = (total_h - (bottom - top)).max(0.0);
            self.catalog.scroll = self.catalog.scroll.clamp(0.0, max_scroll);
            self.list_view = Some([top, bottom, max_scroll]);

            ui.set_clip(Some([
                content_x - 2.0,
                top,
                content_w + 4.0,
                (bottom - top).max(1.0),
            ]));
            for (row_idx, (orig_idx, item)) in filtered.into_iter().enumerate() {
                let y = top + row_idx as f32 * row_h - self.catalog.scroll;
                let card_h = row_h - 2.0;
                let control_y = y + if stacked { 46.0 } else { 9.0 };
                let right = content_x + content_w;
                let toggle_r = [right - 218.0, control_y, 56.0, 40.0];
                let export_r = [right - 154.0, control_y, 72.0, 40.0];
                let delete_r = [right - 74.0, control_y, 74.0, 40.0];
                self.list_targets
                    .push((toggle_r, Action::ToggleLocal(orig_idx)));
                self.list_targets
                    .push((export_r, Action::ExportLocal(orig_idx)));
                self.list_targets
                    .push((delete_r, Action::DeleteLocal(orig_idx)));

                if y + card_h < top || y > bottom {
                    continue;
                }
                ui.fill(content_x, y + card_h, content_w, 1.0, my3_border());
                let text_w = if stacked {
                    content_w
                } else {
                    content_w - 226.0
                };
                ui.text_clipped(
                    Face::Medium,
                    15.0,
                    content_x,
                    y + 5.0,
                    text_w,
                    my3_text(),
                    &item.title,
                );
                ui.text_clipped(
                    Face::Regular,
                    12.0,
                    content_x,
                    y + 26.0,
                    text_w,
                    my3_muted(),
                    &format!("{} · {}", item.badge, item.subtitle),
                );
                toggle(
                    ui,
                    &mut self.targets,
                    toggle_r,
                    item.enabled,
                    Action::ToggleLocal(orig_idx),
                );
                button(
                    ui,
                    &mut self.targets,
                    export_r,
                    "Export",
                    Action::ExportLocal(orig_idx),
                    false,
                );
                button(
                    ui,
                    &mut self.targets,
                    delete_r,
                    "Delete",
                    Action::DeleteLocal(orig_idx),
                    false,
                );
            }
            ui.set_clip(None);
            return;
        }

        // ---- Sub-View 2: Integrated Mini File Manager (`InstalledSubTab::FileManager`) ----
        // Row 1: Back, Forward, Up + Clickable Breadcrumb Trail + Import & New Folder CTAs
        let nav_y = 106.0 + slide_y;
        let nav_btn_w = 32.0;
        let has_back = !self.catalog.fm_back_stack.is_empty();
        let has_fwd = !self.catalog.fm_forward_stack.is_empty();
        let has_up = !self.catalog.fm_current_dir.is_empty();
        button(
            ui,
            &mut self.targets,
            [content_x, nav_y, nav_btn_w, 30.0],
            "←",
            Action::FmBack,
            has_back,
        );
        button(
            ui,
            &mut self.targets,
            [content_x + 36.0, nav_y, nav_btn_w, 30.0],
            "→",
            Action::FmForward,
            has_fwd,
        );
        button(
            ui,
            &mut self.targets,
            [content_x + 72.0, nav_y, nav_btn_w, 30.0],
            "↑",
            Action::FmUp,
            has_up,
        );

        let right_cta_w = (content_w - 110.0).min(if compact { 148.0 } else { 172.0 });
        let imp_btn_w = (right_cta_w - 6.0) * 0.48;
        let new_folder_w = right_cta_w - 6.0 - imp_btn_w;
        button(
            ui,
            &mut self.targets,
            [content_x + content_w - right_cta_w, nav_y, imp_btn_w, 30.0],
            "Import",
            Action::FmImportHere,
            true,
        );
        button(
            ui,
            &mut self.targets,
            [
                content_x + content_w - new_folder_w,
                nav_y,
                new_folder_w,
                30.0,
            ],
            "+ Folder",
            Action::FmOpenNewFolder,
            false,
        );

        // Keep navigation pinned while short screens scroll the tools with the files.
        let top = nav_y + 34.0;
        let bottom = h - 42.0;
        let separate_path = content_w < 364.0;
        let stacked = content_w < 390.0;
        let cols = if content_w < 480.0 { 4 } else { 8 };
        let row_h = if stacked { 92.0 } else { 52.0 };
        let step = 40.0;
        let root_dirs = crate::ha_launcher::document_store::FM_ROOT_DIRS;
        let root_h = root_dirs.len().div_ceil(cols) as f32 * step;
        let path_h = if separate_path { 34.0 } else { 0.0 };
        let entry_offset = path_h + root_h + 8usize.div_ceil(cols) as f32 * step;
        let total_h = entry_offset + self.catalog.fm_entries.len().max(1) as f32 * row_h;
        let max_scroll = (total_h - (bottom - top)).max(0.0);
        self.catalog.scroll = self.catalog.scroll.clamp(0.0, max_scroll);
        self.list_view = Some([top, bottom, max_scroll]);
        let clip = [content_x, top, content_w, (bottom - top).max(1.0)];
        let origin = top - self.catalog.scroll;
        let (bc_x, bc_w, nav_y) = if separate_path {
            ui.set_clip(Some(clip));
            (content_x, content_w, origin)
        } else {
            (content_x + 110.0, content_w - right_cta_w - 118.0, nav_y)
        };
        let mut cur_bx = bc_x + 6.0;
        let root_lbl = format!("P{}", self.catalog.config.profile + 1);
        let root_bw = (ui.measure(Face::SemiBold, 11.5, &root_lbl) + 12.0).min(bc_w - 10.0);
        let root_br = [cur_bx, nav_y + 4.0, root_bw, 22.0];
        ui.centered_fit(Face::SemiBold, 11.0, root_br, my3_accent(), &root_lbl);
        if separate_path {
            self.list_targets.push((root_br, Action::FmBreadcrumb(0)));
        }
        if let Some(c) = ui.clip_rect(root_br) {
            self.targets.push((c, Action::FmBreadcrumb(0)));
        }
        cur_bx += root_bw + 4.0;

        if !self.catalog.fm_current_dir.is_empty() {
            let parts: Vec<&str> = self
                .catalog
                .fm_current_dir
                .split('/')
                .filter(|s| !s.is_empty())
                .collect();
            for (idx, seg) in parts.iter().enumerate() {
                if cur_bx + 28.0 > bc_x + bc_w {
                    break;
                }
                ui.text(Face::Regular, 11.0, cur_bx, nav_y + 7.0, my3_muted(), "/");
                cur_bx += 8.0;
                let avail = (bc_x + bc_w - 6.0 - cur_bx).max(24.0);
                let fit_seg = ui.fit_text(Face::Medium, 11.0, seg, (avail - 10.0).max(16.0));
                let seg_w = (ui.measure(Face::Medium, 11.0, &fit_seg) + 10.0).min(avail);
                let seg_r = [cur_bx, nav_y + 4.0, seg_w, 22.0];
                let is_last = idx + 1 == parts.len();
                ui.centered_fit(
                    Face::Medium,
                    11.0,
                    seg_r,
                    if is_last { my3_text() } else { my3_muted() },
                    &fit_seg,
                );
                if separate_path {
                    self.list_targets
                        .push((seg_r, Action::FmBreadcrumb(idx + 1)));
                }
                if let Some(c) = ui.clip_rect(seg_r) {
                    self.targets.push((c, Action::FmBreadcrumb(idx + 1)));
                }
                cur_bx += seg_w + 4.0;
            }
        }

        ui.set_clip(Some(clip));
        let root_y = origin + path_h;
        let gap = 4.0;
        let cell_w = (content_w + gap) / cols as f32 - gap;
        let cell = |i: usize, y: f32| {
            [
                content_x + (i % cols) as f32 * (cell_w + gap),
                y + (i / cols) as f32 * step,
                cell_w,
                step - gap,
            ]
        };
        for (i, (rel, label)) in root_dirs.iter().enumerate() {
            let rect = cell(i, root_y);
            self.list_targets.push((rect, Action::FmNavigateRoot(rel)));
            let active = self.catalog.fm_current_dir == *rel
                || (!rel.is_empty()
                    && self
                        .catalog
                        .fm_current_dir
                        .strip_prefix(*rel)
                        .is_some_and(|rest| rest.starts_with('/')));
            button(
                ui,
                &mut self.targets,
                rect,
                label,
                Action::FmNavigateRoot(rel),
                active,
            );
        }

        // Row 3: Multi-Select & Clipboard Action Toolbar
        let tool_y = root_y + root_h;
        let sel_count = self.catalog.fm_selected.len();
        let clip_count = self
            .catalog
            .fm_clipboard
            .as_ref()
            .map_or(0, |(v, _)| v.len());
        let paste_label = if clip_count > 0 {
            format!("Paste ({clip_count})")
        } else {
            "Paste".into()
        };
        let del_label = if sel_count > 0 {
            format!("Delete ({sel_count})")
        } else {
            "Delete".into()
        };
        let tools: [(&str, Action, bool); 8] = [
            ("All", Action::FmSelectAll, false),
            ("Clear", Action::FmClearSelection, false),
            ("Copy", Action::FmCopy, sel_count > 0),
            ("Cut", Action::FmCut, sel_count > 0),
            (&paste_label, Action::FmPaste, clip_count > 0),
            ("Rename", Action::FmOpenRenameSelected, sel_count == 1),
            ("Export", Action::FmExportSelected, sel_count > 0),
            (&del_label, Action::FmRequestDeleteSelected, sel_count > 0),
        ];
        for (i, (lbl, act, hi)) in tools.into_iter().enumerate() {
            let rect = cell(i, tool_y);
            self.list_targets.push((rect, act));
            button(ui, &mut self.targets, rect, lbl, act, hi);
        }
        let start = origin + entry_offset;
        if self.catalog.fm_entries.is_empty() {
            ui.text_clipped(
                Face::Medium,
                15.0,
                content_x,
                start + 8.0,
                content_w,
                my3_muted(),
                tr("This folder is empty"),
            );
        }
        let entries_len = self.catalog.fm_entries.len();
        for idx in 0..entries_len {
            let y = start + idx as f32 * row_h;
            let card_h = row_h - 4.0;
            let entry = &self.catalog.fm_entries[idx];
            let selected = self.catalog.fm_selected.contains(&entry.rel_path);
            let check_r = [content_x, y + 2.0, 40.0, 42.0];
            let actions_w = if stacked {
                content_w
            } else if compact {
                178.0
            } else {
                220.0
            };
            let open_w = if stacked {
                content_w - 40.0
            } else {
                content_w - 44.0 - actions_w
            };
            let open_r = [content_x + 40.0, y, open_w, 44.0];
            let btn_w = (actions_w - 8.0) / 3.0;
            let ay = y + if stacked { 46.0 } else { 4.0 };
            let info_r = [content_x + content_w - actions_w, ay, btn_w, 40.0];
            let ren_r = [info_r[0] + btn_w + 4.0, ay, btn_w, 40.0];
            let del_r = [ren_r[0] + btn_w + 4.0, ay, btn_w, 40.0];

            self.list_targets.push((open_r, Action::FmOpenEntry(idx)));
            self.list_targets
                .push((check_r, Action::FmToggleSelect(idx)));
            self.list_targets.push((info_r, Action::FmOpenDetails(idx)));
            self.list_targets.push((ren_r, Action::FmOpenRename(idx)));
            self.list_targets
                .push((del_r, Action::FmRequestDeleteSingle(idx)));

            if y + card_h < top || y > bottom {
                continue;
            }
            if selected {
                ui.fill(content_x, y, content_w, card_h, my3_nav_active());
            }
            ui.fill(content_x, y + card_h, content_w, 1.0, my3_border());
            ui.m3_checkbox(content_x + 11.0, y + 13.0, 20.0, selected, "");
            if let Some(c) = ui.clip_rect(check_r) {
                self.targets.push((c, Action::FmToggleSelect(idx)));
            }

            let entry_icon = if entry.is_dir {
                Icon::Folder
            } else if entry.name.ends_with(".smod") || entry.name.ends_with(".jar") {
                Icon::Mods
            } else if entry.name.ends_with(".sshader") {
                Icon::Shaders
            } else if entry.name.ends_with(".zip") {
                Icon::Packs
            } else {
                Icon::FileText
            };
            ui.icon(
                entry_icon,
                content_x + 46.0,
                y + 15.0,
                16.0,
                if entry.is_dir {
                    my3_accent()
                } else {
                    my3_text()
                },
            );

            let tx = content_x + 78.0;
            let max_tw = open_w - 42.0;
            ui.text_clipped(
                Face::SemiBold,
                13.5,
                tx,
                y + 5.0,
                max_tw,
                my3_text(),
                &entry.name,
            );
            let meta_line = if entry.is_dir {
                format!("Folder · {} items", entry.size_bytes)
            } else {
                format!(
                    "{}  •  {}  •  {}",
                    entry.kind_label,
                    crate::ha_launcher::catalog::format_file_size(entry.size_bytes),
                    crate::ha_launcher::document_store::format_timestamp_utc(entry.modified_secs)
                )
            };
            ui.text_clipped(
                Face::Regular,
                10.5,
                tx,
                y + 24.0,
                max_tw,
                my3_muted(),
                &meta_line,
            );
            if let Some(c) = ui.clip_rect(open_r) {
                self.targets.push((c, Action::FmOpenEntry(idx)));
            }

            button(
                ui,
                &mut self.targets,
                info_r,
                "Details",
                Action::FmOpenDetails(idx),
                false,
            );
            button(
                ui,
                &mut self.targets,
                ren_r,
                "Rename",
                Action::FmOpenRename(idx),
                false,
            );
            button(
                ui,
                &mut self.targets,
                del_r,
                "Delete",
                Action::FmRequestDeleteSingle(idx),
                false,
            );
        }
        ui.set_clip(None);
    }

    /// Modal dialogs for the Integrated Mini File Manager:
    /// - Mandatory Delete Confirmation (`FmModal::ConfirmDelete`)
    /// - Rename with `Ui::text_field` & path-traversal validation (`FmModal::Rename`)
    /// - Create New Folder with `Ui::text_field` (`FmModal::NewFolder`)
    /// - View File Details with metadata & read-only text preview (`FmModal::Details`)
    fn draw_fm_modal(&mut self, ui: &mut Ui, w: f32, h: f32, ime_top_dp: Option<f32>) {
        let Some(modal) = self.catalog.fm_modal.clone() else {
            return;
        };
        self.targets.clear();
        self.list_targets.clear();
        self.list_view = None;

        let modal_t = self.anim.modal_anim.clamp(0.2, 1.0);
        ui.rounded(
            0.0,
            0.0,
            w,
            h,
            0.0,
            crate::ha_launcher::client::hud::rgba(6, 5, 12, (185.0 * modal_t) as u8),
        );

        match modal {
            crate::ha_launcher::catalog::FmModal::ConfirmDelete { paths } => {
                let mw = (w - 32.0).min(420.0);
                let mh = 190.0;
                let mx = (w - mw) * 0.5;
                let my = (h - mh) * 0.5;
                ui.rounded(mx, my, mw, mh, 20.0, my3_surface());
                ui.border(mx, my, mw, mh, 20.0, my3_border());
                ui.icon(Icon::Trash, mx + 20.0, my + 20.0, 22.0, my3_accent());
                let title = if paths.len() == 1 {
                    "Delete selected item?".to_owned()
                } else {
                    format!("Delete {} selected items?", paths.len())
                };
                ui.text(
                    Face::SemiBold,
                    18.0,
                    mx + 50.0,
                    my + 18.0,
                    my3_text(),
                    &title,
                );
                let preview_names = paths.iter().take(3).cloned().collect::<Vec<_>>().join(", ");
                ui.text_clipped(
                    Face::Medium,
                    12.5,
                    mx + 20.0,
                    my + 54.0,
                    mw - 40.0,
                    my3_accent(),
                    &preview_names,
                );
                ui.hint_line(
                    mx + 20.0,
                    my + 80.0,
                    mw - 40.0,
                    "This permanently deletes the selected file(s) from this profile and cannot be undone.",
                    my3_muted(),
                );
                let bw = (mw - 52.0) * 0.5;
                button(
                    ui,
                    &mut self.targets,
                    [mx + 20.0, my + mh - 54.0, bw, 38.0],
                    "Cancel",
                    Action::FmCloseModal,
                    false,
                );
                button(
                    ui,
                    &mut self.targets,
                    [mx + 32.0 + bw, my + mh - 54.0, bw, 38.0],
                    "Confirm Delete",
                    Action::FmConfirmDelete,
                    true,
                );
            }
            crate::ha_launcher::catalog::FmModal::Rename { target_rel } => {
                let mw = (w - 32.0).min(430.0);
                let mh = 196.0;
                let mx = (w - mw) * 0.5;
                let mut my = (h - mh) * 0.5;
                if let Some(ime_y) = ime_top_dp {
                    my = my.min((ime_y - mh - 8.0).max(6.0));
                }
                ui.rounded(mx, my, mw, mh, 20.0, my3_surface());
                ui.border(mx, my, mw, mh, 20.0, my3_border());
                ui.text(
                    Face::SemiBold,
                    18.0,
                    mx + 20.0,
                    my + 16.0,
                    my3_text(),
                    tr("Rename File or Folder"),
                );
                ui.hint_line(
                    mx + 20.0,
                    my + 42.0,
                    mw - 40.0,
                    &format!("Target: /{target_rel} (Slashes and '..' are rejected)"),
                    my3_muted(),
                );
                let field_r = ui.text_field(
                    mx + 20.0,
                    my + 68.0,
                    mw - 40.0,
                    48.0,
                    tr("NEW NAME"),
                    &self.catalog.fm_input_text,
                    tr("Enter new filename"),
                    self.catalog.editing == Some("fm_rename"),
                );
                self.targets.push((field_r, Action::Field("fm_rename")));
                let bw = (mw - 52.0) * 0.5;
                button(
                    ui,
                    &mut self.targets,
                    [mx + 20.0, my + mh - 52.0, bw, 38.0],
                    "Cancel",
                    Action::FmCloseModal,
                    false,
                );
                button(
                    ui,
                    &mut self.targets,
                    [mx + 32.0 + bw, my + mh - 52.0, bw, 38.0],
                    "Save Name",
                    Action::FmSubmitRename,
                    true,
                );
            }
            crate::ha_launcher::catalog::FmModal::NewFolder => {
                let mw = (w - 32.0).min(430.0);
                let mh = 196.0;
                let mx = (w - mw) * 0.5;
                let mut my = (h - mh) * 0.5;
                if let Some(ime_y) = ime_top_dp {
                    my = my.min((ime_y - mh - 8.0).max(6.0));
                }
                ui.rounded(mx, my, mw, mh, 20.0, my3_surface());
                ui.border(mx, my, mw, mh, 20.0, my3_border());
                ui.text(
                    Face::SemiBold,
                    18.0,
                    mx + 20.0,
                    my + 16.0,
                    my3_text(),
                    tr("Create New Folder"),
                );
                let loc = if self.catalog.fm_current_dir.is_empty() {
                    "/".to_owned()
                } else {
                    format!("/{}", self.catalog.fm_current_dir)
                };
                ui.hint_line(
                    mx + 20.0,
                    my + 42.0,
                    mw - 40.0,
                    &format!("Location: {loc}"),
                    my3_muted(),
                );
                let field_r = ui.text_field(
                    mx + 20.0,
                    my + 68.0,
                    mw - 40.0,
                    48.0,
                    tr("FOLDER NAME"),
                    &self.catalog.fm_input_text,
                    tr("Enter folder name"),
                    self.catalog.editing == Some("fm_new_folder"),
                );
                self.targets.push((field_r, Action::Field("fm_new_folder")));
                let bw = (mw - 52.0) * 0.5;
                button(
                    ui,
                    &mut self.targets,
                    [mx + 20.0, my + mh - 52.0, bw, 38.0],
                    "Cancel",
                    Action::FmCloseModal,
                    false,
                );
                button(
                    ui,
                    &mut self.targets,
                    [mx + 32.0 + bw, my + mh - 52.0, bw, 38.0],
                    "Create Folder",
                    Action::FmSubmitNewFolder,
                    true,
                );
            }
            crate::ha_launcher::catalog::FmModal::Details(details) => {
                let mw = (w - 36.0).min(560.0);
                let mh = (h - 32.0).min(340.0);
                let mx = (w - mw) * 0.5;
                let my = (h - mh) * 0.5;
                ui.rounded(mx, my, mw, mh, 20.0, my3_surface());
                ui.border(mx, my, mw, mh, 20.0, my3_border());
                ui.text_clipped(
                    Face::SemiBold,
                    17.5,
                    mx + 20.0,
                    my + 14.0,
                    mw - 80.0,
                    my3_text(),
                    &details.name,
                );
                let close_r = [mx + mw - 50.0, my + 12.0, 34.0, 34.0];
                icon_action_button(
                    ui,
                    &mut self.targets,
                    close_r,
                    my3_surface_high(),
                    Icon::Close,
                    Action::FmCloseModal,
                );

                let meta_summary = format!(
                    "Path: /{}  •  Kind: {}  •  Size: {} ({} bytes)  •  Modified: {}",
                    details.rel_path,
                    details.kind_label,
                    crate::ha_launcher::catalog::format_file_size(details.size_bytes),
                    details.size_bytes,
                    details.modified_label
                );
                ui.hint_line(mx + 20.0, my + 40.0, mw - 40.0, &meta_summary, my3_accent());
                ui.rounded(mx + 18.0, my + 62.0, mw - 36.0, 1.0, 0.0, my3_border());

                let box_y = my + 70.0;
                let box_h = (mh - 126.0).max(60.0);
                ui.rounded(mx + 18.0, box_y, mw - 36.0, box_h, 12.0, my3_card_bg());
                ui.border(mx + 18.0, box_y, mw - 36.0, box_h, 12.0, my3_card_border());
                ui.set_clip(Some([mx + 22.0, box_y + 4.0, mw - 44.0, box_h - 8.0]));
                for (i, line) in details.preview_lines.iter().enumerate() {
                    let ly = box_y + 8.0 + i as f32 * 16.0;
                    if ly + 14.0 > box_y + box_h {
                        break;
                    }
                    ui.text_clipped(Face::Mono, 10.5, mx + 26.0, ly, mw - 52.0, my3_text(), line);
                }
                ui.set_clip(None);

                let btn_y = my + mh - 46.0;
                if let Some(entry_idx) = self
                    .catalog
                    .fm_entries
                    .iter()
                    .position(|e| e.rel_path == details.rel_path)
                {
                    let bw = (mw - 56.0) / 4.0;
                    button(
                        ui,
                        &mut self.targets,
                        [mx + 18.0, btn_y, bw, 34.0],
                        "Rename",
                        Action::FmOpenRename(entry_idx),
                        false,
                    );
                    button(
                        ui,
                        &mut self.targets,
                        [mx + 24.0 + bw, btn_y, bw, 34.0],
                        "Export",
                        Action::FmExportSingle(entry_idx),
                        false,
                    );
                    button(
                        ui,
                        &mut self.targets,
                        [mx + 30.0 + bw * 2.0, btn_y, bw, 34.0],
                        "Delete",
                        Action::FmRequestDeleteSingle(entry_idx),
                        false,
                    );
                    button(
                        ui,
                        &mut self.targets,
                        [mx + 36.0 + bw * 3.0, btn_y, bw, 34.0],
                        "Done",
                        Action::FmCloseModal,
                        true,
                    );
                } else {
                    button(
                        ui,
                        &mut self.targets,
                        [mx + mw - 128.0, btn_y, 110.0, 34.0],
                        "Close",
                        Action::FmCloseModal,
                        true,
                    );
                }
            }
        }
    }

    fn draw_project_modal(&mut self, ui: &mut Ui, w: f32, h: f32) {
        // The installer resolves compatible files itself. Version selection only previews metadata.
        let Some((install_label, can_install)) = self.catalog.project_modal.as_ref().map(|modal| {
            if let Some(bundled) = modal.bundled_id {
                let enabled = self.catalog.bundled_enabled.contains(bundled);
                (if enabled { "Disable" } else { "Enable" }.to_owned(), true)
            } else if let Some(state) = self.catalog.download_label(&modal.project) {
                (state, false)
            } else {
                ("Install compatible version".to_owned(), true)
            }
        }) else {
            return;
        };
        let Some(modal) = &mut self.catalog.project_modal else {
            return;
        };
        self.targets.clear();
        self.list_targets.clear();

        // Scrim backdrop
        let alpha = (185.0 * self.anim.modal_anim.clamp(0.2, 1.0)) as u8;
        ui.rounded(
            0.0,
            0.0,
            w,
            h,
            0.0,
            crate::ha_launcher::client::hud::rgba(6, 5, 12, alpha),
        );

        let scale_in = 0.94 + 0.06 * self.anim.modal_anim.clamp(0.0, 1.0);
        let mw = ((w - 24.0).min(640.0) * scale_in).max(220.0);
        let mh = ((h - 36.0).min(385.0) * scale_in).max(230.0);
        let mx = (w - mw) * 0.5;
        let my = (h - mh) * 0.5;

        ui.rounded(mx, my, mw, mh, 6.0, my3_surface());
        ui.border(mx, my, mw, mh, 6.0, my3_border());

        // Modal Top Header (PFP + Title + Author/Downloads + Close Button)
        let icon_drawn = if let Some((iw, ih, rgba)) = self.catalog.icons.get(&modal.project.id) {
            ui.image(
                &modal.project.id,
                *iw,
                *ih,
                rgba,
                mx + 18.0,
                my + 16.0,
                50.0,
                50.0,
            )
        } else {
            false
        };
        if !icon_drawn {
            ui.rounded(mx + 18.0, my + 16.0, 50.0, 50.0, 14.0, my3_accent_soft());
            ui.icon(
                page_icon(self.catalog.page),
                mx + 31.0,
                my + 29.0,
                24.0,
                my3_accent(),
            );
        }

        let close_rect = [mx + mw - 54.0, my + 16.0, 38.0, 38.0];
        icon_action_button(
            ui,
            &mut self.targets,
            close_rect,
            my3_surface_high(),
            Icon::Close,
            Action::CloseProjectModal,
        );

        let title_max = mw - 140.0;
        let fitted_title = ui.fit_text(Face::SemiBold, 18.5, &modal.project.title, title_max);
        ui.text(
            Face::SemiBold,
            18.5,
            mx + 78.0,
            my + 16.0,
            my3_text(),
            &fitted_title,
        );

        let mut meta_parts = vec![if is_ru() {
            format!("Автор: {}", modal.author)
        } else {
            format!("by {}", modal.author)
        }];
        if modal.downloads > 0 {
            meta_parts.push(if is_ru() {
                format!("Скачиваний: {}", format_downloads(modal.downloads))
            } else {
                format!("{} downloads", format_downloads(modal.downloads))
            });
        }
        if !modal.license.is_empty() {
            meta_parts.push(modal.license.clone());
        }
        if modal.loading {
            meta_parts.push(
                if is_ru() {
                    "Загрузка данных Modrinth…"
                } else {
                    "Syncing Modrinth details..."
                }
                .into(),
            );
        }
        let meta_line = meta_parts.join("  •  ");
        let fitted_meta = ui.fit_text(Face::Regular, 12.5, &meta_line, title_max);
        ui.text(
            Face::Regular,
            12.5,
            mx + 78.0,
            my + 41.0,
            my3_muted(),
            &fitted_meta,
        );

        // Divider under modal header
        ui.rounded(mx + 16.0, my + 74.0, mw - 32.0, 1.0, 0.0, my3_border());

        // Scrollable Body Area (Description + Gallery Screenshots + Versions List)
        let body_top = my + 82.0;
        let body_bottom = my + mh - 62.0;
        let inner_x = mx + 18.0;
        let inner_w = mw - 36.0;

        let desc_lines =
            wrap_text_lines(ui, Face::Regular, 13.0, &modal.description, inner_w - 8.0);
        let desc_h = (desc_lines.len() as f32 * 18.5).max(24.0);
        let gallery_h = if modal.screenshots.is_empty() {
            0.0
        } else {
            118.0
        };
        // Do not display the temporary “latest” record as a release from the provider.
        let versions = if modal.versions.len() == 1
            && modal.versions[0].files.is_empty()
            && modal.versions[0].id == format!("{}-latest", modal.project.id)
        {
            &[][..]
        } else {
            modal.versions.as_slice()
        };
        let versions_h = if versions.is_empty() {
            0.0
        } else {
            52.0 + versions.len() as f32 * 38.0
        };
        let total_content_h = 24.0 + desc_h + gallery_h + versions_h + 16.0;
        let max_scroll = (total_content_h - (body_bottom - body_top)).max(0.0);
        modal.scroll = modal.scroll.clamp(0.0, max_scroll);
        self.list_view = Some([body_top, body_bottom, max_scroll]);

        ui.set_clip(Some([
            mx + 4.0,
            body_top,
            mw - 8.0,
            (body_bottom - body_top).max(1.0),
        ]));
        let mut cy = body_top - modal.scroll;

        // Section 1: About / Description
        if cy + 20.0 >= body_top && cy <= body_bottom {
            ui.text(
                Face::SemiBold,
                14.0,
                inner_x,
                cy,
                my3_accent(),
                tr("About Project"),
            );
        }
        cy += 22.0;
        for line in &desc_lines {
            if cy + 18.0 >= body_top && cy <= body_bottom {
                ui.text(Face::Regular, 13.0, inner_x, cy, my3_text(), line);
            }
            cy += 18.5;
        }
        cy += 8.0;

        // Section 2: Screenshots (from Modrinth gallery)
        if !modal.screenshots.is_empty() {
            if cy + 20.0 >= body_top && cy <= body_bottom {
                ui.text(
                    Face::SemiBold,
                    14.0,
                    inner_x,
                    cy,
                    my3_accent(),
                    tr("Screenshots"),
                );
            }
            cy += 22.0;
            let count = modal.screenshots.len().min(3) as f32;
            let gap = 10.0;
            let card_w = ((inner_w - gap * (count - 1.0)) / count).min(200.0);
            let card_h = 84.0;
            if cy + card_h >= body_top && cy <= body_bottom {
                for (idx, (caption, sw, sh, rgba)) in modal.screenshots.iter().take(3).enumerate() {
                    let sx = inner_x + idx as f32 * (card_w + gap);
                    ui.rounded(sx, cy, card_w, card_h, 12.0, my3_card_bg());
                    ui.border(sx, cy, card_w, card_h, 12.0, my3_card_border());
                    let key = format!("shot:{}:{idx}", modal.project.id);
                    let _ = ui.image(
                        &key,
                        *sw,
                        *sh,
                        rgba,
                        sx + 3.0,
                        cy + 3.0,
                        card_w - 6.0,
                        card_h - 22.0,
                    );
                    let cap_fit = ui.fit_text(Face::Regular, 11.0, caption, card_w - 12.0);
                    ui.text(
                        Face::Regular,
                        11.0,
                        sx + 6.0,
                        cy + card_h - 17.0,
                        my3_muted(),
                        &cap_fit,
                    );
                }
            }
            cy += card_h + 12.0;
        }

        if let Some(version) = versions.get(modal.selected_version) {
            ui.text(
                Face::SemiBold,
                14.0,
                inner_x,
                cy,
                my3_text(),
                tr("Release details"),
            );
            let details = if let Some(reason) = version.blocked.as_deref() {
                reason.to_owned()
            } else {
                format!("{} · {}", version.number, version.published)
            };
            ui.text_clipped(
                Face::Regular,
                12.0,
                inner_x,
                cy + 21.0,
                inner_w,
                my3_muted(),
                &details,
            );
            cy += 46.0;
        }
        for (v_idx, ver) in versions.iter().enumerate() {
            let selected = modal.selected_version == v_idx;
            let row_rect = [inner_x, cy, inner_w, 34.0];
            self.list_targets
                .push((row_rect, Action::SelectModalVersion(v_idx)));
            if cy + 34.0 >= body_top && cy <= body_bottom {
                if selected {
                    ui.fill(inner_x, cy, inner_w, 34.0, my3_accent_soft());
                }
                ui.fill(inner_x, cy + 35.0, inner_w, 1.0, my3_border());
                let mut ver_title = ver.number.clone();
                if let Some(game) = ver.game_versions.first() {
                    ver_title.push_str(&format!(" · MC {game}"));
                }
                if !ver.loaders.is_empty() {
                    ver_title.push_str(&format!(" · {}", ver.loaders.join(", ")));
                }
                let fitted_v = ui.fit_text(Face::Medium, 13.0, &ver_title, inner_w - 24.0);
                ui.text(
                    Face::Medium,
                    13.0,
                    inner_x + 12.0,
                    cy + 7.0,
                    if selected { my3_text() } else { my3_muted() },
                    &fitted_v,
                );
                if let Some(c) = ui.clip_rect(row_rect) {
                    self.targets.push((c, Action::SelectModalVersion(v_idx)));
                }
            }
            cy += 38.0;
        }

        ui.set_clip(None);
        // Modal Bottom Action Bar
        ui.rounded(mx + 16.0, my + mh - 56.0, mw - 32.0, 1.0, 0.0, my3_border());

        let install_rect = [inner_x, my + mh - 48.0, inner_w, 38.0];
        if can_install {
            button(
                ui,
                &mut self.targets,
                install_rect,
                &install_label,
                Action::InstallModalProject,
                true,
            );
        } else {
            ui.centered_fit(
                Face::Medium,
                14.0,
                install_rect,
                my3_muted(),
                tr(&install_label),
            );
        }
    }

    fn draw_diagnostics_summary_modal(&mut self, ui: &mut Ui, w: f32, h: f32) {
        self.targets.clear();
        self.list_targets.clear();
        self.list_view = None;

        let modal_t = self.anim.modal_anim.clamp(0.25, 1.0);
        ui.rounded(
            0.0,
            0.0,
            w,
            h,
            0.0,
            crate::ha_launcher::client::hud::rgba(4, 6, 14, (198.0 * modal_t) as u8),
        );

        let mw = (w - 28.0).min(560.0);
        let mh = (h - 24.0).clamp(248.0, 356.0);
        let mx = (w - mw) * 0.5;
        let my = (h - mh) * 0.5 + (1.0 - modal_t) * 10.0;

        ui.rounded(mx, my, mw, mh, 8.0, my3_surface());
        ui.border(mx, my, mw, mh, 8.0, my3_border());
        ui.text(
            Face::SemiBold,
            18.0,
            mx + 18.0,
            my + 11.0,
            my3_text(),
            "Diagnostics",
        );
        ui.fill(mx + 18.0, my + 41.0, mw - 36.0, 1.0, my3_border());

        let c = &self.catalog.config;
        let gx = mx + 18.0;
        let gw = mw - 36.0;
        let home = c.game_home(&self.home);
        let graphics = self
            .cached_settings
            .as_ref()
            .filter(|(p, _, _, _)| *p == home)
            .map(|(_, _, opts, _)| {
                format!(
                    "{} · {}%",
                    c.renderer.label(),
                    opts.sunrise.resolution_scale
                )
            })
            .unwrap_or_else(|| c.renderer.label().to_string());
        let state = |enabled| if enabled { "on" } else { "off" };
        let mut active = Vec::new();
        if c.super_perf_mode {
            active.push("SuperPerf");
        }
        if c.fast_chunk_upload {
            active.push("Fast upload");
        }
        if c.device.gpu_profile {
            active.push("GPU profile");
        }
        for (i, (label, value)) in [
            ("Graphics", graphics),
            (
                "Profile",
                format!(
                    "{} · UI {} · {}",
                    c.profile + 1,
                    c.ui_scale_label(),
                    c.input_host.label()
                ),
            ),
            (
                "Motion",
                format!(
                    "Launcher {}, game {}",
                    state(!c.disable_launcher_animations),
                    state(!c.disable_game_animations)
                ),
            ),
            (
                "Enabled",
                if active.is_empty() {
                    "No performance overrides".to_owned()
                } else {
                    active.join(", ")
                },
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let y = my + 46.0 + 22.0 * i as f32;
            ui.text(Face::Regular, 12.0, gx, y, my3_muted(), label);
            ui.text_clipped(
                Face::Medium,
                12.0,
                gx + 68.0,
                y,
                gw - 68.0,
                my3_text(),
                &value,
            );
        }
        let log_y = my + 134.0;
        ui.fill(gx, log_y, gw, 1.0, my3_border());

        let (summary_str, err_str) = if let Some((at, sum, err)) = &self.cached_diag_modal
            && at.elapsed() < Duration::from_secs(2)
        {
            (sum.clone(), err.clone())
        } else {
            let sum = crate::ha_launcher::diagnostics::summary(&self.home);
            let err = std::fs::read_to_string(self.home.join("android-error.txt"))
                .ok()
                .map(|e| crate::ha_launcher::diagnostics::redact(&e))
                .unwrap_or_else(|| "No error report available.".into());
            self.cached_diag_modal = Some((Instant::now(), sum.clone(), err.clone()));
            (sum, err)
        };

        ui.text(
            Face::SemiBold,
            10.0,
            gx + 12.0,
            log_y + 6.0,
            my3_accent(),
            "Last report",
        );
        let fit_sum = ui.fit_text(Face::Regular, 11.0, &summary_str, gw - 24.0);
        ui.text(
            Face::Regular,
            11.0,
            gx + 12.0,
            log_y + 22.0,
            my3_text(),
            &fit_sum,
        );
        let fit_err = ui.fit_text(
            Face::Mono,
            10.2,
            &format!("Last error: {err_str}"),
            gw - 24.0,
        );
        ui.text(
            Face::Mono,
            10.2,
            gx + 12.0,
            log_y + 39.0,
            my3_muted(),
            &fit_err,
        );

        // Bottom Action Buttons: Close | Open Reports | Export ZIP
        let btn_y = my + mh - 46.0;
        let bw3 = (gw - 16.0) / 3.0;
        button(
            ui,
            &mut self.targets,
            [gx, btn_y, bw3, 36.0],
            "Close",
            Action::CloseDiagnosticsSummary,
            false,
        );
        button(
            ui,
            &mut self.targets,
            [gx + bw3 + 8.0, btn_y, bw3, 36.0],
            "Reports",
            Action::OpenReportsFolder,
            false,
        );
        button(
            ui,
            &mut self.targets,
            [gx + (bw3 + 8.0) * 2.0, btn_y, bw3, 36.0],
            "Export ZIP",
            Action::ExportDiagnostics,
            true,
        );
    }

    /// Settings share one scroll model with directional focus, including the overview.
    #[allow(clippy::too_many_arguments)]
    fn draw_settings_page(
        &mut self,
        ui: &mut Ui,
        content_x: f32,
        content_w: f32,
        h: f32,
        compact: bool,
        slide_y: f32,
        ime_top_dp: Option<f32>,
    ) {
        let cat = self.catalog.settings_category;
        if cat == SettingsCategory::Overview {
            // Landscape already has a visible Settings tab. Spend the space on
            // two columns of actions rather than repeating the heading.
            let paired = content_w > h && content_w >= 380.0;
            let wide = content_w >= 610.0;
            let title_y = 63.0 + slide_y;
            let lead = if wide {
                (content_w * 0.30).min(260.0)
            } else {
                0.0
            };
            if !paired {
                ui.text(
                    Face::SemiBold,
                    22.0,
                    content_x,
                    title_y,
                    my3_text(),
                    tr("Settings"),
                );
                let version = format!("Kyorin {}", self.app_version);
                if wide {
                    ui.text_clipped(
                        Face::Regular,
                        13.0,
                        content_x,
                        title_y + 37.0,
                        lead - 18.0,
                        my3_muted(),
                        &version,
                    );
                } else {
                    let v = ui.fit_text(Face::Regular, 12.0, &version, content_w - 115.0);
                    let vx = content_x + content_w - ui.measure(Face::Regular, 12.0, &v);
                    ui.text(Face::Regular, 12.0, vx, title_y + 10.0, my3_muted(), &v);
                }
            }
            let entries = [
                (
                    "Language",
                    match self.catalog.config.launcher_language.as_deref() {
                        None => tr("Match game"),
                        Some(_) if is_ru() => "Русский",
                        _ => "English",
                    },
                    Action::LauncherLanguage,
                ),
                (
                    "Video",
                    "Renderer, resolution and frame rate",
                    Action::SettingsCat(SettingsCategory::Video),
                ),
                (
                    "Controls",
                    "Touch, keyboard and gamepad",
                    Action::SettingsCat(SettingsCategory::Controls),
                ),
                (
                    "Edit HUD",
                    "Move and resize touch controls",
                    Action::OpenControlEditor,
                ),
                (
                    "Launcher",
                    "Profiles, sound and appearance",
                    Action::SettingsCat(SettingsCategory::Launcher),
                ),
                ("Account", "Sign in or switch accounts", Action::Account),
                (
                    "Diagnostics",
                    "Reports, benchmarks and saves",
                    Action::SettingsCat(SettingsCategory::Diagnostics),
                ),
                (
                    "Experimental",
                    "Features still in testing",
                    Action::SettingsCat(SettingsCategory::Experimental),
                ),
            ];
            let top = if paired {
                52.0 + slide_y
            } else if wide {
                title_y
            } else {
                title_y + 37.0
            };
            let bottom = h - 42.0;
            let start_x = if paired { content_x } else { content_x + lead };
            let width = if paired {
                (content_w - 20.0) * 0.5
            } else {
                content_w - lead
            };
            let rows = if paired {
                entries.len().div_ceil(2)
            } else {
                entries.len()
            };
            let inline = !paired && width >= 407.0;
            let step = if paired {
                ((bottom - top) / rows as f32).clamp(44.0, 76.0)
            } else if inline {
                ((bottom - top) / rows as f32).clamp(43.0, 62.0)
            } else {
                ((bottom - top) / rows as f32).clamp(54.0, 71.0)
            };
            let max_scroll = (rows as f32 * step - (bottom - top)).max(0.0);
            self.catalog.scroll = self.catalog.scroll.clamp(0.0, max_scroll);
            self.list_view = Some([top, bottom, max_scroll]);
            ui.set_clip(Some([
                start_x,
                top,
                content_x + content_w - start_x,
                (bottom - top).max(1.0),
            ]));
            for (i, (title, help, action)) in entries.into_iter().enumerate() {
                let x = start_x
                    + if paired && i % 2 == 1 {
                        width + 20.0
                    } else {
                        0.0
                    };
                let row = if paired { i / 2 } else { i };
                let y = top + step * row as f32 - self.catalog.scroll;
                let rect = [x, y, width, step];
                self.list_targets.push((rect, action));
                let Some(hit) = ui.clip_rect(rect) else {
                    continue;
                };
                if ui.pressed == Some(hit) {
                    ui.fill(x, y, width, step, my3_surface_high());
                }
                let title_only = paired && step < 52.0;
                let ty = y + (step - if inline || title_only { 22.0 } else { 40.0 }) * 0.5;
                ui.text_clipped(
                    Face::Medium,
                    15.0,
                    x,
                    ty,
                    if inline { 124.0 } else { width - 26.0 },
                    my3_text(),
                    tr(title),
                );
                if !title_only {
                    let info_x = if inline { x + 130.0 } else { x };
                    ui.text_clipped(
                        Face::Regular,
                        12.5,
                        info_x,
                        ty + if inline { 2.0 } else { 21.0 },
                        x + width - info_x - 26.0,
                        my3_muted(),
                        tr(help),
                    );
                }
                ui.icon(
                    Icon::ArrowRight,
                    x + width - 18.0,
                    y + (step - 15.0) * 0.5,
                    15.0,
                    my3_muted(),
                );
                if row + 1 < rows {
                    ui.fill(x, y + step - 1.0, width, 1.0, my3_border());
                }
                self.targets.push((hit, action));
            }
            ui.set_clip(None);
            return;
        }

        // Sub-category Header
        let header_y = 55.0 + slide_y;
        let back_cat = if cat == SettingsCategory::Theme {
            SettingsCategory::Launcher
        } else {
            SettingsCategory::Overview
        };
        let back = [content_x - 6.0, header_y, 44.0, 44.0];
        ui.icon(
            Icon::ArrowLeft,
            content_x + 3.0,
            header_y + 12.0,
            20.0,
            my3_text(),
        );
        self.targets.push((back, Action::SettingsCat(back_cat)));
        ui.text_clipped(
            Face::SemiBold,
            20.0,
            content_x + 42.0,
            header_y + 7.0,
            content_w - 42.0,
            my3_text(),
            tr(cat.title()),
        );
        let list_top = 102.0 + slide_y;
        let list_bottom = h - 42.0;
        let card_h = if content_w < 360.0 { 76.0 } else { 60.0 };
        let step_y = card_h;

        let game_home = self.catalog.config.game_home(&self.home);
        let (opts, touch_cfg) = if let Some((path, at, opts, touch)) = &self.cached_settings
            && *path == game_home
            && at.elapsed() < Duration::from_millis(1500)
        {
            (opts.clone(), touch.clone())
        } else {
            let opts = crate::ha_launcher::client::settings::Settings::load(
                &game_home.join("options.txt"),
            );
            let touch = crate::ha_launcher::client::touch::Settings::load_from(
                &game_home.join("sunrise-touch.json"),
            );
            self.cached_settings = Some((
                game_home.clone(),
                Instant::now(),
                opts.clone(),
                touch.clone(),
            ));
            (opts, touch)
        };

        match cat {
            SettingsCategory::Video => {
                let c = &self.catalog.config;
                let extra_ime = if ime_top_dp.is_some() { 180.0 } else { 0.0 };
                let renderer_str = format!("{} v", c.renderer.label());
                let res_pct = opts.sunrise.resolution_scale;
                let res_frac = (res_pct - 25) as f32 / 175.0;
                let res_str = if self.catalog.editing == Some("render_scale") {
                    self.catalog.render_scale_text.clone()
                } else {
                    format!("{res_pct}%")
                };
                let rd_str = format!("{} chunks", opts.render_distance);
                let rd_frac = ((opts.render_distance - 2) as f32 / 30.0).clamp(0.0, 1.0);
                let sd_str = format!("{} chunks", opts.simulation_distance);
                let sd_frac = ((opts.simulation_distance - 5) as f32 / 27.0).clamp(0.0, 1.0);
                let fov_str = format!("{:.0}°", opts.fov);
                let fov_frac = ((opts.fov - 30.0) / 80.0).clamp(0.0, 1.0);
                let preset_str = format!("{} ›", capitalize(&opts.graphics_preset));
                let fps_str = if opts.max_fps >= 260 {
                    "Unlimited ›".to_owned()
                } else {
                    format!("{} FPS ›", opts.max_fps)
                };
                let clouds_str = match opts.clouds.as_str() {
                    "false" => "Off ›",
                    "fast" => "Fast ›",
                    _ => "Fancy ›",
                };
                let game_anim_off = c.disable_game_animations || touch_cfg.disable_game_animations;

                let mut rows = vec![
                    (
                        "Display",
                        "Hardware GPU backend, 3D resolution scale & display geometry",
                        SettingControl::SectionHeader(c.renderer.label(), Icon::Monitor),
                    ),
                    (
                        "Renderer",
                        "Change how the game draws frames",
                        SettingControl::Button(&renderer_str, Action::Renderer, false),
                    ),
                    (
                        "Resolution",
                        "Lower values reduce GPU work",
                        if self.catalog.editing == Some("render_scale") {
                            SettingControl::TextField {
                                label: "SCALE %",
                                value: &self.catalog.render_scale_text,
                                hint: "25 - 200%",
                                active: true,
                                action: Action::Field("render_scale"),
                            }
                        } else {
                            SettingControl::Slider {
                                value_label: &res_str,
                                fraction: res_frac,
                                minus_action: Action::RenderScaleDelta(-5),
                                plus_action: Action::RenderScaleDelta(5),
                            }
                        },
                    ),
                    (
                        "Graphics",
                        "Chunk visibility, simulation radius, FOV, framerate & animation controls",
                        SettingControl::SectionHeader("Minecraft Video", Icon::Shaders),
                    ),
                    (
                        "Render distance",
                        "How far you can see",
                        SettingControl::Slider {
                            value_label: &rd_str,
                            fraction: rd_frac,
                            minus_action: Action::RenderDistDelta(-2),
                            plus_action: Action::RenderDistDelta(2),
                        },
                    ),
                    (
                        "Simulation distance",
                        "How far the world stays active",
                        SettingControl::Slider {
                            value_label: &sd_str,
                            fraction: sd_frac,
                            minus_action: Action::SimDistDelta(-1),
                            plus_action: Action::SimDistDelta(1),
                        },
                    ),
                    (
                        "Field of view",
                        "Adjust the camera angle",
                        SettingControl::Slider {
                            value_label: &fov_str,
                            fraction: fov_frac,
                            minus_action: Action::FovDelta(-5.0),
                            plus_action: Action::FovDelta(5.0),
                        },
                    ),
                    (
                        "Graphics quality",
                        "Cycle between Fast, Fancy and Fabulous rendering modes",
                        SettingControl::Button(&preset_str, Action::CycleGraphicsPreset, false),
                    ),
                    (
                        "Frame limit",
                        "Cap gameplay FPS to save power or unlock for high-refresh displays",
                        SettingControl::Button(&fps_str, Action::CycleMaxFps, false),
                    ),
                    (
                        "Vertical sync",
                        "Match the display refresh rate",
                        SettingControl::Toggle(opts.vsync, Action::ToggleVsync),
                    ),
                    (
                        "Blur behind menus",
                        "Blur the world when a menu opens",
                        SettingControl::Toggle(opts.menu_blur > 0, Action::ToggleMenuBlur),
                    ),
                    (
                        "Reduce game motion",
                        "Turn off animated block textures, chunk fade, hand bobbing & UI transitions completely",
                        SettingControl::Toggle(game_anim_off, Action::ToggleGameAnimations),
                    ),
                ];
                let values = display_settings::values(&opts);
                // After the renderer and the resolution scale, before the video settings.
                rows.splice(3..3, display_settings::rows(&opts, &values));
                if h < 310.0 {
                    // Leave both the renderer and resolution reachable above the fold.
                    rows.remove(0);
                }
                let max_scroll =
                    (rows.len() as f32 * step_y + extra_ime - (list_bottom - list_top)).max(0.0);
                self.catalog.scroll = self.catalog.scroll.clamp(0.0, max_scroll);
                self.list_view = Some([list_top, list_bottom, max_scroll]);
                let _ = clouds_str;

                ui.set_clip(Some([
                    content_x - 2.0,
                    list_top,
                    content_w + 4.0,
                    (list_bottom - list_top).max(1.0),
                ]));
                for (i, (title, sub, ctrl)) in rows.into_iter().enumerate() {
                    let y = list_top + i as f32 * step_y - self.catalog.scroll;
                    draw_setting_card(
                        ui,
                        &mut self.targets,
                        &mut self.list_targets,
                        content_x,
                        y,
                        content_w,
                        card_h,
                        title,
                        sub,
                        ctrl,
                    );
                }
                ui.set_clip(None);
            }
            SettingsCategory::Launcher => {
                let c = &self.catalog.config;
                const COUNT: usize = 13;
                let count = COUNT;
                let extra_ime = if ime_top_dp.is_some() { 180.0 } else { 0.0 };
                let max_scroll =
                    (count as f32 * step_y + extra_ime - (list_bottom - list_top)).max(0.0);
                self.catalog.scroll = self.catalog.scroll.clamp(0.0, max_scroll);
                self.list_view = Some([list_top, list_bottom, max_scroll]);

                let theme_str = format!("{} ›", c.theme.preset.label());
                let ui_scale_str = format!("{} v", c.ui_scale_label());
                let profile_str = format!("Profile {} v", c.profile + 1);
                let input_str = format!("{} v", c.input_host.label());
                let worker_str = if c.worker_limit == 0 {
                    "Auto v".to_owned()
                } else {
                    format!("{} threads v", c.worker_limit)
                };
                let game_anim_off = c.disable_game_animations || touch_cfg.disable_game_animations;

                let ru = is_ru();
                let rows: [(&str, &str, SettingControl<'_>); COUNT] = [
                    (
                        "Appearance",
                        "Colors, size and motion",
                        SettingControl::SectionHeader(c.theme.preset.label(), Icon::Settings),
                    ),
                    (
                        "Theme",
                        "Colors, background and light mode",
                        SettingControl::Button(
                            &theme_str,
                            Action::SettingsCat(SettingsCategory::Theme),
                            true,
                        ),
                    ),
                    (
                        "Interface size",
                        "Resize text and touch controls",
                        SettingControl::Button(&ui_scale_str, Action::UiScale, false),
                    ),
                    (
                        if ru {
                            "Звук запуска"
                        } else {
                            "Launch sound"
                        },
                        if ru {
                            "Короткий сигнал при запуске игры"
                        } else {
                            "Play a short sound when a game starts"
                        },
                        SettingControl::Toggle(
                            c.launch_sound_enabled,
                            Action::ToggleLauncherSounds,
                        ),
                    ),
                    (
                        if ru {
                            "Вибрация лаунчера"
                        } else {
                            "Launcher haptics"
                        },
                        if ru {
                            "Отклик при смене вкладки и завершении резервного копирования"
                        } else {
                            "Feel tab changes and completed backups"
                        },
                        SettingControl::Toggle(c.launcher_haptics, Action::ToggleLauncherHaptics),
                    ),
                    (
                        "Reduce launcher motion",
                        "Turn off animated transitions",
                        SettingControl::Toggle(
                            c.disable_launcher_animations,
                            Action::ToggleLauncherAnimations,
                        ),
                    ),
                    (
                        "Reduce game motion",
                        "Turn off animated block textures, chunk fade, view bobbing & HUD animations in-game",
                        SettingControl::Toggle(game_anim_off, Action::ToggleGameAnimations),
                    ),
                    (
                        "Profiles and storage",
                        "Isolated game profiles, input mode, CPU worker threads & game folders",
                        SettingControl::SectionHeader(&profile_str, Icon::Folder),
                    ),
                    (
                        "Profile",
                        "Each profile isolates its own worlds, mods and options",
                        SettingControl::Button(&profile_str, Action::Profile, false),
                    ),
                    (
                        "Skip the launcher",
                        "Return from the pause menu",
                        SettingControl::Toggle(c.open_directly, Action::ToggleOpenDirectly),
                    ),
                    (
                        "Input device",
                        "Switch between touchscreen HUD and physical mouse/keyboard",
                        SettingControl::Button(&input_str, Action::InputHost, false),
                    ),
                    (
                        "World workers",
                        "Limit background terrain work",
                        SettingControl::Button(&worker_str, Action::WorkerLimit, false),
                    ),
                    (
                        "Game files",
                        "Manage saves, resource packs and mods in Android Files",
                        SettingControl::Button("Open Files", Action::GameFiles, false),
                    ),
                ];

                ui.set_clip(Some([
                    content_x - 2.0,
                    list_top,
                    content_w + 4.0,
                    (list_bottom - list_top).max(1.0),
                ]));
                for (i, (title, sub, ctrl)) in rows.into_iter().enumerate() {
                    let y = list_top + i as f32 * step_y - self.catalog.scroll;
                    draw_setting_card(
                        ui,
                        &mut self.targets,
                        &mut self.list_targets,
                        content_x,
                        y,
                        content_w,
                        card_h,
                        title,
                        sub,
                        ctrl,
                    );
                }
                ui.set_clip(None);
            }
            SettingsCategory::Theme => {
                use crate::ha_launcher::client::ui_theme::{
                    BackgroundMode, GradientDirection, THEME_ACCENT_SWATCHES,
                    THEME_BG_SWATCHES_DARK, THEME_BG_SWATCHES_LIGHT, ThemeAppearance, ThemePreset,
                    color,
                };
                let theme_cfg = self.catalog.config.theme.clone();
                let resolved = theme_cfg.resolve();
                let gradient = theme_cfg.background_mode == BackgroundMode::Gradient;
                // The same layout drives drawing, keyboard reveal and scroll bounds.
                let cols = if content_w >= 576.0 {
                    3
                } else if content_w >= 330.0 {
                    2
                } else {
                    1
                };
                let rows = ThemePreset::ALL.len().div_ceil(cols);
                let choices_y = 54.0;
                let presets_y = choices_y + if compact { 98.0 } else { 52.0 };
                let accent_y = presets_y + rows as f32 * 46.0 + 26.0;
                let swatch_cols = ((content_w / 38.0).floor() as usize).clamp(1, 8);
                let accent_hex =
                    accent_y + THEME_ACCENT_SWATCHES.len().div_ceil(swatch_cols) as f32 * 42.0;
                let bg_y = accent_hex + 76.0;
                let bg_hex =
                    bg_y + THEME_BG_SWATCHES_DARK.len().div_ceil(swatch_cols) as f32 * 42.0;
                let gradient_y = bg_hex + 76.0;
                let direction_cols = if compact { 2 } else { 4 };
                let stops_y = gradient_y
                    + GradientDirection::ALL.len().div_ceil(direction_cols) as f32 * 46.0;
                let stop_step = if compact { 48.0 } else { 0.0 };
                let toggle_y = stops_y + 2.0 * stop_step + 50.0;
                let height = if gradient {
                    toggle_y + 52.0
                } else {
                    bg_hex + 52.0
                };
                let visible_end = ime_top_dp
                    .map_or(list_bottom, |y| (y - 6.0).min(list_bottom))
                    .max(list_top + 1.0);
                let max_scroll = (height - (visible_end - list_top)).max(0.0);
                let focus_y = match self.catalog.editing {
                    Some("theme_accent") => Some(accent_hex),
                    Some("theme_bg" | "theme_surface") => Some(bg_hex),
                    Some("theme_grad_start") => Some(stops_y),
                    Some("theme_grad_mid") => Some(stops_y + stop_step),
                    Some("theme_grad_end") => Some(stops_y + 2.0 * stop_step),
                    _ => None,
                };
                if ime_top_dp.is_some()
                    && let Some(field) = focus_y
                {
                    let end = list_top + field + 46.0;
                    self.catalog.scroll = self.catalog.scroll.max(end - visible_end).min(field);
                }
                self.catalog.scroll = self.catalog.scroll.clamp(0.0, max_scroll);
                self.list_view = Some([list_top, visible_end, max_scroll]);
                ui.set_clip(Some([
                    content_x,
                    list_top,
                    content_w,
                    visible_end - list_top,
                ]));
                let start = list_top - self.catalog.scroll;
                let right = content_x + content_w;
                let theme_title = theme_cfg.preset.label();
                ui.text_clipped(
                    Face::SemiBold,
                    16.0,
                    content_x,
                    start + 8.0,
                    content_w - 94.0,
                    my3_text(),
                    theme_title,
                );
                let reset = [right - 84.0, start, 84.0, 42.0];
                button(
                    ui,
                    &mut self.targets,
                    reset,
                    "Reset",
                    Action::ResetTheme,
                    false,
                );
                self.list_targets.push((reset, Action::ResetTheme));
                let mode_width = if compact {
                    content_w
                } else {
                    (content_w - 16.0) * 0.5
                };
                let part = mode_width * 0.5;
                for (i, (name, action, selected)) in [
                    (
                        "Dark",
                        Action::SetThemeAppearance(ThemeAppearance::Dark),
                        !resolved.is_light,
                    ),
                    (
                        "Light",
                        Action::SetThemeAppearance(ThemeAppearance::Light),
                        resolved.is_light,
                    ),
                    (
                        "Solid",
                        Action::SetThemeBackgroundMode(BackgroundMode::Solid),
                        !gradient,
                    ),
                    (
                        "Gradient",
                        Action::SetThemeBackgroundMode(BackgroundMode::Gradient),
                        gradient,
                    ),
                ]
                .into_iter()
                .enumerate()
                {
                    let offset = i / 2;
                    let x = content_x
                        + if compact {
                            0.0
                        } else {
                            offset as f32 * (mode_width + 16.0)
                        }
                        + (i % 2) as f32 * part;
                    let y = start + choices_y + if compact { offset as f32 * 46.0 } else { 0.0 };
                    let r = [x, y, part, 42.0];
                    self.list_targets.push((r, action));
                    if let Some(hit) = ui.clip_rect(r) {
                        ui.centered_fit(
                            Face::Medium,
                            14.0,
                            r,
                            if selected { my3_text() } else { my3_muted() },
                            name,
                        );
                        ui.fill(
                            x,
                            y + 40.0,
                            part,
                            if selected { 2.0 } else { 1.0 },
                            if selected { my3_accent() } else { my3_border() },
                        );
                        self.targets.push((hit, action));
                    }
                }
                let preset_width = (content_w + 12.0) / cols as f32 - 12.0;
                for (i, preset) in ThemePreset::ALL.into_iter().enumerate() {
                    let x = content_x + (i % cols) as f32 * (preset_width + 12.0);
                    let y = start + presets_y + (i / cols) as f32 * 46.0;
                    let rect = [x, y, preset_width, 44.0];
                    let action = Action::SelectThemePreset(preset);
                    self.list_targets.push((rect, action));
                    if let Some(hit) = ui.clip_rect(rect) {
                        let (bg, _, accent, _, _, _, _) = preset.palette_rgb();
                        ui.rounded(x + 2.0, y + 11.0, 22.0, 22.0, 4.0, color::hex(bg, 255));
                        ui.border(x + 2.0, y + 11.0, 22.0, 22.0, 4.0, my3_border());
                        ui.fill(x + 8.0, y + 17.0, 10.0, 10.0, color::hex(accent, 255));
                        ui.text_clipped(
                            Face::Medium,
                            13.5,
                            x + 32.0,
                            y + 12.0,
                            preset_width - 54.0,
                            my3_text(),
                            preset.label(),
                        );
                        if preset == theme_cfg.preset {
                            ui.icon(
                                Icon::Check,
                                x + preset_width - 18.0,
                                y + 14.0,
                                16.0,
                                resolved.text_primary,
                            );
                        }
                        self.targets.push((hit, action));
                    }
                }
                let backgrounds = if resolved.is_light {
                    THEME_BG_SWATCHES_LIGHT
                } else {
                    THEME_BG_SWATCHES_DARK
                };
                for (label, y, colors, selected, is_bg) in [
                    (
                        "Accent",
                        accent_y,
                        &THEME_ACCENT_SWATCHES[..],
                        &theme_cfg.custom_accent_hex,
                        false,
                    ),
                    (
                        "Background",
                        bg_y,
                        &backgrounds[..],
                        &theme_cfg.custom_bg_hex,
                        true,
                    ),
                ] {
                    ui.text(
                        Face::Medium,
                        14.0,
                        content_x,
                        start + y - 24.0,
                        my3_text(),
                        label,
                    );
                    for (n, &(rgb, hex, _)) in colors.iter().enumerate() {
                        let x = content_x + (n % swatch_cols) as f32 * 38.0;
                        let y = start + y + (n / swatch_cols) as f32 * 42.0;
                        let action = if is_bg {
                            Action::SelectBgSwatch(rgb)
                        } else {
                            Action::SelectAccentSwatch(rgb)
                        };
                        let rect = [x, y, 38.0, 40.0];
                        self.list_targets.push((rect, action));
                        if let Some(hit) = ui.clip_rect(rect) {
                            ui.rounded(x + 6.0, y + 7.0, 26.0, 26.0, 5.0, color::hex(rgb, 255));
                            ui.border(x + 6.0, y + 7.0, 26.0, 26.0, 5.0, my3_border());
                            if selected.eq_ignore_ascii_case(hex) {
                                ui.stroke_rounded(
                                    x + 3.0,
                                    y + 4.0,
                                    32.0,
                                    32.0,
                                    7.0,
                                    2.0,
                                    my3_text(),
                                );
                            }
                            self.targets.push((hit, action));
                        }
                    }
                }
                let mut field =
                    |key: &'static str, label: &str, value: &str, x: f32, y: f32, width: f32| {
                        let rect = [x, start + y, width, 42.0];
                        self.list_targets.push((rect, Action::Field(key)));
                        if let Some(hit) = ui.clip_rect(rect) {
                            ui.text_field(
                                x,
                                start + y,
                                width,
                                42.0,
                                label,
                                value,
                                "#RRGGBB",
                                self.catalog.editing == Some(key),
                            );
                            self.targets.push((hit, Action::Field(key)));
                        }
                    };
                let half = (content_w - 8.0) * 0.5;
                field(
                    "theme_accent",
                    "Accent",
                    &theme_cfg.custom_accent_hex,
                    content_x,
                    accent_hex,
                    half,
                );
                field(
                    "theme_bg",
                    "Background",
                    &theme_cfg.custom_bg_hex,
                    content_x,
                    bg_hex,
                    half,
                );
                field(
                    "theme_surface",
                    "Surface",
                    &theme_cfg.custom_surface_hex,
                    right - half,
                    bg_hex,
                    half,
                );
                if gradient {
                    let stop_w = if compact {
                        content_w
                    } else {
                        (content_w - 16.0) / 3.0
                    };
                    for (n, (key, label, hex)) in [
                        ("theme_grad_start", "Start", &theme_cfg.gradient_start_hex),
                        (
                            "theme_grad_mid",
                            if theme_cfg.use_three_stops {
                                "Middle"
                            } else {
                                "Middle (off)"
                            },
                            &theme_cfg.gradient_mid_hex,
                        ),
                        ("theme_grad_end", "End", &theme_cfg.gradient_end_hex),
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        let x = content_x
                            + if compact {
                                0.0
                            } else {
                                n as f32 * (stop_w + 8.0)
                            };
                        field(key, label, hex, x, stops_y + n as f32 * stop_step, stop_w);
                    }
                    ui.text(
                        Face::Medium,
                        14.0,
                        content_x,
                        start + gradient_y - 24.0,
                        my3_text(),
                        "Gradient direction",
                    );
                    let dir_width = (content_w + 8.0) / direction_cols as f32 - 8.0;
                    for (i, dir) in GradientDirection::ALL.into_iter().enumerate() {
                        let x = content_x + (i % direction_cols) as f32 * (dir_width + 8.0);
                        let y = start + gradient_y + (i / direction_cols) as f32 * 46.0;
                        let rect = [x, y, dir_width, 40.0];
                        let action = Action::SetGradientDirection(dir);
                        self.list_targets.push((rect, action));
                        if ui.clip_rect(rect).is_some() {
                            button(
                                ui,
                                &mut self.targets,
                                rect,
                                dir.label(),
                                action,
                                theme_cfg.gradient_direction == dir,
                            );
                        }
                    }
                    let mid = format!("Middle: {:.0}%", theme_cfg.gradient_mid_pos * 100.0);
                    for (x, label, action) in [
                        (
                            content_x,
                            if theme_cfg.use_three_stops {
                                "3 colors"
                            } else {
                                "2 colors"
                            },
                            Action::ToggleGradientThreeStops,
                        ),
                        (right - half, mid.as_str(), Action::StepGradientMidPos(1)),
                    ] {
                        let rect = [x, start + toggle_y, half, 42.0];
                        self.list_targets.push((rect, action));
                        if ui.clip_rect(rect).is_some() {
                            button(ui, &mut self.targets, rect, label, action, false);
                        }
                    }
                }
                ui.set_clip(None);
            }
            SettingsCategory::Controls => {
                const COUNT: usize = 27;
                let count = COUNT;
                let max_scroll = (52.0 + count as f32 * step_y - (list_bottom - list_top)).max(0.0);
                self.catalog.scroll = self.catalog.scroll.clamp(0.0, max_scroll);
                self.list_view = Some([list_top, list_bottom, max_scroll]);

                let style = touch_cfg.control_style;
                let is_mcpe = style == crate::ha_launcher::client::touch::ControlStyle::Mcpe;
                let is_goy = style == crate::ha_launcher::client::touch::ControlStyle::GoyControl;
                let sys_name = style.label();
                let sys_presets =
                    crate::ha_launcher::client::touch::Settings::list_presets(&game_home, style);
                let preset_label = format!(
                    "{} ({} presets) v",
                    touch_cfg.preset_name,
                    sys_presets.len()
                );
                let preset_sub = format!(
                    "{}  •  controls/{}/{}.json{}",
                    touch_cfg.preset_description,
                    style.storage_subdir(),
                    touch_cfg.preset_id,
                    if touch_cfg.is_default_preset() {
                        " (Protected Default)"
                    } else {
                        ""
                    }
                );
                let editor_title = format!("{} Control Editor", sys_name);
                let editor_sub = match style {
                    crate::ha_launcher::client::touch::ControlStyle::Mcpe => {
                        "Customize MCPE controls with exact Minecraft sprites, size, opacity & alignment"
                    }
                    crate::ha_launcher::client::touch::ControlStyle::GoyControl => {
                        "Customize GoyControl buttons, custom keys, toggle, swipe & pass-through"
                    }
                };
                let preset_row_title = format!("{} Preset Selector", sys_name);
                let copy_title = format!("Copy {} Preset ('{}')", sys_name, touch_cfg.preset_name);
                let copy_btn_label = if self.catalog.editing == Some("profile_name")
                    && self.catalog.config.preset_edit_mode == "copy"
                {
                    "Typing Name..."
                } else if self.catalog.editing == Some("profile_desc")
                    && self.catalog.config.preset_edit_mode == "copy"
                {
                    "Typing Desc..."
                } else {
                    "Copy Preset"
                };
                let edit_meta_title = format!("Edit {} Preset Name & Description", sys_name);
                let edit_meta_sub = if touch_cfg.is_default_preset() {
                    "Default layout is protected and cannot be renamed or overwritten; use Copy Preset"
                } else {
                    "Pencil / Edit: rename or update description of the selected user preset"
                };
                let edit_meta_btn = if touch_cfg.is_default_preset() {
                    "Protected"
                } else if self.catalog.editing == Some("profile_name")
                    && self.catalog.config.preset_edit_mode == "edit"
                {
                    "Typing Name..."
                } else if self.catalog.editing == Some("profile_desc")
                    && self.catalog.config.preset_edit_mode == "edit"
                {
                    "Typing Desc..."
                } else {
                    "Edit (Pencil)"
                };

                let mouse_sens = format!("{:.0}%", opts.sensitivity * 200.0);
                let touch_sens = format!("{:.0}%", touch_cfg.sensitivity * 100.0);
                let btn_scale = format!("{:.0}%", touch_cfg.button_scale * 100.0);
                let ptr_size = format!("{:.0}%", touch_cfg.virtual_mouse_pointer_scale * 100.0);
                let gyro_sens = format!("{:.0}%", touch_cfg.gyro_sensitivity * 100.0);
                let touch_sens_frac = ((touch_cfg.sensitivity - 0.20) / 2.30).clamp(0.0, 1.0);
                let btn_scale_frac = ((touch_cfg.button_scale - 0.50) / 1.50).clamp(0.0, 1.0);
                let ptr_size_frac =
                    ((touch_cfg.virtual_mouse_pointer_scale - 0.50) / 1.50).clamp(0.0, 1.0);
                let gyro_sens_frac = ((touch_cfg.gyro_sensitivity - 0.20) / 2.80).clamp(0.0, 1.0);
                let mouse_sens_frac = opts.sensitivity.clamp(0.0, 1.0) as f32;
                let scheme_str = touch_cfg.mode.label();
                let zone_str = touch_cfg.joystick_style.move_area.label();
                let invert_y_active = opts.invert_y || touch_cfg.invert_y;
                let sprint_latch_active = opts.toggle_sprint || touch_cfg.sprint_toggle;

                let rows: [(&str, &str, SettingControl<'_>); COUNT] = [
                    (
                        "Layouts",
                        "Visual HUD canvas editor, multi-profile switcher, duplication & JSON export",
                        SettingControl::SectionHeader(sys_name, Icon::MenuEquals),
                    ),
                    (
                        &editor_title,
                        editor_sub,
                        SettingControl::Button(
                            "Customize Controls",
                            Action::OpenControlEditor,
                            true,
                        ),
                    ),
                    (
                        &preset_row_title,
                        &preset_sub,
                        SettingControl::Button(&preset_label, Action::ControlProfileChooser, false),
                    ),
                    (
                        &copy_title,
                        "Duplicate selected layout into a new independent preset with custom name & description",
                        if self.catalog.editing == Some("profile_name") {
                            SettingControl::TextField {
                                label: "PRESET NAME",
                                value: &self.catalog.config.custom_profile_name,
                                hint: "Enter preset name",
                                active: true,
                                action: Action::Field("profile_name"),
                            }
                        } else {
                            SettingControl::Button(copy_btn_label, Action::CopyActivePreset, false)
                        },
                    ),
                    (
                        &edit_meta_title,
                        edit_meta_sub,
                        if self.catalog.editing == Some("profile_desc") {
                            SettingControl::TextField {
                                label: "DESCRIPTION",
                                value: &self.catalog.config.custom_profile_desc,
                                hint: "Enter preset description",
                                active: true,
                                action: Action::Field("profile_desc"),
                            }
                        } else {
                            SettingControl::Button(
                                edit_meta_btn,
                                Action::EditActivePresetMeta,
                                false,
                            )
                        },
                    ),
                    (
                        "Export layout",
                        "Save the layout as a JSON file",
                        SettingControl::Button("Export JSON", Action::ExportControlProfile, false),
                    ),
                    (
                        "Camera",
                        "Touch swipe responsiveness, 3D look multiplier, Y-axis inversion & crosshair mode",
                        SettingControl::SectionHeader("CAMERA", Icon::Shaders),
                    ),
                    (
                        "Swipe sensitivity",
                        "Direct finger drag camera rotation speed multiplier",
                        SettingControl::Slider {
                            value_label: &touch_sens,
                            fraction: touch_sens_frac,
                            minus_action: Action::TouchSensDelta(-0.10),
                            plus_action: Action::TouchSensDelta(0.10),
                        },
                    ),
                    (
                        "Camera sensitivity",
                        "Base in-game 3D look sensitivity stored in options.txt",
                        SettingControl::Slider {
                            value_label: &mouse_sens,
                            fraction: mouse_sens_frac,
                            minus_action: Action::MouseSensDelta(-0.05),
                            plus_action: Action::MouseSensDelta(0.05),
                        },
                    ),
                    (
                        "Invert Y-Axis",
                        "Inverts vertical camera look direction for touch and mouse",
                        SettingControl::Toggle(invert_y_active, Action::ToggleInvertY),
                    ),
                    (
                        "Split Touch (Aim & Look)",
                        "Separates aiming and camera look with center crosshair",
                        SettingControl::Toggle(touch_cfg.crosshair(), Action::ToggleSplitControls),
                    ),
                    (
                        "Movement and touch controls",
                        "On-screen button scale, thumbstick vs D-Pad, active touch zone & haptics",
                        SettingControl::SectionHeader("ERGONOMICS", Icon::Settings),
                    ),
                    (
                        "HUD Button Scale",
                        "Global size multiplier for on-screen touch buttons",
                        SettingControl::Slider {
                            value_label: &btn_scale,
                            fraction: btn_scale_frac,
                            minus_action: Action::ButtonScaleDelta(-0.10),
                            plus_action: Action::ButtonScaleDelta(0.10),
                        },
                    ),
                    (
                        "Movement Control Scheme",
                        "Switch between classic D-Pad buttons and analog thumb joystick",
                        SettingControl::Button(scheme_str, Action::ToggleControlScheme, false),
                    ),
                    (
                        "Joystick Active Touch Zone",
                        "Choose Follow Finger, Mid-Bottom Left, Right Side, or Fixed origin",
                        SettingControl::Button(zone_str, Action::CycleJoystickZone, false),
                    ),
                    (
                        "Left-Handed HUD Mirroring",
                        "Mirrors movement controls to the right side of the screen",
                        SettingControl::Toggle(touch_cfg.left_handed, Action::ToggleLeftHanded),
                    ),
                    (
                        "Toggle Sprint Mode",
                        "Latch sprint on a single tap instead of holding the sprint button",
                        SettingControl::Toggle(sprint_latch_active, Action::ToggleSprintLatch),
                    ),
                    (
                        "Inventory Walk Controls",
                        "Keep movement controls active while inventory or chest screens are open",
                        SettingControl::Toggle(
                            touch_cfg.inventory_controls,
                            Action::ToggleInventoryControls,
                        ),
                    ),
                    (
                        "Auto-Jump",
                        "Automatically jump when walking up 1-block terrain steps",
                        SettingControl::Toggle(opts.auto_jump, Action::ToggleAutoJump),
                    ),
                    (
                        "Control Hub Button",
                        "Show the top-left control menu button",
                        SettingControl::Toggle(
                            touch_cfg.show_control_hub,
                            Action::ToggleControlHub,
                        ),
                    ),
                    (
                        "UI Vibration",
                        "Vibration when pressing interface buttons",
                        SettingControl::Toggle(touch_cfg.ui_vibrate, Action::ToggleTouchUiVibrate),
                    ),
                    (
                        "Gameplay Vibration",
                        "Vibration for damage and block breaking",
                        SettingControl::Toggle(touch_cfg.vibrate, Action::ToggleTouchVibrate),
                    ),
                    (
                        "Pointer and gyroscope",
                        "Pointer size and tilt controls",
                        SettingControl::SectionHeader("POINTER & GYRO", Icon::Play),
                    ),
                    (
                        "Virtual pointer",
                        "Enable virtual mouse pointer in menus and on-demand in GoyControl",
                        SettingControl::Toggle(
                            touch_cfg.virtual_mouse_enabled,
                            Action::ToggleVirtualMouseEnabled,
                        ),
                    ),
                    (
                        "Virtual Cursor Scale",
                        "Change the pointer size in menus",
                        SettingControl::Slider {
                            value_label: &ptr_size,
                            fraction: ptr_size_frac,
                            minus_action: Action::PointerSizeDelta(-0.10),
                            plus_action: Action::PointerSizeDelta(0.10),
                        },
                    ),
                    (
                        "Gyroscope Aiming",
                        "Tilt your phone for fine bow and crosshair aiming adjustments",
                        SettingControl::Toggle(touch_cfg.gyroscope, Action::ToggleGyro),
                    ),
                    (
                        "Gyroscope Sensitivity",
                        "Fine-tune motion tilt speed when Gyroscope Aiming is enabled",
                        SettingControl::Slider {
                            value_label: &gyro_sens,
                            fraction: gyro_sens_frac,
                            minus_action: Action::GyroSensDelta(-0.10),
                            plus_action: Action::GyroSensDelta(0.10),
                        },
                    ),
                ];

                ui.set_clip(Some([
                    content_x - 2.0,
                    list_top,
                    content_w + 4.0,
                    (list_bottom - list_top).max(1.0),
                ]));

                let picker_y = list_top - self.catalog.scroll;
                let half_w = (content_w - 8.0) * 0.5;
                for (i, (title, selected, style)) in [
                    (
                        "MCPE",
                        is_mcpe,
                        crate::ha_launcher::client::touch::ControlStyle::Mcpe,
                    ),
                    (
                        "GoyControl",
                        is_goy,
                        crate::ha_launcher::client::touch::ControlStyle::GoyControl,
                    ),
                ]
                .into_iter()
                .enumerate()
                {
                    let rect = [
                        content_x + i as f32 * (half_w + 8.0),
                        picker_y + 4.0,
                        half_w,
                        44.0,
                    ];
                    let action = Action::SelectControlMode(style);
                    self.list_targets.push((rect, action));
                    if let Some(hit) = ui.clip_rect(rect) {
                        ui.centered_fit(
                            Face::Medium,
                            14.0,
                            rect,
                            if selected { my3_text() } else { my3_muted() },
                            title,
                        );
                        ui.fill(
                            rect[0],
                            rect[1] + 42.0,
                            half_w,
                            if selected { 2.0 } else { 1.0 },
                            if selected { my3_accent() } else { my3_border() },
                        );
                        self.targets.push((hit, action));
                    }
                }

                for (i, (title, sub, ctrl)) in rows.into_iter().enumerate() {
                    let y = list_top + 52.0 + i as f32 * step_y - self.catalog.scroll;
                    draw_setting_card(
                        ui,
                        &mut self.targets,
                        &mut self.list_targets,
                        content_x,
                        y,
                        content_w,
                        card_h,
                        title,
                        sub,
                        ctrl,
                    );
                }
                ui.set_clip(None);
            }
            SettingsCategory::Experimental => {
                let c = &self.catalog.config;
                let count = 8;
                let max_scroll = (count as f32 * step_y - (list_bottom - list_top)).max(0.0);
                self.catalog.scroll = self.catalog.scroll.clamp(0.0, max_scroll);
                self.list_view = Some([list_top, list_bottom, max_scroll]);

                let active_mode_badge = if c.super_perf_mode {
                    "Super Perf Active"
                } else if c.battery_perf_mode {
                    "Battery Saver Active"
                } else if c.max_fps_mode {
                    "260 FPS Uncapped"
                } else {
                    "Balanced Default"
                };

                let rows: [(&str, &str, SettingControl<'_>); 8] = [
                    (
                        "Performance modes",
                        "Hardware-tuned presets for Mali-G52 / Adreno GPUs and high-refresh displays",
                        SettingControl::SectionHeader(active_mode_badge, Icon::Flask),
                    ),
                    (
                        "Performance",
                        "Aggressive chunk culling, fast clouds, minimal particles & Vulkan batching",
                        SettingControl::Toggle(c.super_perf_mode, Action::ToggleSuperPerf),
                    ),
                    (
                        "Battery saver",
                        "Caps framerate to 60 FPS with VSync and reduces background worker wakeups",
                        SettingControl::Toggle(c.battery_perf_mode, Action::ToggleBatteryPerf),
                    ),
                    (
                        "Uncapped frame rate",
                        "Disables VSync, unlocks framerate ceiling and requests maximum display Hz",
                        SettingControl::Toggle(c.max_fps_mode, Action::ToggleMaxFpsMode),
                    ),
                    (
                        "Rendering",
                        "4 MiB chunk upload budget boost, GPU pass profiling & leaf culling",
                        SettingControl::SectionHeader("Engine Tuning", Icon::Gear),
                    ),
                    (
                        "Faster terrain uploads",
                        "Allow up to 4 MiB per frame",
                        SettingControl::Toggle(c.fast_chunk_upload, Action::ToggleFastChunkUpload),
                    ),
                    (
                        "GPU profiling",
                        "Records per-pass GPU timings in diagnostic reports (adds minor overhead)",
                        SettingControl::Toggle(c.device.gpu_profile, Action::GpuProfile),
                    ),
                    (
                        "Simplify leaves",
                        "Simplifies dense foliage and changes its appearance; applies on next Play",
                        SettingControl::Toggle(
                            c.experimental_leaf_culling,
                            Action::ToggleExperimentalLeaves,
                        ),
                    ),
                ];

                ui.set_clip(Some([
                    content_x - 2.0,
                    list_top,
                    content_w + 4.0,
                    (list_bottom - list_top).max(1.0),
                ]));
                for (i, (title, sub, ctrl)) in rows.into_iter().enumerate() {
                    let y = list_top + i as f32 * step_y - self.catalog.scroll;
                    draw_setting_card(
                        ui,
                        &mut self.targets,
                        &mut self.list_targets,
                        content_x,
                        y,
                        content_w,
                        card_h,
                        title,
                        sub,
                        ctrl,
                    );
                }
                ui.set_clip(None);
            }
            SettingsCategory::Diagnostics => {
                let c = &self.catalog.config;
                let ru = is_ru();
                let text = |en, ru_label| if ru { ru_label } else { en };
                // The recorder lives in the game process. This switch schedules it, not a live session.
                let pending = c.record_performance || c.device.gpu_profile;
                let mut rows = vec![
                    (
                        if c.device.gpu_profile && !c.record_performance {
                            text("GPU recording on", "Запись через GPU")
                        } else if pending {
                            text("Recording on next Play", "Запись при запуске игры")
                        } else {
                            text("Record on Play", "Запись при запуске")
                        },
                        if c.device.gpu_profile {
                            text(
                                "GPU profiling also starts recording",
                                "Профиль GPU тоже включает запись",
                            )
                        } else {
                            text(
                                "Stop and save in Game → Diagnostics",
                                "В игре: Диагностика → Стоп и ZIP",
                            )
                        },
                        SettingControl::Toggle(c.record_performance, Action::RecordPerformance),
                    ),
                    (
                        text("Reports on this device", "Отчёты на устройстве"),
                        text(
                            "Logs and available recordings",
                            "Журналы и доступные записи",
                        ),
                        SettingControl::Button(
                            if self.diagnostic_export.is_some() {
                                text("Preparing…", "Подготовка…")
                            } else {
                                text("Export ZIP", "Экспорт ZIP")
                            },
                            Action::ExportDiagnostics,
                            false,
                        ),
                    ),
                    (
                        text("Benchmark", "Бенчмарк"),
                        text("5 scenes, 4 min 45 sec", "5 сцен, 4 мин 45 с"),
                        SettingControl::Button(
                            text("Run test", "Начать тест"),
                            Action::Benchmark,
                            false,
                        ),
                    ),
                    (
                        text("Saved tests", "Сохранённые тесты"),
                        text("Share or delete a report", "Отправить или удалить отчёт"),
                        SettingControl::Button(
                            text("Results", "Результаты"),
                            Action::SavedBenchmarks,
                            false,
                        ),
                    ),
                    (
                        text("Logs and files", "Журналы и файлы"),
                        text(
                            "Extra profiling can slow the game",
                            "Профилирование замедляет игру",
                        ),
                        SettingControl::Button(
                            if self.diagnostic_details {
                                text("Hide", "Скрыть")
                            } else {
                                text("Details", "Подробнее")
                            },
                            Action::DiagnosticDetails,
                            false,
                        ),
                    ),
                ];
                if self.diagnostic_details {
                    rows.extend([
                        (
                            text("Detailed benchmark", "Подробный тест"),
                            text("Track camera and terrain queues", "Камера и очереди чанков"),
                            SettingControl::Toggle(
                                crate::benchmark::mobile::detail_enabled(),
                                Action::BenchmarkDetails,
                            ),
                        ),
                        (
                            text("Last report", "Последний отчёт"),
                            text("Device settings and errors", "Устройство и ошибки"),
                            SettingControl::Button(text("Summary", "Сводка"), Action::Logs, false),
                        ),
                        (
                            text("Frame timings", "Время кадров"),
                            text("Inspect the raw recording", "Исходная запись"),
                            SettingControl::Button("JSONL", Action::ExportPerformance, false),
                        ),
                        (
                            text("World files", "Файлы миров"),
                            text("Copy or back up saves", "Копировать сохранения"),
                            SettingControl::Button(
                                text("Files", "Файлы"),
                                Action::WorldFiles,
                                false,
                            ),
                        ),
                    ]);
                }
                let max_scroll = (rows.len() as f32 * step_y - (list_bottom - list_top)).max(0.0);
                self.catalog.scroll = self.catalog.scroll.clamp(0.0, max_scroll);
                self.list_view = Some([list_top, list_bottom, max_scroll]);

                ui.set_clip(Some([
                    content_x - 2.0,
                    list_top,
                    content_w + 4.0,
                    (list_bottom - list_top).max(1.0),
                ]));
                for (i, (title, sub, ctrl)) in rows.into_iter().enumerate() {
                    let y = list_top + i as f32 * step_y - self.catalog.scroll;
                    draw_setting_card(
                        ui,
                        &mut self.targets,
                        &mut self.list_targets,
                        content_x,
                        y,
                        content_w,
                        card_h,
                        title,
                        sub,
                        ctrl,
                    );
                }
                ui.set_clip(None);
            }
            // Not reachable from the category grid yet.
            SettingsCategory::Overview | SettingsCategory::Account => {}
        }
    }

    pub(super) fn activate(&mut self, events: &ActiveEventLoop) -> Result<()> {
        let (Some(r), Some(gui)) = (&self.renderer, &self.gui) else {
            return Ok(());
        };
        let mut b = HudBatch::scratch([r.config.width, r.config.height]);
        let ui = Ui::mobile(&gui.atlas, &mut b, (0.0, 0.0));
        let p = self.focus.and_then(|index| self.targets.get(index)).map_or(
            [
                self.cursor.0 as f32 / ui.density,
                self.cursor.1 as f32 / ui.density,
            ],
            |([x, y, w, h], _)| [x + w / 2.0, y + h / 2.0],
        );
        let action = self
            .targets
            .iter()
            .rev()
            .find(|([x, y, w, h], _)| {
                (*x..*x + *w).contains(&p[0]) && (*y..*y + *h).contains(&p[1])
            })
            .map(|(_, a)| *a);
        if crate::ha_launcher::documents::busy() {
            return Ok(());
        }
        if !action_allowed(action, self.exit_confirmation, self.catalog.busy()) {
            return Ok(());
        }
        self.feedback = action.map(|action| (action, std::time::Instant::now()));
        self.focus = None;
        let page_changed = match action {
            Some(Action::Page(page)) => page != self.catalog.page,
            Some(Action::SettingsCat(cat)) => cat != self.catalog.settings_category,
            Some(Action::SetInstalledSubTab(tab)) => tab != self.catalog.installed_sub_tab,
            _ => false,
        };
        if page_changed && self.catalog.config.launcher_haptics {
            crate::android::ui_pulse(false);
        }
        match action {
            Some(Action::PauseInstall) => {
                let next = !self.install_paused.load(Ordering::Relaxed);
                self.install_paused.store(next, Ordering::Relaxed);
            }
            Some(Action::CancelInstall) => {
                self.install_cancelled.store(true, Ordering::Relaxed);
                self.install_paused.store(false, Ordering::Relaxed);
                self.worker = None;
                self.catalog.status = "Game preparation cancelled.".into();
            }
            Some(Action::PauseCatalogDownload) => {
                self.catalog.toggle_pause();
            }
            Some(Action::CancelCatalogDownload) => {
                self.catalog.cancel_download();
            }
            Some(Action::ConfirmExit) => {
                if self.exit_confirmation {
                    events.exit();
                }
            }
            Some(Action::SettingsCat(cat)) => {
                self.catalog.editing = None;
                crate::ha_launcher::platform::hide();
                clear_slider_input();
                self.catalog.settings_category = cat;
                self.catalog.scroll = 0.0;
                self.anim.trigger_page_transition();
            }
            Some(Action::OpenProject(index)) => {
                if let Some(project) = self.catalog.results.get(index).cloned() {
                    self.catalog
                        .open_project_modal(&self.home, project, None, Some(index));
                }
            }
            Some(Action::OpenBundledProject(id)) => {
                if let Some((_, title, desc)) =
                    crate::ha_launcher::client::mod_list::ANDROID_BUNDLED
                        .iter()
                        .find(|(bid, _, _)| *bid == id)
                {
                    let project = crate::ha_launcher::browser::Project {
                        source: crate::ha_launcher::browser::SourceId::Sunrise,
                        id: (*id).to_owned(),
                        slug: (*id).to_owned(),
                        title: (*title).to_owned(),
                        summary: (*desc).to_owned(),
                        author: "Sunrise Built-in".into(),
                        downloads: 0,
                        icon: None,
                        page: String::new(),
                        kind: crate::ha_launcher::browser::Kind::Mod,
                        license: "MIT / Apache-2.0".into(),
                        game_versions: vec![crate::ha_launcher::browser::GAME.into()],
                        loaders: vec!["sunrise".into()],
                    };
                    self.catalog
                        .open_project_modal(&self.home, project, Some(id), None);
                }
            }
            Some(Action::CloseProjectModal) => {
                self.catalog.project_modal = None;
                self.catalog.modal_worker = None;
            }
            Some(Action::SelectModalVersion(v_idx)) => {
                if let Some(modal) = &mut self.catalog.project_modal
                    && v_idx < modal.versions.len()
                {
                    modal.selected_version = v_idx;
                }
            }
            Some(Action::InstallModalProject) => {
                if let Some(modal) = self.catalog.project_modal.take() {
                    self.catalog.modal_worker = None;
                    if let Some(id) = modal.bundled_id {
                        self.toggle_bundled_mod(id)?;
                    } else if let Some(idx) = modal.catalog_index {
                        // A search response can replace this row while the dialog is open.
                        if self.catalog.results.get(idx).is_some_and(|p| {
                            p.source == modal.project.source && p.id == modal.project.id
                        }) {
                            self.catalog.install(&self.home, idx);
                        } else {
                            self.catalog.status =
                                tr("Results changed. Open the project again.").into();
                        }
                    }
                }
            }
            Some(Action::LauncherLanguage) => self.open_chooser(chooser::Kind::LauncherLanguage),
            Some(Action::ChooseLauncherLanguage(code)) => {
                let mut config = self.catalog.config.clone();
                config.launcher_language = code.map(str::to_owned);
                config.save(&self.home)?;
                config.apply_launcher_language(&self.home);
                self.catalog.config = config;
                self.chooser = None;
            }
            Some(Action::UiScale) => self.open_chooser(chooser::Kind::UiScale),
            Some(Action::ChooseUiScale(pct)) => {
                self.catalog.config.ui_scale_percent = pct;
                crate::ha_launcher::client::ui_theme::set_ui_scale_percent(pct);
                self.catalog.config.save(&self.home)?;
                self.chooser = None;
                self.catalog.status = format!(
                    "Launcher UI scale set to {}.",
                    self.catalog.config.ui_scale_label()
                );
            }
            // Video settings mutations
            Some(Action::RenderScaleDelta(delta)) => {
                self.modify_game_settings(|s| {
                    s.sunrise.resolution_scale =
                        (s.sunrise.resolution_scale as i32 + delta).clamp(25, 200) as u32
                });
            }
            Some(Action::RenderDistDelta(delta)) => {
                self.modify_game_settings(|s| {
                    s.render_distance = (s.render_distance + delta).clamp(2, 32);
                });
            }
            Some(Action::SimDistDelta(delta)) => {
                self.modify_game_settings(|s| {
                    s.simulation_distance = (s.simulation_distance + delta).clamp(5, 32);
                });
            }
            Some(Action::FovDelta(delta)) => {
                self.modify_game_settings(|s| {
                    s.fov = (s.fov + delta).clamp(30.0, 110.0);
                });
            }
            Some(Action::CycleMaxFps) => {
                self.modify_game_settings(|s| {
                    s.max_fps = match s.max_fps {
                        0..=45 => 60,
                        46..=75 => 90,
                        76..=105 => 120,
                        106..=200 => 260,
                        _ => 30,
                    };
                });
            }
            Some(Action::CycleGraphicsPreset) => {
                self.modify_game_settings(|s| {
                    s.graphics_preset = match s.graphics_preset.as_str() {
                        "fast" => "fancy".into(),
                        "fancy" => "fabulous".into(),
                        _ => "fast".into(),
                    };
                });
            }
            Some(Action::ToggleVsync) => {
                self.modify_game_settings(|s| s.vsync = !s.vsync);
            }
            Some(Action::ToggleSmoothLighting) => {
                self.modify_game_settings(|s| s.smooth_lighting = !s.smooth_lighting);
            }
            Some(Action::CycleClouds) => {
                self.modify_game_settings(|s| {
                    s.clouds = match s.clouds.as_str() {
                        "false" => "fast".into(),
                        "fast" => "true".into(),
                        _ => "false".into(),
                    };
                });
            }
            Some(Action::ToggleMenuBlur) => {
                self.modify_game_settings(|s| {
                    s.menu_blur = if s.menu_blur > 0 { 0 } else { 4 };
                });
            }
            // Experimental settings mutations
            Some(Action::ToggleSuperPerf) => {
                self.catalog.config.super_perf_mode = !self.catalog.config.super_perf_mode;
                if self.catalog.config.super_perf_mode {
                    self.catalog.config.battery_perf_mode = false;
                    self.catalog.config.renderer =
                        crate::ha_launcher::catalog::RendererMode::Vulkan;
                }
                crate::ha_launcher::client::ui_theme::motion::set_reduced_motion(
                    self.catalog.config.super_perf_mode || self.catalog.config.battery_perf_mode,
                );
                self.catalog.config.save(&self.home)?;
                self.catalog.config.apply_experimental_to_game(&self.home);
                self.catalog.status = if self.catalog.config.super_perf_mode {
                    "Super Performance Mode enabled: fast chunk culling, minimal particles & Vulkan batching."
                } else {
                    "Super Performance Mode disabled."
                }
                .into();
            }
            Some(Action::ToggleBatteryPerf) => {
                self.catalog.config.battery_perf_mode = !self.catalog.config.battery_perf_mode;
                if self.catalog.config.battery_perf_mode {
                    self.catalog.config.super_perf_mode = false;
                    self.catalog.config.max_fps_mode = false;
                }
                crate::ha_launcher::client::ui_theme::motion::set_reduced_motion(
                    self.catalog.config.super_perf_mode || self.catalog.config.battery_perf_mode,
                );
                self.catalog.config.save(&self.home)?;
                self.catalog.config.apply_experimental_to_game(&self.home);
                self.catalog.status = if self.catalog.config.battery_perf_mode {
                    "Battery Performance Mode enabled: 60 FPS cap with VSync and balanced workers."
                } else {
                    "Battery Performance Mode disabled."
                }
                .into();
            }
            Some(Action::ToggleMaxFpsMode) => {
                self.catalog.config.max_fps_mode = !self.catalog.config.max_fps_mode;
                if self.catalog.config.max_fps_mode {
                    self.catalog.config.battery_perf_mode = false;
                }
                self.catalog.config.save(&self.home)?;
                self.catalog.config.apply_experimental_to_game(&self.home);
                self.catalog.status = if self.catalog.config.max_fps_mode {
                    "Max FPS Mode enabled: 260 FPS uncapped with VSync disabled."
                } else {
                    "Max FPS Mode disabled."
                }
                .into();
            }
            Some(Action::ToggleExperimentalLeaves) => {
                self.catalog.config.experimental_leaf_culling ^= true;
                self.catalog.config.save(&self.home)?;
            }
            Some(Action::ToggleFastChunkUpload) => {
                self.catalog.config.fast_chunk_upload = !self.catalog.config.fast_chunk_upload;
                self.catalog.config.save(&self.home)?;
                self.catalog.config.apply_experimental_to_game(&self.home);
                self.catalog.status = if self.catalog.config.fast_chunk_upload {
                    "Fast Chunk Mesh Upload Boost active."
                } else {
                    "Standard chunk mesh upload active."
                }
                .into();
            }
            // Controls & Control Editor actions
            Some(Action::SelectControlMode(style)) => {
                let game_home = self.catalog.config.game_home(&self.home);
                let mut touch = crate::ha_launcher::client::touch::Settings::load_from(
                    &game_home.join("sunrise-touch.json"),
                );
                touch.switch_control_system(&game_home, style);
                self.catalog.status = format!(
                    "Control Mode set to {} (Active preset: '{}').",
                    style.label(),
                    touch.preset_name
                );
            }
            Some(Action::OpenControlEditor) => {
                let game_home = self.catalog.config.game_home(&self.home);
                let mut tc = crate::ha_launcher::client::touch::TouchControls::default();
                tc.settings = crate::ha_launcher::client::touch::Settings::load_from(
                    &game_home.join("sunrise-touch.json"),
                );
                tc.open_editor();
                self.control_editor = Some(tc);
            }
            Some(Action::CloseControlEditor) => {
                if let Some(mut tc) = self.control_editor.take() {
                    let game_home = self.catalog.config.game_home(&self.home);
                    if !tc.settings.is_default_preset() {
                        let _ = tc.settings.save_replace_preset(&game_home);
                    } else {
                        let _ = tc.settings.save_to(&game_home.join("sunrise-touch.json"));
                    }
                    self.catalog.status = format!(
                        "Saved {} preset '{}'.",
                        tc.settings.control_style.label(),
                        tc.settings.preset_name
                    );
                }
            }
            Some(Action::ControlProfileChooser) => {
                self.open_chooser(chooser::Kind::ControlProfile);
            }
            Some(Action::ChooseControlProfile(idx)) => {
                let game_home = self.catalog.config.game_home(&self.home);
                let mut touch = crate::ha_launcher::client::touch::Settings::load_from(
                    &game_home.join("sunrise-touch.json"),
                );
                let style = touch.control_style;
                let presets =
                    crate::ha_launcher::client::touch::Settings::list_presets(&game_home, style);
                if let Some(meta) = presets.get(idx as usize) {
                    touch.select_preset(&game_home, style, &meta.id);
                    self.catalog.status = format!(
                        "Selected {} preset '{}' ({}).",
                        style.label(),
                        meta.name,
                        meta.description
                    );
                }
                self.chooser = None;
            }
            Some(Action::CopyActivePreset) => {
                let game_home = self.catalog.config.game_home(&self.home);
                let touch = crate::ha_launcher::client::touch::Settings::load_from(
                    &game_home.join("sunrise-touch.json"),
                );
                self.catalog.config.preset_edit_mode = "copy".into();
                self.catalog.config.custom_profile_name = format!("{} Copy", touch.preset_name);
                self.catalog.config.custom_profile_desc = touch.preset_description.clone();
                self.catalog.editing = Some("profile_name");
                crate::ha_launcher::platform::show(&self.catalog.config.custom_profile_name);
                self.catalog.status = format!(
                    "Step 1/2: Enter new {} preset name and press Enter.",
                    touch.control_style.label()
                );
            }
            Some(Action::EditActivePresetMeta) => {
                let game_home = self.catalog.config.game_home(&self.home);
                let touch = crate::ha_launcher::client::touch::Settings::load_from(
                    &game_home.join("sunrise-touch.json"),
                );
                if touch.is_default_preset() {
                    self.catalog.status = format!(
                        "{} Default preset is protected and cannot be renamed or overwritten. Use 'Copy Preset' to create an editable copy.",
                        touch.control_style.label()
                    );
                } else {
                    self.catalog.config.preset_edit_mode = "edit".into();
                    self.catalog.config.custom_profile_name = touch.preset_name.clone();
                    self.catalog.config.custom_profile_desc = touch.preset_description.clone();
                    self.catalog.editing = Some("profile_name");
                    crate::ha_launcher::platform::show(&self.catalog.config.custom_profile_name);
                    self.catalog.status = format!(
                        "Step 1/2: Edit {} preset name and press Enter.",
                        touch.control_style.label()
                    );
                }
            }
            Some(Action::SaveControlProfileAsNew) => {
                let game_home = self.catalog.config.game_home(&self.home);
                let touch = crate::ha_launcher::client::touch::Settings::load_from(
                    &game_home.join("sunrise-touch.json"),
                );
                self.catalog.config.preset_edit_mode = "copy".into();
                self.catalog.config.custom_profile_name = format!("{} Copy", touch.preset_name);
                self.catalog.config.custom_profile_desc = touch.preset_description.clone();
                self.catalog.editing = Some("profile_name");
                crate::ha_launcher::platform::show(&self.catalog.config.custom_profile_name);
                self.catalog.status = format!(
                    "Step 1/2: Enter new {} preset name and press Enter.",
                    touch.control_style.label()
                );
            }
            Some(Action::ExportControlProfile) => {
                let game_home = self.catalog.config.game_home(&self.home);
                let touch = crate::ha_launcher::client::touch::Settings::load_from(
                    &game_home.join("sunrise-touch.json"),
                );
                match touch.export_profile(&self.home, &game_home, &touch.preset_id) {
                    Ok(path) => {
                        let file_name = path
                            .file_name()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .into_owned();
                        let _ = crate::ha_launcher::platform::open_documents("reports");
                        self.catalog.status = format!(
                            "Exported '{}' to Reports & controls/{}/{}.json.",
                            file_name,
                            touch.control_style.storage_subdir(),
                            touch.preset_id
                        );
                    }
                    Err(e) => self.catalog.status = e.to_string(),
                }
            }
            Some(Action::ImportControlProfile) => {
                let game_home = self.catalog.config.game_home(&self.home);
                let touch = crate::ha_launcher::client::touch::Settings::load_from(
                    &game_home.join("sunrise-touch.json"),
                );
                let _ = std::fs::create_dir_all(
                    game_home
                        .join("controls")
                        .join(touch.control_style.storage_subdir()),
                );
                let _ = crate::ha_launcher::platform::open_documents(
                    crate::ha_launcher::document_store::ROOT,
                );
                self.catalog.status = format!(
                    "Place any .json preset file in controls/{}/ and select it under {} Preset Selector.",
                    touch.control_style.storage_subdir(),
                    touch.control_style.label()
                );
            }
            Some(Action::MouseSensDelta(delta)) => {
                self.modify_game_settings(|s| {
                    s.sensitivity = (s.sensitivity + f64::from(delta)).clamp(0.05, 1.0);
                });
            }
            Some(Action::TouchSensDelta(delta)) => {
                self.modify_touch_settings(|t| {
                    t.sensitivity = (t.sensitivity + delta).clamp(0.10, 3.0);
                });
            }
            Some(Action::VirtualMouseSpeedDelta(delta)) => {
                self.modify_touch_settings(|t| {
                    t.virtual_mouse_sensitivity =
                        (t.virtual_mouse_sensitivity + delta).clamp(0.25, 3.0);
                });
            }
            Some(Action::ButtonScaleDelta(delta)) => {
                self.modify_touch_settings(|t| {
                    t.button_scale = (t.button_scale + delta).clamp(0.60, 1.60);
                });
            }
            Some(Action::ToggleControlScheme) => {
                self.modify_touch_settings(|t| {
                    t.mode = match t.mode {
                        crate::ha_launcher::client::touch::Mode::Crosshair => {
                            crate::ha_launcher::client::touch::Mode::Tap
                        }
                        crate::ha_launcher::client::touch::Mode::Tap => {
                            crate::ha_launcher::client::touch::Mode::Dpad
                        }
                        crate::ha_launcher::client::touch::Mode::Dpad => {
                            crate::ha_launcher::client::touch::Mode::Crosshair
                        }
                    };
                });
            }
            Some(Action::ToggleSplitControls) => {
                self.modify_touch_settings(|t| t.toggle_split_touch());
            }
            Some(Action::ToggleSprintLatch) => {
                self.modify_touch_settings(|t| t.sprint_toggle = !t.sprint_toggle);
            }
            Some(Action::ToggleLeftHanded) => {
                self.modify_touch_settings(|t| t.left_handed = !t.left_handed);
            }
            Some(Action::ToggleInvertY) => {
                let mut next = false;
                self.modify_game_settings(|s| {
                    s.invert_y = !s.invert_y;
                    next = s.invert_y;
                });
                self.modify_touch_settings(|t| t.invert_y = next);
            }
            Some(Action::ToggleGyro) => {
                self.modify_touch_settings(|t| t.gyroscope = !t.gyroscope);
            }
            Some(Action::GyroSensDelta(delta)) => {
                self.modify_touch_settings(|t| {
                    t.gyro_sensitivity = (t.gyro_sensitivity + delta).clamp(0.10, 3.0);
                });
            }
            Some(Action::ToggleVirtualMouseEnabled) => {
                self.modify_touch_settings(|t| {
                    t.virtual_mouse_enabled = !t.virtual_mouse_enabled;
                });
            }
            Some(Action::PointerSizeDelta(delta)) => {
                self.modify_touch_settings(|t| {
                    t.virtual_mouse_pointer_scale =
                        (t.virtual_mouse_pointer_scale + delta).clamp(0.50, 2.00);
                });
            }
            Some(Action::CycleJoystickZone) => {
                self.modify_touch_settings(|t| {
                    t.joystick_style.move_area = t.joystick_style.move_area.next();
                });
            }
            Some(Action::ToggleTouchUiVibrate) => {
                self.modify_touch_settings(|t| t.ui_vibrate = !t.ui_vibrate);
            }
            Some(Action::ToggleControlHub) => {
                self.modify_touch_settings(|t| t.show_control_hub = !t.show_control_hub);
            }
            Some(Action::ToggleTouchVibrate) => {
                self.modify_touch_settings(|t| t.vibrate = !t.vibrate);
            }
            Some(Action::ToggleAutoJump) => {
                self.modify_game_settings(|s| s.auto_jump = !s.auto_jump);
            }
            Some(Action::ToggleInventoryControls) => {
                self.modify_touch_settings(|t| t.inventory_controls = !t.inventory_controls);
            }
            Some(Action::GameDisplay(option)) => self.open_chooser(chooser::Kind::Display(option)),
            Some(Action::ChooseDisplay(option, value)) => {
                self.modify_game_settings(|s| option.set(s, value));
                self.configure_screen();
                self.chooser = None;
            }
            Some(Action::DisplayMarginDelta(option, delta)) => {
                self.modify_game_settings(|s| option.set(s, option.value(s) + delta));
            }
            Some(Action::ToggleBundled(id)) => {
                self.toggle_bundled_mod(id)?;
            }
            Some(Action::GameFiles) => {
                self.catalog.status = if crate::ha_launcher::platform::open_documents(crate::ha_launcher::document_store::ROOT) {
                    "Game files opened. Worlds, mods, packs, shaders and reports are available here."
                } else { "Open system Files > Kyorin." }.into();
            }
            Some(Action::WorldFiles) => {
                let id = crate::ha_launcher::document_store::folder_id(
                    self.catalog.config.profile,
                    "worlds",
                );
                self.catalog.status = if crate::ha_launcher::platform::open_documents(&id) {
                    "In Android Files, select a complete world folder, then Copy to a folder you choose."
                } else { "Open system Files > Kyorin > Worlds. Copy complete world folders while the game is closed." }.into();
            }
            Some(Action::WorkerLimit) => self.open_chooser(chooser::Kind::WorkerLimit),
            Some(Action::ChooseWorkerLimit(limit)) => {
                self.catalog.config.worker_limit = limit.min(64);
                self.catalog.config.save(&self.home)?;
                self.chooser = None;
                self.catalog.status = "Chunk worker ceiling saved. Applies on the next Play; other engine threads are unchanged.".into();
            }
            Some(Action::GpuProfile) => {
                self.catalog.config.device.gpu_profile ^= true;
                self.catalog.status="Detailed GPU profiling records diagnostics and has overhead. Reports remain on this device.".into();
                self.catalog.config.save(&self.home)?;
            }

            Some(Action::ModSource(origin)) => {
                self.catalog.config.mod_source = origin;
                self.catalog.config.save(&self.home)?;
                self.catalog.offset = 0;
                self.catalog.browse(&self.home);
            }
            Some(Action::ShaderSource(origin)) => {
                self.catalog.config.shader_source = origin;
                self.catalog.config.save(&self.home)?;
                self.catalog.offset = 0;
                self.catalog.browse(&self.home);
            }
            Some(Action::OpenFolder(kind)) => {
                crate::ha_launcher::platform::hide();
                let folder = match kind {
                    crate::ha_launcher::client::content_files::Kind::Mods => "mods",
                    crate::ha_launcher::client::content_files::Kind::Packs => "packs",
                    crate::ha_launcher::client::content_files::Kind::Shaders => "shaders",
                };
                let id = crate::ha_launcher::document_store::folder_id(
                    self.catalog.config.profile,
                    folder,
                );
                self.catalog.status = if crate::ha_launcher::platform::open_documents(&id) {
                    "Opened in Files. Return here after copying files.".into()
                } else {
                    "Open the system Files app and choose Kyorin.".into()
                };
            }
            Some(Action::Import(kind)) => {
                crate::ha_launcher::platform::hide();
                let home = self.catalog.config.game_home(&self.home);
                if let Err(e) = crate::ha_launcher::documents::begin(kind, home) {
                    self.catalog.status = e;
                }
            }
            Some(Action::ToggleSection(i)) => {
                self.catalog.sections[i] = !self.catalog.sections[i];
                self.catalog.scroll = 0.0;
            }
            Some(Action::ToggleLocal(i)) => self.catalog.toggle_local(&self.home, i),
            Some(Action::DeleteLocal(i)) => {
                self.catalog.pending_delete = self.catalog.local.get(i).cloned();
                if let Some(item) = &self.catalog.pending_delete {
                    self.chooser = Some(super::chooser::Chooser::confirm_delete(item.file.clone()));
                }
            }
            Some(Action::ConfirmDeleteLocal) => {
                self.catalog.remove_local(&self.home);
                self.chooser = None;
            }
            Some(Action::Repository) => {
                self.catalog.status = if crate::ha_launcher::platform::open_repository() {
                    "Repository opened in browser."
                } else {
                    "No browser available to open the repository."
                }
                .into();
            }
            Some(Action::Discord) => {
                self.catalog.status = if crate::ha_launcher::platform::open_discord() {
                    "Starling's Discord opened."
                } else {
                    "No app available to open Starling's Discord."
                }
                .into();
            }
            Some(Action::Account) => {
                self.catalog.editing = None;
                crate::ha_launcher::platform::hide();
                self.login.refresh_status();
                self.login.visible = true;
                self.login.offline = false;
                self.login.ely = false;
                if self.login.signed_in {
                    // Already signed in: open the selector, with the current
                    // Microsoft/Ely.by account called out, instead of asking
                    // the player to choose a provider again.
                    self.login.providers = false;
                    self.login.choosing = true;
                    self.login.account_offset = 0;
                } else {
                    self.login.providers = true;
                    self.login.choosing = false;
                }
            }
            Some(Action::AddAccount) => {
                self.login.choosing = false;
                self.login.providers = true;
                self.login.offline = false;
                self.login.ely = false;
                self.login.visible = true;
            }
            Some(Action::OfflineAccount | Action::MicrosoftAccount) => {
                self.login.providers = false;
                self.login.offline = matches!(action, Some(Action::OfflineAccount));
                self.login.ely = false;
                self.login.choosing = false;
                self.login.visible = true;
            }
            Some(Action::SavedAccounts) => {
                self.login.providers = false;
                self.login.refresh_status();
                self.login.choosing = true;
                self.login.ely = false;
            }
            Some(Action::SavedPage(next)) => {
                if next && self.login.account_offset + 3 < self.login.saved_accounts.len() {
                    self.login.account_offset += 3;
                } else if !next {
                    self.login.account_offset = self.login.account_offset.saturating_sub(3);
                }
            }
            Some(Action::SelectAccount(index)) => {
                let mut accounts = crate::ha_launcher::account::Accounts::load();
                if let Some(account) = self.login.saved_accounts.get(index)
                    && accounts.accounts.iter().any(|a| a.key() == account.key())
                {
                    accounts.selected = Some(account.key());
                    accounts.save()?;
                }
                self.login.refresh_status();
                self.refresh_wardrobe_account();
            }
            Some(Action::SelectOffline) => {
                self.catalog.config.save(&self.home)?;
                self.catalog.editing = None;
                crate::ha_launcher::platform::hide();
                self.login.hide();
                let mut accounts = crate::ha_launcher::account::Accounts::load();
                accounts.selected = None;
                accounts.save()?;
                self.login.choosing = false;
                self.login.refresh_status();
                self.refresh_wardrobe_account();
            }
            Some(Action::ElySignIn) => {
                self.login.providers = false;
                self.login.close();
                self.login.ely = true;
                self.login.visible = true;
            }
            Some(Action::SubmitEly) => {
                self.catalog.editing = None;
                crate::ha_launcher::platform::hide();
                if !self.login.pending() {
                    self.login.start_ely();
                }
            }
            Some(Action::CloseLogin) => {
                self.login.hide();
                crate::ha_launcher::platform::hide();
                self.catalog.editing = None;
                self.refresh_wardrobe_account();
            }
            Some(Action::DeviceSignIn) => {
                self.login
                    .start_device(&self.catalog.config.microsoft_client_id);
            }
            Some(Action::CopyLoginCode) => self.login.copy_code(),
            Some(Action::CancelLogin) => {
                self.login.close();
                self.login.visible = true;
            }
            Some(Action::ReviewApp) => self.login.review_app(),
            Some(Action::SignIn) => {
                self.login.start(&self.catalog.config.microsoft_client_id);
            }
            Some(Action::SignOut) => {
                self.login.sign_out();
                self.refresh_wardrobe_account();
            }
            Some(Action::LoginLink) => self.login.open_link(),
            Some(Action::Page(page)) => {
                if page == Page::Play && self.catalog.page != Page::Play {
                    self.save_profile = None;
                }
                clear_slider_input();
                if page == Page::Skins {
                    self.wardrobe.open(
                        &self.catalog.config.name,
                        &self.catalog.config.microsoft_client_id,
                    );
                }
                self.catalog.editing = None;
                self.catalog.project_modal = None;
                self.catalog.modal_worker = None;
                if crate::ha_launcher::platform::active() {
                    crate::ha_launcher::platform::hide();
                }
                if page == Page::Installed {
                    self.catalog.installed_sub_tab =
                        crate::ha_launcher::catalog::InstalledSubTab::Library;
                }
                if page == Page::Settings {
                    self.catalog.settings_category = SettingsCategory::Overview;
                }
                self.catalog.page = page;
                self.catalog.scroll = 0.0;
                self.error = None;
                self.catalog.offset = 0;
                self.catalog.browse(&self.home);
            }
            Some(Action::Play) => self.action(events)?,
            Some(Action::Benchmark) => self.request_launch(true)?,
            Some(Action::SavedBenchmarks) => crate::android::show_benchmarks(),
            Some(Action::ChooseSetupDestination(directly)) => {
                self.setup_destination_open = false;
                self.catalog.config.open_directly = directly;
                self.catalog.config.onboarding =
                    crate::ha_launcher::catalog::OnboardingState::Chosen;
                self.action(events)?;
            }
            Some(Action::WardrobeKind(cape)) => {
                self.wardrobe.set_tab(cape);
                self.catalog.scroll = 0.0;
            }
            Some(Action::WardrobeSelect(index)) => self.wardrobe.select(index),
            Some(Action::WardrobeImport) => self.wardrobe.import(),
            Some(Action::WardrobeCloud) => self
                .wardrobe
                .cloud(&self.catalog.config.microsoft_client_id, None),
            Some(Action::WardrobeUpload) => self.wardrobe.cloud(
                &self.catalog.config.microsoft_client_id,
                Some(wardrobe::CloudAction::Upload),
            ),
            Some(Action::WardrobeActivateCape(index)) => self.wardrobe.cloud(
                &self.catalog.config.microsoft_client_id,
                Some(wardrobe::CloudAction::Cape(index)),
            ),
            Some(Action::WardrobeUseCloud) => self.wardrobe.use_cloud(),
            Some(Action::WardrobeModel) => self.wardrobe.model(),
            Some(Action::WardrobeRotate(direction)) => {
                self.wardrobe.camera.rotate(-direction as f32 * 25.0, 0.0);
                self.wardrobe.preview();
            }
            Some(Action::WardrobeZoom(inward)) => {
                self.wardrobe
                    .camera
                    .zoom(if inward { 1.15 } else { 1.0 / 1.15 });
                self.wardrobe.preview();
            }
            Some(Action::WardrobeHideCape) => self.wardrobe.hide_cape(),
            Some(Action::Search) => {
                crate::ha_launcher::platform::hide();
                self.catalog.offset = 0;
                self.catalog.search(&self.home);
            }
            Some(Action::FinishNameEdit) => {
                let name_changed = self.catalog.editing.take() == Some("name");
                crate::ha_launcher::platform::hide();
                if name_changed {
                    self.refresh_wardrobe_account();
                    self.catalog.config.touch_name_changed();
                    self.catalog.config.save(&self.home)?;
                }
            }
            Some(Action::Field(name)) => {
                if let Some(value) = self.login.field(name) {
                    self.catalog.editing = Some(name);
                    if name == "ely_password" || name == "ely_otp" {
                        crate::ha_launcher::platform::show_secret(value);
                    } else {
                        crate::ha_launcher::platform::show(value);
                    }
                    return Ok(());
                }
                if name == "render_scale" {
                    self.catalog.render_scale_text = self
                        .catalog
                        .config
                        .game_render_scale(&self.home)
                        .percent()
                        .to_string();
                    self.chooser = None;
                }
                self.catalog.editing = Some(name);
                let initial = match name {
                    "name" => &self.catalog.config.name,
                    "profile_name" => &self.catalog.config.custom_profile_name,
                    "profile_desc" => &self.catalog.config.custom_profile_desc,
                    "render_scale" => &self.catalog.render_scale_text,
                    "client_id" => &self.catalog.config.microsoft_client_id,
                    "theme_bg" => &self.catalog.config.theme.custom_bg_hex,
                    "theme_surface" => &self.catalog.config.theme.custom_surface_hex,
                    "theme_accent" => &self.catalog.config.theme.custom_accent_hex,
                    "theme_grad_start" => &self.catalog.config.theme.gradient_start_hex,
                    "theme_grad_mid" => &self.catalog.config.theme.gradient_mid_hex,
                    "theme_grad_end" => &self.catalog.config.theme.gradient_end_hex,
                    "installed_search" => &self.catalog.installed_query,
                    "fm_rename" | "fm_new_folder" => &self.catalog.fm_input_text,
                    _ => &self.catalog.query,
                };
                crate::ha_launcher::platform::show(initial);
            }
            Some(Action::Install(i)) => self.catalog.install(&self.home, i),
            Some(Action::Next) => {
                self.catalog.offset += 12;
                self.catalog.search(&self.home);
            }
            Some(Action::Previous) => {
                self.catalog.offset = self.catalog.offset.saturating_sub(12);
                self.catalog.search(&self.home);
            }
            Some(Action::Profile) => self.open_chooser(chooser::Kind::Profile),
            Some(Action::Renderer) => self.open_chooser(chooser::Kind::Renderer),
            Some(Action::RenderScale) => self.open_chooser(chooser::Kind::RenderScale),
            Some(Action::ChooseRenderScale(scale)) => {
                self.catalog.config.set_game_render_scale(&self.home, scale);
                self.chooser = None;
            }
            Some(Action::InputHost) => self.open_chooser(chooser::Kind::InputHost),
            Some(Action::ChooseInputHost(mode)) => {
                self.catalog.config.input_host = mode;
                self.catalog.config.save(&self.home)?;
                self.chooser = None;
                crate::ha_launcher::configure_input_mode(mode);
            }
            Some(Action::ChooseRenderer(mode)) => {
                self.catalog.config.renderer = mode;
                self.catalog.config.save(&self.home)?;
                self.catalog.config.apply_renderer_to_game(&self.home);
                self.chooser = None;
            }
            Some(Action::ChooseProfile(profile)) => {
                std::fs::create_dir_all(if profile == 0 {
                    self.home.clone()
                } else {
                    self.home
                        .join("profiles")
                        .join(format!("profile-{profile}"))
                })?;
                self.catalog.config.profile = profile;
                self.catalog.config.apply_launcher_language(&self.home);
                self.audio = None; // Read the new profile’s master volume on the next cue.
                self.catalog.config.save(&self.home)?;
                self.catalog.refresh(&self.home);
                crate::ha_launcher::display::migrate_preferences(&self.catalog.config, &self.home);
                self.configure_screen();
                self.chooser = None;
            }
            Some(Action::DeleteProfile(profile)) => {
                self.chooser = Some(super::chooser::Chooser::confirm_delete_profile(profile));
            }
            Some(Action::ConfirmDeleteProfile(profile)) => {
                // Profile 0 is the game folder itself: it has no Delete.
                if profile != 0 {
                    let dir = self
                        .home
                        .join("profiles")
                        .join(format!("profile-{profile}"));
                    if let Err(e) = std::fs::remove_dir_all(&dir)
                        && e.kind() != std::io::ErrorKind::NotFound
                    {
                        self.catalog.status =
                            format!("Profile {} was not deleted: {e}", profile + 1);
                    }
                    if self.catalog.config.profile == profile {
                        self.catalog.config.profile = 0;
                        self.catalog.config.apply_launcher_language(&self.home);
                        self.audio = None;
                        self.catalog.config.save(&self.home)?;
                        self.catalog.refresh(&self.home);
                        self.configure_screen();
                    }
                }
                self.open_chooser(chooser::Kind::Profile);
            }
            Some(Action::Dismiss) => {
                self.targets.clear();
                self.setup_destination_open = false;
                self.exit_confirmation = false;
                self.chooser = None;
            }
            Some(Action::Logs) => {
                self.catalog.status = crate::ha_launcher::diagnostics::summary(&self.home);
                if let Ok(error) = std::fs::read_to_string(self.home.join("android-error.txt")) {
                    self.catalog.status = format!(
                        "Last handled error: {}. {}",
                        crate::ha_launcher::diagnostics::redact(&error),
                        self.catalog.status
                    );
                }
                self.diagnostics_modal_open = true;
            }
            Some(Action::CloseDiagnosticsSummary) => {
                self.diagnostics_modal_open = false;
            }
            Some(Action::OpenReportsFolder) => {
                self.diagnostics_modal_open = false;
                self.catalog.status = if crate::ha_launcher::platform::open_documents("reports") {
                    "Opened Reports folder in system Files.".into()
                } else {
                    "Reports are saved in Kyorin's diagnostics.".into()
                };
            }
            Some(Action::ToggleOpenDirectly) => {
                self.catalog.config.open_directly = !self.catalog.config.open_directly;
                // A first start that chose its destination and never finished the game's setup (`Chosen`)
                // still opened the game at every start: the switch is the player's choice now.
                if self.catalog.config.onboarding
                    == crate::ha_launcher::catalog::OnboardingState::Chosen
                {
                    self.catalog.config.onboarding =
                        crate::ha_launcher::catalog::OnboardingState::Complete;
                }
                self.catalog.config.save(&self.home)?;
                self.catalog.status = if self.catalog.config.open_directly {
                    format!(
                        "Kyorin now opens directly in profile {}. Press Launcher in the K menu or the pause menu to come back.",
                        self.catalog.config.profile + 1
                    )
                } else {
                    "Kyorin opens in the launcher.".into()
                };
            }
            Some(Action::ToggleLauncherSounds) => {
                self.catalog.config.launch_sound_enabled =
                    !self.catalog.config.launch_sound_enabled;
                if self.catalog.config.launch_sound_enabled {
                    self.play_launch_sound();
                } else {
                    self.quiet_launcher();
                }
                self.catalog.config.save(&self.home)?;
            }
            Some(Action::ToggleLauncherHaptics) => {
                self.catalog.config.launcher_haptics = !self.catalog.config.launcher_haptics;
                if self.catalog.config.launcher_haptics {
                    crate::android::ui_pulse(false);
                }
                self.catalog.config.save(&self.home)?;
            }
            Some(Action::ToggleLauncherAnimations) => {
                self.catalog.config.disable_launcher_animations =
                    !self.catalog.config.disable_launcher_animations;
                crate::ha_launcher::client::ui_theme::motion::set_launcher_animations_disabled(
                    self.catalog.config.disable_launcher_animations,
                );
                self.catalog.config.save(&self.home)?;
                self.catalog.status = if self.catalog.config.disable_launcher_animations {
                    "Launcher animations disabled (instant page & modal transitions)."
                } else {
                    "Launcher animations enabled."
                }
                .into();
            }
            Some(Action::ToggleGameAnimations) => {
                let next = !self.catalog.config.disable_game_animations;
                self.catalog.config.disable_game_animations = next;
                crate::ha_launcher::client::ui_theme::motion::set_game_animations_disabled(next);
                self.catalog.config.save(&self.home)?;
                self.catalog.config.apply_experimental_to_game(&self.home);
                self.modify_touch_settings(|t| t.disable_game_animations = next);
                self.catalog.status = if next {
                    "In-game animations disabled (static textures, instant FOV/menus, no view bobbing)."
                } else {
                    "In-game animations enabled."
                }
                .into();
            }
            Some(Action::ExportDiagnostics) if self.diagnostic_export.is_none() => {
                let home = self.home.clone();
                let (sender, receiver) = mpsc::channel();
                self.diagnostic_export = Some(receiver);
                self.catalog.status = if is_ru() {
                    "Создаём ZIP на устройстве…"
                } else {
                    "Preparing ZIP on this device…"
                }
                .into();
                std::thread::spawn(move || {
                    let result = crate::ha_launcher::diagnostics::export(&home).map(|p| {
                        p.file_name()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .into_owned()
                    });
                    let _ = sender.send(result);
                });
            }
            Some(Action::ExportDiagnostics) => {}
            Some(Action::BenchmarkDetails) => {
                use crate::benchmark::mobile;
                let enabled = !mobile::detail_enabled();
                let saved = mobile::set_detail_enabled(enabled).is_ok();
                self.catalog.status = match (is_ru(), saved, enabled) {
                    (true, false, _) => "Настройка теста не сохранена.",
                    (false, false, _) => "Couldn't save the benchmark setting.",
                    (true, true, true) => "Следующий тест будет подробным.",
                    (false, true, true) => "The next test will include scene details.",
                    (true, true, false) => "Обычный тест.",
                    (false, true, false) => "Standard benchmark.",
                }
                .into();
            }
            Some(Action::DiagnosticDetails) => {
                self.diagnostic_details = !self.diagnostic_details;
            }
            Some(Action::RecordPerformance) => {
                self.catalog.config.record_performance = !self.catalog.config.record_performance;
                if !self.catalog.config.record_performance {
                    crate::ha_launcher::performance::stop();
                }
                self.catalog.config.save(&self.home)?;
                self.catalog.status = match (is_ru(), self.catalog.config.record_performance) {
                    (true, true) => "После запуска: Диагностика → Стоп и ZIP.",
                    (false, true) => "After Play, open Diagnostics to stop and save.",
                    (true, false) => "Автозапись выключена. Проверьте также GPU.",
                    (false, false) => "Auto-record off. Check GPU profiling too.",
                }
                .into();
            }
            Some(Action::ExportPerformance) => {
                self.catalog.status = match crate::ha_launcher::performance::export(&self.home) {
                    Ok(()) => "Reports opened in Files. Copy or share a report from there.".into(),
                    Err(e) => e,
                };
            }
            Some(Action::SelectThemePreset(preset)) => {
                self.catalog.config.theme.apply_preset(preset);
                crate::ha_launcher::client::ui_theme::set_active_theme(
                    self.catalog.config.theme.resolve(),
                );
                self.anim.trigger_theme_pulse();
                self.catalog.config.save(&self.home)?;
                self.catalog.status = format!("Applied '{}' theme.", preset.label());
            }
            Some(Action::SetThemeAppearance(appearance)) => {
                self.catalog.config.theme.appearance = appearance;
                if self.catalog.config.theme.preset
                    == crate::ha_launcher::client::ui_theme::ThemePreset::DaylightFrost
                    && appearance == crate::ha_launcher::client::ui_theme::ThemeAppearance::Dark
                {
                    self.catalog.config.theme.preset =
                        crate::ha_launcher::client::ui_theme::ThemePreset::KyorinSlate;
                }
                crate::ha_launcher::client::ui_theme::set_active_theme(
                    self.catalog.config.theme.resolve(),
                );
                self.anim.trigger_theme_pulse();
                self.catalog.config.save(&self.home)?;
                self.catalog.status = format!("Switched to {}.", appearance.label());
            }
            Some(Action::SetThemeBackgroundMode(mode)) => {
                self.catalog.config.theme.background_mode = mode;
                crate::ha_launcher::client::ui_theme::set_active_theme(
                    self.catalog.config.theme.resolve(),
                );
                self.anim.trigger_theme_pulse();
                self.catalog.config.save(&self.home)?;
                self.catalog.status = format!("Background style set to {}.", mode.label());
            }
            Some(Action::SetGradientDirection(dir)) => {
                self.catalog.config.theme.gradient_direction = dir;
                self.catalog.config.theme.background_mode =
                    crate::ha_launcher::client::ui_theme::BackgroundMode::Gradient;
                crate::ha_launcher::client::ui_theme::set_active_theme(
                    self.catalog.config.theme.resolve(),
                );
                self.anim.trigger_theme_pulse();
                self.catalog.config.save(&self.home)?;
                self.catalog.status = format!("Gradient direction set to {}.", dir.label());
            }
            Some(Action::ToggleGradientThreeStops) => {
                self.catalog.config.theme.use_three_stops =
                    !self.catalog.config.theme.use_three_stops;
                self.catalog.config.theme.background_mode =
                    crate::ha_launcher::client::ui_theme::BackgroundMode::Gradient;
                crate::ha_launcher::client::ui_theme::set_active_theme(
                    self.catalog.config.theme.resolve(),
                );
                self.anim.trigger_theme_pulse();
                self.catalog.config.save(&self.home)?;
            }
            Some(Action::StepGradientMidPos(dir)) => {
                let cur = self.catalog.config.theme.gradient_mid_pos;
                let next = if dir >= 0 {
                    if cur < 0.35 {
                        0.50
                    } else if cur < 0.65 {
                        0.75
                    } else {
                        0.25
                    }
                } else if cur > 0.65 {
                    0.50
                } else {
                    0.25
                };
                self.catalog.config.theme.gradient_mid_pos = next;
                self.catalog.config.theme.background_mode =
                    crate::ha_launcher::client::ui_theme::BackgroundMode::Gradient;
                crate::ha_launcher::client::ui_theme::set_active_theme(
                    self.catalog.config.theme.resolve(),
                );
                self.anim.trigger_theme_pulse();
                self.catalog.config.save(&self.home)?;
            }
            Some(Action::SelectAccentSwatch(rgb)) => {
                self.catalog.config.theme.custom_accent_hex =
                    crate::ha_launcher::client::ui_theme::format_hex_color(rgb);
                self.catalog.config.theme.preset =
                    crate::ha_launcher::client::ui_theme::ThemePreset::Custom;
                crate::ha_launcher::client::ui_theme::set_active_theme(
                    self.catalog.config.theme.resolve(),
                );
                self.anim.trigger_theme_pulse();
                self.catalog.config.save(&self.home)?;
            }
            Some(Action::SelectBgSwatch(rgb)) => {
                self.catalog.config.theme.custom_bg_hex =
                    crate::ha_launcher::client::ui_theme::format_hex_color(rgb);
                self.catalog.config.theme.preset =
                    crate::ha_launcher::client::ui_theme::ThemePreset::Custom;
                self.catalog.config.theme.background_mode =
                    crate::ha_launcher::client::ui_theme::BackgroundMode::Solid;
                crate::ha_launcher::client::ui_theme::set_active_theme(
                    self.catalog.config.theme.resolve(),
                );
                self.anim.trigger_theme_pulse();
                self.catalog.config.save(&self.home)?;
            }
            Some(Action::SelectGradStartSwatch(rgb)) => {
                self.catalog.config.theme.gradient_start_hex =
                    crate::ha_launcher::client::ui_theme::format_hex_color(rgb);
                self.catalog.config.theme.preset =
                    crate::ha_launcher::client::ui_theme::ThemePreset::Custom;
                self.catalog.config.theme.background_mode =
                    crate::ha_launcher::client::ui_theme::BackgroundMode::Gradient;
                crate::ha_launcher::client::ui_theme::set_active_theme(
                    self.catalog.config.theme.resolve(),
                );
                self.anim.trigger_theme_pulse();
                self.catalog.config.save(&self.home)?;
            }
            Some(Action::SelectGradEndSwatch(rgb)) => {
                self.catalog.config.theme.gradient_end_hex =
                    crate::ha_launcher::client::ui_theme::format_hex_color(rgb);
                self.catalog.config.theme.preset =
                    crate::ha_launcher::client::ui_theme::ThemePreset::Custom;
                self.catalog.config.theme.background_mode =
                    crate::ha_launcher::client::ui_theme::BackgroundMode::Gradient;
                crate::ha_launcher::client::ui_theme::set_active_theme(
                    self.catalog.config.theme.resolve(),
                );
                self.anim.trigger_theme_pulse();
                self.catalog.config.save(&self.home)?;
            }
            Some(Action::ResetTheme) => {
                self.catalog.config.theme =
                    crate::ha_launcher::client::ui_theme::LauncherThemeConfig::default();
                crate::ha_launcher::client::ui_theme::set_active_theme(
                    self.catalog.config.theme.resolve(),
                );
                self.anim.trigger_theme_pulse();
                self.catalog.config.save(&self.home)?;
                self.catalog.status = "Kyorin Slate restored.".into();
            }
            Some(Action::Backups) => self.open_chooser(chooser::Kind::Backups),
            Some(Action::SetInstalledSubTab(tab)) => {
                if self.catalog.page != Page::Installed {
                    self.catalog.page = Page::Installed;
                    self.catalog.offset = 0;
                    self.error = None;
                    self.catalog.browse(&self.home);
                }
                self.catalog.installed_sub_tab = tab;
                self.catalog.editing = None;
                crate::ha_launcher::platform::hide();
                self.catalog.scroll = 0.0;
                if tab == crate::ha_launcher::catalog::InstalledSubTab::FileManager {
                    self.catalog.refresh_fm(&self.home);
                }
                self.anim.trigger_page_transition();
            }
            Some(Action::SetInstalledFilter(filter)) => {
                self.catalog.installed_filter = filter;
                self.catalog.scroll = 0.0;
            }
            Some(Action::CycleInstalledSort) => {
                self.catalog.installed_sort = self.catalog.installed_sort.next();
                self.catalog.sort_local_items();
                self.catalog.scroll = 0.0;
            }
            Some(Action::ExportLocal(idx)) => {
                if let Some(item) = self.catalog.local.get(idx).cloned() {
                    let game_home = self.catalog.config.game_home(&self.home);
                    let direct = game_home.join(&item.file);
                    let path = if direct.exists() {
                        direct
                    } else {
                        game_home.join(item.kind.folder()).join(&item.file)
                    };
                    self.catalog.status = match crate::ha_launcher::documents::export_file(
                        &self.home,
                        self.catalog.config.profile,
                        &path,
                    ) {
                        Ok(msg) => msg,
                        Err(e) => e,
                    };
                }
            }
            Some(Action::FmNavigateRoot(rel)) => {
                self.catalog.fm_navigate(&self.home, (*rel).to_owned());
            }
            Some(Action::FmBreadcrumb(depth)) => {
                if depth == 0 {
                    self.catalog.fm_navigate(&self.home, String::new());
                } else {
                    let target = self
                        .catalog
                        .fm_current_dir
                        .split('/')
                        .filter(|s| !s.is_empty())
                        .take(depth)
                        .collect::<Vec<_>>()
                        .join("/");
                    self.catalog.fm_navigate(&self.home, target);
                }
            }
            Some(Action::FmBack) => {
                let _ = self.catalog.fm_back(&self.home);
            }
            Some(Action::FmForward) => {
                let _ = self.catalog.fm_forward(&self.home);
            }
            Some(Action::FmUp) => {
                self.catalog.fm_up(&self.home);
            }
            Some(Action::FmOpenEntry(idx)) => {
                if let Some(entry) = self.catalog.fm_entries.get(idx).cloned() {
                    if entry.is_dir {
                        self.catalog.fm_navigate(&self.home, entry.rel_path);
                    } else {
                        let game_home = self.catalog.config.game_home(&self.home);
                        match crate::ha_launcher::document_store::fm_details(
                            &self.home,
                            &game_home,
                            &entry.rel_path,
                        ) {
                            Ok(details) => {
                                self.catalog.fm_modal =
                                    Some(crate::ha_launcher::catalog::FmModal::Details(details));
                            }
                            Err(e) => self.catalog.status = e,
                        }
                    }
                }
            }
            Some(Action::FmToggleSelect(idx)) => {
                if let Some(entry) = self.catalog.fm_entries.get(idx) {
                    let rel = entry.rel_path.clone();
                    if !self.catalog.fm_selected.remove(&rel) {
                        self.catalog.fm_selected.insert(rel);
                    }
                }
            }
            Some(Action::FmSelectAll) => {
                for entry in &self.catalog.fm_entries {
                    self.catalog.fm_selected.insert(entry.rel_path.clone());
                }
            }
            Some(Action::FmClearSelection) => {
                self.catalog.fm_selected.clear();
            }
            Some(Action::FmCopy) => {
                self.catalog.fm_copy_or_cut(&self.home, false);
            }
            Some(Action::FmCut) => {
                self.catalog.fm_copy_or_cut(&self.home, true);
            }
            Some(Action::FmPaste) => {
                self.catalog.fm_paste_here(&self.home);
            }
            Some(Action::FmImportHere) => {
                let game_home = self.catalog.config.game_home(&self.home);
                match crate::ha_launcher::document_store::resolve_fm_path(
                    &self.home,
                    &game_home,
                    &self.catalog.fm_current_dir,
                ) {
                    Ok(target_dir) => {
                        if let Err(e) = crate::ha_launcher::documents::begin_into_dir(target_dir) {
                            self.catalog.status = e;
                        }
                    }
                    Err(e) => self.catalog.status = e,
                }
            }
            Some(Action::FmOpenNewFolder) => {
                self.catalog.fm_input_text = "New Folder".into();
                self.catalog.fm_modal = Some(crate::ha_launcher::catalog::FmModal::NewFolder);
                self.catalog.editing = Some("fm_new_folder");
                crate::ha_launcher::platform::show(&self.catalog.fm_input_text);
            }
            Some(Action::FmSubmitNewFolder) => {
                self.catalog.fm_submit_new_folder(&self.home);
            }
            Some(Action::FmOpenRename(idx)) => {
                if let Some(entry) = self.catalog.fm_entries.get(idx).cloned() {
                    if crate::ha_launcher::document_store::is_protected_root_folder(&entry.rel_path)
                    {
                        self.catalog.status =
                            "Built-in profile root folders cannot be renamed.".into();
                    } else {
                        self.catalog.fm_input_text = entry.name;
                        self.catalog.fm_modal =
                            Some(crate::ha_launcher::catalog::FmModal::Rename {
                                target_rel: entry.rel_path,
                            });
                        self.catalog.editing = Some("fm_rename");
                        crate::ha_launcher::platform::show(&self.catalog.fm_input_text);
                    }
                }
            }
            Some(Action::FmOpenRenameSelected) => {
                if let Some(rel) = self.catalog.fm_selected.iter().next().cloned() {
                    if crate::ha_launcher::document_store::is_protected_root_folder(&rel) {
                        self.catalog.status =
                            "Built-in profile root folders cannot be renamed.".into();
                    } else {
                        let cur_name = rel.rsplit_once('/').map_or(rel.as_str(), |(_, n)| n);
                        self.catalog.fm_input_text = cur_name.to_owned();
                        self.catalog.fm_modal =
                            Some(crate::ha_launcher::catalog::FmModal::Rename { target_rel: rel });
                        self.catalog.editing = Some("fm_rename");
                        crate::ha_launcher::platform::show(&self.catalog.fm_input_text);
                    }
                } else {
                    self.catalog.status = "Select a single file or folder to rename.".into();
                }
            }
            Some(Action::FmSubmitRename) => {
                self.catalog.fm_submit_rename(&self.home);
            }
            Some(Action::FmRequestDeleteSingle(idx)) => {
                if let Some(entry) = self.catalog.fm_entries.get(idx).cloned() {
                    if crate::ha_launcher::document_store::is_protected_root_folder(&entry.rel_path)
                    {
                        self.catalog.status =
                            "Built-in profile root folders cannot be deleted.".into();
                    } else {
                        self.catalog.fm_modal =
                            Some(crate::ha_launcher::catalog::FmModal::ConfirmDelete {
                                paths: vec![entry.rel_path],
                            });
                    }
                }
            }
            Some(Action::FmRequestDeleteSelected) => {
                if self.catalog.fm_selected.is_empty() {
                    self.catalog.status = "Select one or more items to delete.".into();
                } else {
                    let paths: Vec<String> = self
                        .catalog
                        .fm_selected
                        .iter()
                        .filter(|p| {
                            !crate::ha_launcher::document_store::is_protected_root_folder(p)
                        })
                        .cloned()
                        .collect();
                    if paths.is_empty() {
                        self.catalog.status =
                            "Built-in profile root folders cannot be deleted.".into();
                    } else {
                        self.catalog.fm_modal =
                            Some(crate::ha_launcher::catalog::FmModal::ConfirmDelete { paths });
                    }
                }
            }
            Some(Action::FmConfirmDelete) => {
                self.catalog.fm_confirm_delete(&self.home);
            }
            Some(Action::FmOpenDetails(idx)) => {
                if let Some(entry) = self.catalog.fm_entries.get(idx).cloned() {
                    let game_home = self.catalog.config.game_home(&self.home);
                    match crate::ha_launcher::document_store::fm_details(
                        &self.home,
                        &game_home,
                        &entry.rel_path,
                    ) {
                        Ok(details) => {
                            self.catalog.fm_modal =
                                Some(crate::ha_launcher::catalog::FmModal::Details(details));
                        }
                        Err(e) => self.catalog.status = e,
                    }
                }
            }
            Some(Action::FmExportSingle(idx)) => {
                if let Some(entry) = self.catalog.fm_entries.get(idx).cloned() {
                    let game_home = self.catalog.config.game_home(&self.home);
                    match crate::ha_launcher::document_store::resolve_fm_path(
                        &self.home,
                        &game_home,
                        &entry.rel_path,
                    ) {
                        Ok(path) => {
                            self.catalog.status = match crate::ha_launcher::documents::export_file(
                                &self.home,
                                self.catalog.config.profile,
                                &path,
                            ) {
                                Ok(msg) => msg,
                                Err(e) => e,
                            };
                        }
                        Err(e) => self.catalog.status = e,
                    }
                }
            }
            Some(Action::FmExportSelected) => {
                if let Some(rel) = self.catalog.fm_selected.iter().next().cloned() {
                    let game_home = self.catalog.config.game_home(&self.home);
                    match crate::ha_launcher::document_store::resolve_fm_path(
                        &self.home, &game_home, &rel,
                    ) {
                        Ok(path) => {
                            self.catalog.status = match crate::ha_launcher::documents::export_file(
                                &self.home,
                                self.catalog.config.profile,
                                &path,
                            ) {
                                Ok(msg) => msg,
                                Err(e) => e,
                            };
                        }
                        Err(e) => self.catalog.status = e,
                    }
                } else {
                    self.catalog.status = "Select a file to export.".into();
                }
            }
            Some(Action::FmCloseModal) => {
                self.catalog.fm_modal = None;
                self.catalog.editing = None;
                crate::ha_launcher::platform::hide();
            }
            Some(Action::DisableCrashedShader) => {
                let game_home = self.catalog.config.game_home(&self.home);
                let Some(crash) = &self.shader_crash else {
                    return Ok(());
                };
                match crash.disable(&game_home) {
                    Ok(()) => {
                        let name = crash.pack.clone();
                        self.shader_crash = None;
                        self.catalog.status =
                            format!("Disabled '{name}'. Safe Launch ready — press Play.");
                    }
                    Err(e) => {
                        self.catalog.status = format!("Could not disable shader: {e}");
                    }
                }
            }
            Some(Action::BackupWorldChooser) => {
                self.chooser = None;
                let game_home = self.catalog.config.game_home(&self.home);
                let worlds = crate::ha_launcher::kyorin_tools::list_worlds(&game_home);
                if worlds.is_empty() {
                    self.catalog.status = "No saved worlds found in this profile yet.".into();
                } else {
                    self.open_chooser(chooser::Kind::WorldBackup);
                }
            }
            Some(Action::ExportWorld(idx)) if self.backup_export.is_none() => {
                self.chooser = None;
                if let Some(world) = self.worlds_cache.get(idx).cloned() {
                    let private_home = crate::ha_launcher::client::logging::private_home();
                    let game_home = self.catalog.config.game_home(&self.home);
                    let folder = world.folder;
                    let (tx, rx) = mpsc::channel();
                    self.backup_export = Some(rx);
                    self.catalog.status = format!("Packing world '{folder}' into local ZIP…");
                    std::thread::spawn(move || {
                        let res = crate::ha_launcher::kyorin_tools::export_world_zip(
                            &private_home,
                            &game_home,
                            &folder,
                        )
                        .map(|name| (name, format!("world '{folder}'")));
                        let _ = tx.send(res);
                    });
                }
            }
            Some(Action::ExportWorld(_)) => {}
            Some(Action::ImportWorldZip) => {
                self.chooser = None;
                let game_home = self.catalog.config.game_home(&self.home);
                if let Err(e) =
                    crate::ha_launcher::documents::begin_world_zip(self.home.clone(), game_home)
                {
                    self.catalog.status = e;
                }
            }
            Some(Action::BackupConfigZip) if self.backup_export.is_none() => {
                self.chooser = None;
                let launcher_home = self.home.clone();
                let private_home = crate::ha_launcher::client::logging::private_home();
                let game_home = self.catalog.config.game_home(&self.home);
                let (tx, rx) = mpsc::channel();
                self.backup_export = Some(rx);
                self.catalog.status = "Packing Kyorin settings & layouts into local ZIP…".into();
                std::thread::spawn(move || {
                    let res = crate::ha_launcher::kyorin_tools::export_config_zip(
                        &private_home,
                        &launcher_home,
                        &game_home,
                    )
                    .map(|name| (name, "Kyorin settings & layouts".into()));
                    let _ = tx.send(res);
                });
            }
            Some(Action::BackupConfigZip) => {}
            Some(Action::RestoreConfigZip) => {
                self.chooser = None;
                let game_home = self.catalog.config.game_home(&self.home);
                if let Err(e) = crate::ha_launcher::documents::begin_config_zip(
                    self.home.clone(),
                    game_home,
                    self.catalog.config.profile,
                ) {
                    self.catalog.status = e;
                }
            }
            Some(Action::DownloadKyorinUpdate) if self.update_download.is_none() => {
                if let Some(release) = self.available_update.clone() {
                    let private_home = crate::ha_launcher::client::logging::private_home();
                    let ver = release.version.clone();
                    let (tx, rx) = mpsc::channel();
                    self.update_download = Some(rx);
                    self.catalog.status = format!("Downloading Kyorin {ver} APK…");
                    std::thread::spawn(move || {
                        let _ = tx.send(crate::ha_launcher::kyorin_tools::download_update(
                            &private_home,
                            &release,
                        ));
                    });
                }
            }
            Some(Action::DownloadKyorinUpdate) => {}
            None => {}
        }
        self.cached_settings = None;
        self.dirty = true;
        Ok(())
    }

    fn toggle_bundled_mod(&mut self, id: &'static str) -> Result<()> {
        let game = self.catalog.config.game_home(&self.home);
        let mut list = crate::ha_launcher::client::mod_list::ModList::load(&game);
        let enabled = list.enabled.contains(id) && !list.disabled.contains(id);
        if enabled {
            list.enabled.remove(id);
            list.disabled.insert(id.into());
        } else {
            list.disabled.remove(id);
            list.enabled.insert(id.into());
        }
        std::fs::create_dir_all(&game)?;
        std::fs::write(
            game.join(crate::ha_launcher::client::mod_list::FILE),
            list.serialize(),
        )?;
        self.catalog.refresh(&self.home);
        self.catalog.status = format!(
            "Bundled {id} {}. Applies on Play; settings are in Options > Mods.",
            if enabled {
                "disabled"
            } else {
                "installed & enabled"
            }
        );
        Ok(())
    }

    fn modify_game_settings(
        &mut self,
        f: impl FnOnce(&mut crate::ha_launcher::client::settings::Settings),
    ) {
        self.catalog.config.update_game_settings(&self.home, f);
    }

    fn modify_touch_settings(
        &mut self,
        f: impl FnOnce(&mut crate::ha_launcher::client::touch::Settings),
    ) {
        let game_home = self.catalog.config.game_home(&self.home);
        let _ = std::fs::create_dir_all(&game_home);
        let mut t = crate::ha_launcher::client::touch::Settings::load_from(
            &game_home.join("sunrise-touch.json"),
        );
        let previous = (t.ui_vibrate, t.vibrate);
        f(&mut t);
        let saved = if !t.is_default_preset() {
            t.save_replace_preset(&game_home)
        } else {
            t.save_to(&game_home.join("sunrise-touch.json"))
        };
        if let Err(error) = saved {
            log::warn!("Could not save touch settings: {error}");
        } else if !previous.0 && t.ui_vibrate {
            crate::android::ui_pulse(false);
        } else if !previous.1 && t.vibrate {
            crate::android::vibrate(28);
        }
    }

    fn apply_slider_fraction(&mut self, action: Action, frac: f32) {
        let t = frac.clamp(0.0, 1.0);
        match action {
            Action::RenderScaleDelta(_) => {
                self.modify_game_settings(|s| {
                    s.sunrise.resolution_scale = 25 + (t * 35.0).round() as u32 * 5
                });
            }
            Action::DisplayMarginDelta(option, _) => {
                self.modify_game_settings(|s| {
                    option.set(s, (t * option.max() as f32).round() as i32)
                });
            }
            Action::RenderDistDelta(_) => {
                let rd = (2.0 + t * 30.0).round() as i32;
                self.modify_game_settings(|s| s.render_distance = rd.clamp(2, 32));
            }
            Action::SimDistDelta(_) => {
                let sd = (5.0 + t * 27.0).round() as i32;
                self.modify_game_settings(|s| s.simulation_distance = sd.clamp(5, 32));
            }
            Action::FovDelta(_) => {
                let fov = (30.0 + t * 80.0).round();
                self.modify_game_settings(|s| s.fov = fov.clamp(30.0, 110.0));
            }
            Action::TouchSensDelta(_) => {
                let v = ((0.10 + t * 2.90) * 100.0).round() / 100.0;
                self.modify_touch_settings(|ts| ts.sensitivity = v.clamp(0.10, 3.0));
            }
            Action::MouseSensDelta(_) => {
                let v = ((0.05 + t * 0.95) * 100.0).round() / 100.0;
                self.modify_game_settings(|s| s.sensitivity = f64::from(v.clamp(0.05, 1.0)));
            }
            Action::ButtonScaleDelta(_) => {
                let v = ((0.60 + t * 1.00) * 100.0).round() / 100.0;
                self.modify_touch_settings(|ts| ts.button_scale = v.clamp(0.60, 1.60));
            }
            Action::PointerSizeDelta(_) => {
                let v = ((0.50 + t * 1.50) * 100.0).round() / 100.0;
                self.modify_touch_settings(|ts| {
                    ts.virtual_mouse_pointer_scale = v.clamp(0.50, 2.0)
                });
            }
            Action::GyroSensDelta(_) => {
                let v = ((0.10 + t * 2.90) * 100.0).round() / 100.0;
                self.modify_touch_settings(|ts| ts.gyro_sensitivity = v.clamp(0.10, 3.0));
            }
            _ => {}
        }
    }

    pub(super) fn ui_density(&self) -> f32 {
        let (Some(r), Some(gui)) = (&self.renderer, &self.gui) else {
            return 1.0;
        };
        let mut batch = HudBatch::scratch([r.config.width, r.config.height]);
        Ui::mobile(&gui.atlas, &mut batch, (0.0, 0.0)).density
    }

    pub(super) fn touch_event(&mut self, events: &ActiveEventLoop, t: Touch) -> Result<()> {
        // A dialog can open between touch events, before the next redraw.
        let covered = self.dialog_open()
            || self.catalog.downloading.is_some()
            || self.control_editor.is_some()
            || crate::ha_launcher::documents::busy();
        if covered {
            clear_slider_input();
        }
        if !covered
            && self.catalog.page == Page::Skins
            && self.wardrobe.gesture(&t, self.ui_density())
        {
            if let Some(window) = &self.window {
                window.request_redraw();
            }
            return Ok(());
        }
        // The skin preview and HUD editor own their multi-touch gestures.
        // Ordinary buttons and sliders belong to the finger that pressed them.
        if self.control_editor.is_none() {
            match (self.primary_touch, t.phase) {
                (None, TouchPhase::Started) => self.primary_touch = Some(t.id),
                (Some(id), TouchPhase::Started) if id == t.id => {}
                (Some(id), TouchPhase::Ended | TouchPhase::Cancelled) if id == t.id => {
                    self.primary_touch = None;
                }
                (Some(id), TouchPhase::Moved) if id == t.id => {}
                _ => return Ok(()),
            }
        }
        self.focus = None;
        self.pending_focus = None;
        if let Some(window) = &self.window {
            window.request_redraw();
        }
        self.cursor = (t.location.x, t.location.y);

        // Route all touches in the MCPE + GoyControl Editor through touch_hud_editor
        // and persist changes directly to the active profile's game_home.
        if self.control_editor.is_some() {
            let (rw, rh) = self.renderer.as_ref().map_or((1920, 1080), |r| {
                (r.config.width.max(1), r.config.height.max(1))
            });
            let game_home = self.catalog.config.game_home(&self.home);
            let prev_cwd = std::env::current_dir().ok();
            let _ = std::env::set_current_dir(&game_home);
            if let (Some(tc), Some(gui)) = (&mut self.control_editor, &self.gui) {
                tc.viewport(rw, rh);
                let mut b = HudBatch::scratch([rw, rh]);
                let norm = [
                    (t.location.x as f32 / rw as f32).clamp(0.0, 1.0),
                    (t.location.y as f32 / rh as f32).clamp(0.0, 1.0),
                ];
                let ended = matches!(t.phase, TouchPhase::Ended | TouchPhase::Cancelled);
                let closed = crate::ha_launcher::client::touch_ui::touch_hud_editor(
                    tc,
                    &mut b,
                    &gui.atlas,
                    t.id,
                    norm,
                    t.phase == TouchPhase::Started,
                    ended,
                );
                if let Some(ed) = &mut tc.editor
                    && std::mem::take(&mut ed.keyboard_request)
                {
                    let text = if ed.editing_save_desc {
                        ed.save_desc_input.clone()
                    } else {
                        ed.save_name_input.clone()
                    };
                    crate::ha_launcher::platform::show(&text);
                }
                if ended || closed {
                    let _ = tc.settings.save_to(&game_home.join("sunrise-touch.json"));
                }
                if closed || tc.editor.is_none() {
                    self.catalog.status = format!(
                        "Saved {} preset '{}' (controls/{}/{}.json).",
                        tc.settings.control_style.label(),
                        tc.settings.preset_name,
                        tc.settings.control_style.storage_subdir(),
                        tc.settings.preset_id
                    );
                    self.control_editor = None;
                }
            }
            if let Some(prev) = prev_cwd {
                let _ = std::env::set_current_dir(prev);
            }
            return Ok(());
        }

        let density = self.ui_density();
        let px = t.location.x as f32 / density;
        let py = t.location.y as f32 / density;
        match t.phase {
            TouchPhase::Started => {
                let hit_slider = SLIDER_TRACK_TARGETS.with(|list| {
                    list.borrow()
                        .iter()
                        .rev()
                        .find(|([x, y, w, h], _, _, _)| {
                            (*x..*x + *w).contains(&px) && (*y..*y + *h).contains(&py)
                        })
                        .map(|(_, action, bar_x, bar_w)| (*action, *bar_x, *bar_w))
                });
                if let Some((action, bar_x, bar_w)) = hit_slider {
                    ACTIVE_SLIDER_DRAG.with(|c| c.set(Some((action, bar_x, bar_w))));
                    self.drag = None;
                    let frac = ((px - bar_x) / bar_w.max(1.0)).clamp(0.0, 1.0);
                    self.apply_slider_fraction(action, frac);
                } else {
                    ACTIVE_SLIDER_DRAG.with(|c| c.set(None));
                    self.drag = Some(super::gesture::Drag::new(t.location.x, t.location.y));
                }
            }
            TouchPhase::Moved => {
                if let Some((action, bar_x, bar_w)) = ACTIVE_SLIDER_DRAG.with(|c| c.get()) {
                    let frac = ((px - bar_x) / bar_w.max(1.0)).clamp(0.0, 1.0);
                    self.apply_slider_fraction(action, frac);
                } else {
                    let density_f64 = density as f64;
                    if let Some(drag) = &mut self.drag {
                        let delta = drag.update(t.location.x, t.location.y, density_f64);
                        if drag.moved {
                            if let Some(chooser) = &mut self.chooser {
                                chooser.scroll = (chooser.scroll + delta).max(0.0);
                            } else if let Some(modal) = &mut self.catalog.project_modal {
                                modal.scroll = (modal.scroll + delta).max(0.0);
                            } else if self.list_view.is_some_and(|view| {
                                (view[0] as f64..view[1] as f64)
                                    .contains(&(drag.origin_y() / density_f64))
                            }) {
                                self.catalog.scroll = (self.catalog.scroll + delta).max(0.0);
                            }
                        }
                    }
                }
            }
            TouchPhase::Ended => {
                if ACTIVE_SLIDER_DRAG.with(|c| c.take()).is_some() {
                    self.drag = None;
                } else if self.drag.take().is_some_and(|mut drag| {
                    // Android may coalesce the last move into the release.
                    drag.update(t.location.x, t.location.y, density as f64);
                    !drag.moved
                }) {
                    self.activate(events)?;
                }
            }
            TouchPhase::Cancelled => {
                ACTIVE_SLIDER_DRAG.with(|c| c.set(None));
                self.drag = None;
            }
        }
        Ok(())
    }
    pub(super) fn type_key(&mut self, key: KeyEvent) {
        if key.physical_key == PhysicalKey::Code(KeyCode::Escape)
            || key.logical_key
                == winit::keyboard::Key::Named(winit::keyboard::NamedKey::BrowserBack)
        {
            if !key.repeat {
                self.request_back();
            }
            return;
        }
        let editor_typing = self
            .control_editor
            .as_ref()
            .and_then(|tc| tc.editor.as_ref())
            .is_some_and(|ed| ed.save_dialog_open);
        if self.catalog.editing.is_none() && !editor_typing {
            return;
        }
        let out = match key.physical_key {
            PhysicalKey::Code(KeyCode::Backspace) => Some(Output::Backspace),
            PhysicalKey::Code(KeyCode::Enter) => {
                crate::ha_launcher::platform::hide();
                Some(Output::Enter)
            }
            _ => key.text.map(|s| Output::Text(s.into())),
        };
        if let Some(out) = out {
            self.edit_text(out);
        }
    }
}

fn format_downloads(n: u64) -> String {
    if n >= 1_000_000 {
        format!("{:.1}M", n as f64 / 1_000_000.0)
    } else if n >= 1_000 {
        format!("{:.1}K", n as f64 / 1_000.0)
    } else {
        n.to_string()
    }
}

fn capitalize(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

fn wrap_text_lines(ui: &Ui, face: Face, size: f32, text: &str, max_w: f32) -> Vec<String> {
    let mut lines = Vec::new();
    for raw_line in text.lines() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() {
            if lines.last().is_some_and(|l: &String| !l.is_empty()) {
                lines.push(String::new());
            }
            continue;
        }
        let mut current = String::new();
        for word in trimmed.split_whitespace() {
            let candidate = if current.is_empty() {
                word.to_owned()
            } else {
                format!("{current} {word}")
            };
            if ui.measure(face, size, &candidate) <= max_w || current.is_empty() {
                current = candidate;
            } else {
                lines.push(current);
                current = word.to_owned();
            }
            if lines.len() >= 16 {
                break;
            }
        }
        if !current.is_empty() && lines.len() < 16 {
            lines.push(current);
        }
        if lines.len() >= 16 {
            break;
        }
    }
    if lines.is_empty() {
        lines.push(tr("No additional description available.").into());
    }
    lines
}

#[cfg(test)]
mod modal_input_tests {
    use super::*;

    #[test]
    fn paused_catalog_blocks_account_changes_but_not_dismissal() {
        for action in [Action::Account, Action::MicrosoftAccount, Action::Play] {
            assert!(!action_allowed(Some(action), false, true));
            assert!(action_allowed(Some(action), false, false));
        }
        for action in [
            Action::CloseLogin,
            Action::CloseDiagnosticsSummary,
            Action::CloseProjectModal,
            Action::FmCloseModal,
            Action::PauseCatalogDownload,
            Action::CancelCatalogDownload,
        ] {
            assert!(action_allowed(Some(action), false, true));
            assert!(!action_allowed(Some(action), true, true));
        }
        for busy in [false, true] {
            assert!(action_allowed(Some(Action::Dismiss), true, busy));
            assert!(action_allowed(Some(Action::ConfirmExit), true, busy));
            assert!(!action_allowed(Some(Action::Account), true, busy));
        }
    }

    #[test]
    fn covered_sliders_lose_tracks_and_in_flight_drags() {
        let slider = (Action::TouchSensDelta(1.0), 16.0, 120.0);
        ACTIVE_SLIDER_DRAG.with(|c| c.set(Some(slider)));
        SLIDER_TRACK_TARGETS.with(|c| {
            c.borrow_mut()
                .push(([16.0, 12.0, 120.0, 44.0], slider.0, slider.1, slider.2));
        });
        clear_slider_input();
        assert!(ACTIVE_SLIDER_DRAG.with(|c| c.get()).is_none());
        assert!(SLIDER_TRACK_TARGETS.with(|c| c.borrow().is_empty()));
    }
}
