//! Explicit, scrollable selections. Values never cycle on repeated button taps.
use crate::ha_launcher::launcher_locale::tr;
use super::{
    Launcher,
    pages::{Action, button_rounded},
};
use crate::ha_launcher::catalog::RendererMode;
use crate::ha_launcher::client::android_display::DisplayOption;
use crate::ha_launcher::client::ui_theme::{Face, Ui, color::with_alpha};

pub(super) enum Kind {
    Display(DisplayOption),
    WorkerLimit,
    FileLocations,
    FileActions,
    Renderer,
    RenderScale,
    Profile,
    InputHost,
    UiScale,
    LauncherLanguage,
    ControlProfile,
    WorldBackup,
    Backups,
}
pub(super) struct Chooser {
    title: &'static str,
    help: &'static str,
    device: Option<String>,
    choices: Vec<(String, String, Action, bool)>,
    /// Starling: a Delete at the right of a choice (a profile's), by its index.
    deletes: Vec<Option<Action>>,
    pub scroll: f32,
}
impl Launcher {
    pub(super) fn open_chooser(&mut self, kind: Kind) {
        crate::ha_launcher::platform::hide();
        self.catalog.editing = None;
        let device = if matches!(kind, Kind::Renderer) {
            self.renderer.as_ref().map(|r| {
                format!(
                    "GPU: {} / {} {}",
                    r.info.name, r.info.driver, r.info.driver_info
                )
            })
        } else {
            None
        };
        let c = &self.catalog.config;
        let mut deletes = Vec::new();
        let (title, help, choices) = match kind {
            Kind::LauncherLanguage => {
                let current = c.launcher_language.as_deref();
                (
                    tr("Launcher language"),
                    tr("Game language stays unchanged."),
                    [(None, tr("Match game")), (Some("ru_ru"), "Русский"), (Some("en_us"), "English")]
                        .into_iter()
                        .map(|(code,label)| (label.into(),String::new(),Action::ChooseLauncherLanguage(code),code==current))
                        .collect(),
                )
            }
            Kind::FileLocations => {
                let current = &self.catalog.fm_current_dir;
                let mut choices = vec![(
                    format!("{} {}", tr("Profile"), u64::from(c.profile) + 1),
                    String::new(),
                    Action::FmNavigateRoot(""),
                    current.is_empty(),
                )];
                if !current.is_empty() {
                    choices.push((tr("Parent folder").into(), String::new(), Action::FmUp, false));
                }
                if !self.catalog.fm_back_stack.is_empty() {
                    choices.push((tr("Back").into(), String::new(), Action::FmBack, false));
                }
                if !self.catalog.fm_forward_stack.is_empty() {
                    choices.push((tr("Forward").into(), String::new(), Action::FmForward, false));
                }
                // The current folder already appears on the toolbar.
                let ancestors = current.rsplit_once('/').map_or("", |(path, _)| path);
                for (i, part) in ancestors.split('/').filter(|part| !part.is_empty()).enumerate() {
                    choices.push((format!("/ {part}"), String::new(), Action::FmBreadcrumb(i + 1), false));
                }
                for &(rel, label) in crate::ha_launcher::document_store::FM_ROOT_DIRS {
                    if !rel.is_empty() {
                        choices.push((tr(label).into(), String::new(), Action::FmNavigateRoot(rel), current == rel));
                    }
                }
                (tr("Folders"), tr("Choose a folder for this profile."), choices)
            }
            Kind::FileActions => {
                let count = self.catalog.fm_selected.len();
                let editable = self.catalog.fm_selected.iter().filter(|path| {
                    !crate::ha_launcher::document_store::is_protected_root_folder(path)
                }).count();
                let mut choices = Vec::new();
                let mut add = |name: &str, action| {
                    choices.push((tr(name).to_owned(), String::new(), action, false));
                };
                if count > 0 {
                    add("Copy files", Action::FmCopy);
                    if editable == count {
                        add("Cut", Action::FmCut);
                    }
                    // Android opens just one item in Files, never the whole selection.
                    if count == 1 {
                        add("Export", Action::FmExportSelected);
                        if editable == 1 {
                            add("Rename", Action::FmOpenRenameSelected);
                        }
                    }
                } else {
                    add("Create New Folder", Action::FmOpenNewFolder);
                }
                if let Some((files, _)) = &self.catalog.fm_clipboard
                    && !files.is_empty()
                {
                    add(&format!("{} ({})", tr("Paste"), files.len()), Action::FmPaste);
                }
                if count < self.catalog.fm_entries.len() {
                    add("Select all", Action::FmSelectAll);
                }
                if editable > 0 {
                    add(&format!("{} ({editable})", tr("Delete")), Action::FmRequestDeleteSelected);
                }
                let hint = if count == 0 { "Tick files to see more actions." } else { "Applies to the selected items." };
                (tr("File actions"), tr(hint), choices)
            }
            Kind::Display(option) => {
                let current = option.value(&c.game_settings(&self.home));
                (
                    option.name(),
                    "Saved for the selected game instance.",
                    (0..=option.max())
                        .map(|value| (
                            option.choice_name(value).into(),
                            String::new(),
                            Action::ChooseDisplay(option, value),
                            current == value,
                        ))
                        .collect(),
                )
            }
            Kind::WorkerLimit => (
                "Chunk worker limit",
                "Ceiling for generation and meshing workers, not all app threads. Lower values can reduce CPU contention but slow loading. Applies on next Play.",
                (0..=64u32)
                    .map(|limit| {
                        (
                            if limit == 0 {
                                "No additional limit".into()
                            } else {
                                format!("{limit} worker(s)")
                            },
                            String::new(),
                            Action::ChooseWorkerLimit(limit),
                            c.worker_limit == limit,
                        )
                    })
                    .collect(),
            ),
            Kind::RenderScale => {
                let current = c.game_render_scale(&self.home).percent();
                let mut choices: Vec<_> = crate::ha_launcher::display::RenderScale::PRESETS
                    .into_iter()
                    .map(|percent| {
                        (
                            format!("{percent}%"),
                            if percent == 100 {
                                "Native resolution".into()
                            } else if percent > 100 {
                                "Higher 3D rendering resolution".into()
                            } else {
                                "Lower 3D rendering resolution".into()
                            },
                            Action::ChooseRenderScale(crate::ha_launcher::display::RenderScale::new(percent)),
                            current == percent,
                        )
                    })
                    .collect();
                choices.push((
                    "Custom percentage...".into(),
                    "Enter a value from 25 to 200".into(),
                    Action::Field("render_scale"),
                    false,
                ));
                (
                    "Client resolution",
                    "Small screens retain a usable menu size.",
                    choices,
                )
            }
            Kind::InputHost => (
                "Input mode",
                "Mouse mode uses a physical keyboard. Touch mode keeps the Android keyboard.",
                crate::ha_launcher::catalog::InputHost::ALL
                    .into_iter()
                    .map(|mode| {
                        (
                            mode.label().into(),
                            String::new(),
                            Action::ChooseInputHost(mode),
                            c.input_host == mode,
                        )
                    })
                    .collect(),
            ),
            Kind::Renderer => (
                "Rendering mode",
                "Uses the system GPU driver. Applies on the next game launch.",
                vec![
                    (
                        "OpenGL ES / experimental".into(),
                        "For older GPUs. Requires ES 3.0+ and sufficient driver limits.".into(),
                        Action::ChooseRenderer(RendererMode::OpenGl),
                        c.renderer == RendererMode::OpenGl,
                    ),
                    (
                        "Vulkan / GPU batching".into(),
                        "Optimized Vulkan pipeline with per-page draw batching and high-throughput chunk streaming.".into(),
                        Action::ChooseRenderer(RendererMode::Vulkan),
                        c.renderer == RendererMode::Vulkan,
                    ),
                    (
                        "Vulkan / compatibility".into(),
                        "Standard Vulkan rendering path with direct per-section draws."
                            .into(),
                        Action::ChooseRenderer(RendererMode::VulkanCompatibility),
                        c.renderer == RendererMode::VulkanCompatibility,
                    ),
                ],
            ),
            Kind::Profile => {
                let mut ids = vec![0, c.profile];
                ids.extend(
                    std::fs::read_dir(self.home.join("profiles"))
                        .into_iter()
                        .flatten()
                        .flatten()
                        .filter(|e| e.path().is_dir())
                        .filter_map(|e| {
                            e.file_name()
                                .to_str()?
                                .strip_prefix("profile-")?
                                .parse::<u32>()
                                .ok()
                        }),
                );
                ids.sort_unstable();
                ids.dedup();
                let next = ids.last().copied().unwrap_or(0).checked_add(1);
                // Every profile but the game folder itself (0) can be deleted.
                deletes = ids
                    .iter()
                    .map(|&id| (id != 0).then_some(Action::DeleteProfile(id)))
                    .collect();
                let mut choices: Vec<_> = ids
                    .into_iter()
                    .map(|id| {
                        (
                            // As the Play page counts them: Profile 1 is the game folder (0).
                            format!("{} {}", tr("Profile"), u64::from(id) + 1),
                            if id == 0 {
                                tr("Default profile").into()
                            } else {
                                tr("Local profile").into()
                            },
                            Action::ChooseProfile(id),
                            id == c.profile,
                        )
                    })
                    .collect();
                if let Some(id) = next {
                    choices.push((
                        tr("Create profile").into(),
                        format!("{} {}", tr("New profile"), u64::from(id) + 1),
                        Action::ChooseProfile(id),
                        false,
                    ));
                }
                (
                    tr("Choose profile"),
                    tr("Separate saves and settings"),
                    choices,
                )
            }
            Kind::UiScale => (
                "Launcher UI scale",
                "Adapts the launcher to your phone's DPI. Increase or decrease if touch controls and text feel too small or too large.",
                [
                    (
                        0u32,
                        "Auto (Phone DPI)",
                        "Automatically matches your display's DPI density",
                    ),
                    (85, "85% (Compact)", "Fits more rows on screen"),
                    (100, "100% (Default DPI)", "Standard phone DPI scaling"),
                    (115, "115% (Large)", "Larger buttons, cards and text"),
                    (
                        130,
                        "130% (Extra Large)",
                        "Maximum touch comfort on high-DPI phones",
                    ),
                ]
                .into_iter()
                .map(|(pct, title, desc)| {
                    (
                        title.into(),
                        desc.into(),
                        Action::ChooseUiScale(pct),
                        c.ui_scale_percent == pct,
                    )
                })
                .collect(),
            ),
            Kind::ControlProfile => {
                let game_home = c.game_home(&self.home);
                let touch = crate::ha_launcher::client::touch::Settings::load_from(
                    &game_home.join("sunrise-touch.json"),
                );
                let style = touch.control_style;
                let presets = crate::ha_launcher::client::touch::Settings::list_presets(&game_home, style);
                let choices = presets
                    .into_iter()
                    .enumerate()
                    .map(|(idx, meta)| {
                        let active = touch.preset_id.eq_ignore_ascii_case(&meta.id);
                        let mut title = meta.name.clone();
                        if meta.is_default {
                            title.push_str("  [Protected Default]");
                        }
                        let sub = format!(
                            "{}  •  controls/{}/{}.json",
                            meta.description,
                            style.storage_subdir(),
                            meta.id
                        );
                        (title, sub, Action::ChooseControlProfile(idx as u32), active)
                    })
                    .collect();
                (
                    match style {
                        crate::ha_launcher::client::touch::ControlStyle::Mcpe => "MCPE Control Presets",
                        crate::ha_launcher::client::touch::ControlStyle::GoyControl => {
                            "GoyControl Control Presets"
                        }
                    },
                    match style {
                        crate::ha_launcher::client::touch::ControlStyle::Mcpe => {
                            "Independent MCPE presets stored in controls/mcpe/. Default is protected."
                        }
                        crate::ha_launcher::client::touch::ControlStyle::GoyControl => {
                            "Independent GoyControl presets stored in controls/goycontrol/. Default is protected."
                        }
                    },
                    choices,
                )
            }
            Kind::Backups => (
                "Backups",
                "Worlds and settings for this profile",
                vec![
                    ("Export world".into(), "Choose a saved world".into(), Action::BackupWorldChooser, false),
                    ("Import world".into(), "Open a ZIP file".into(), Action::ImportWorldZip, false),
                    ("Back up settings".into(), "Includes control layouts".into(), Action::BackupConfigZip, false),
                    ("Restore settings".into(), "Open a backup ZIP".into(), Action::RestoreConfigZip, false),
                ],
            ),
            Kind::WorldBackup => {
                let game_home = c.game_home(&self.home);
                self.worlds_cache = crate::ha_launcher::kyorin_tools::list_worlds(&game_home);
                let choices = self
                    .worlds_cache
                    .iter()
                    .enumerate()
                    .map(|(idx, world)| {
                        (
                            world.folder.clone(),
                            format!("saves/{} • Export as ZIP", world.folder),
                            Action::ExportWorld(idx),
                            idx == 0,
                        )
                    })
                    .collect();
                (
                    "Backup a World",
                    "Packs the selected world folder into a local ZIP and opens Android Share / Save.",
                    choices,
                )
            }
        };
        self.chooser = Some(Chooser {
            title,
            help,
            choices,
            deletes,
            device,
            scroll: 0.0,
        });
    }
}
impl Chooser {
    pub(super) fn confirm_delete(name: String) -> Self {
        Self {
            title: "Remove add-on?",
            help: "Deletes only the selected file from this profile. This cannot be undone.",
            device: Some(name),
            choices: vec![
                (
                    "Remove".into(),
                    String::new(),
                    Action::ConfirmDeleteLocal,
                    false,
                ),
                (tr("Cancel").into(), String::new(), Action::Dismiss, true),
            ],
            deletes: Vec::new(),
            scroll: 0.0,
        }
    }
    /// Starling: deleting profile `id` (its folder: worlds, mods, packs, settings) asks first;
    /// Cancel goes back to the profiles.
    pub(super) fn confirm_delete_profile(id: u32) -> Self {
        Self {
            title: tr("Delete profile?"),
            help: tr("Deletes its worlds, mods, packs and settings. This cannot be undone."),
            device: Some(format!("{} {}", tr("Profile"), u64::from(id) + 1)),
            choices: vec![
                (
                    tr("Delete").into(),
                    format!("{} {}", tr("Delete profile"), u64::from(id) + 1),
                    Action::ConfirmDeleteProfile(id),
                    false,
                ),
                (
                    tr("Cancel").into(),
                    tr("Back to the profiles").into(),
                    Action::Profile,
                    true,
                ),
            ],
            deletes: Vec::new(),
            scroll: 0.0,
        }
    }
    pub(super) fn navigation(&self, width: f32) -> Vec<([f32; 4], Action)> {
        let (top, step, row) = self.row_metrics();
        self.choices
            .iter()
            .enumerate()
            .map(|(i, (_, _, action, _))| {
                (
                    [32.0, top + i as f32 * step - self.scroll, width - 64.0, row],
                    *action,
                )
            })
            .collect()
    }
    pub(super) fn viewport(&self, height: f32) -> [f32; 3] {
        let (top, step, _) = self.row_metrics();
        let bottom = height - 68.0;
        [
            top,
            bottom,
            (self.choices.len() as f32 * step - (bottom - top)).max(0.0),
        ]
    }
    fn row_metrics(&self) -> (f32, f32, f32) {
        if self.choices.first().is_some_and(|c| {
            matches!(
                c.2,
                Action::ChooseLauncherLanguage(_)
                    | Action::FmNavigateRoot(_)
                    | Action::FmCopy
                    | Action::FmOpenNewFolder
            )
        }) {
            (72.0, 43.0, 42.0)
        } else if self
            .choices
            .first()
            .is_some_and(|c| matches!(c.2, Action::ChooseProfile(_)))
        {
            // At 270 dp tall both the default and Create rows must fit above Cancel.
            (72.0, 65.0, 64.0)
        } else {
            (102.0, 76.0, 72.0)
        }
    }
    pub fn draw(&mut self, ui: &mut Ui, targets: &mut Vec<([f32; 4], Action)>, modal_anim: f32) {
        let (w, h) = (ui.w, ui.h);
        let theme = crate::ha_launcher::client::ui_theme::active_theme();
        let slide = (1.0 - modal_anim.clamp(0.0, 1.0)) * 16.0;
        targets.clear();
        ui.draw_theme_background(0.0, 0.0, w, h, &theme);
        ui.text_clipped(
            Face::SemiBold,
            21.0,
            32.0,
            14.0 + slide,
            w - 64.0,
            theme.text_primary,
            self.title,
        );
        ui.text_clipped(
            Face::Regular,
            13.0,
            32.0,
            47.0 + slide,
            w - 64.0,
            theme.text_muted,
            self.help,
        );
        if let Some(device) = &self.device {
            ui.hint_line(32.0, 70.0 + slide, w - 64.0, device, theme.text_primary);
        }
        let [top, bottom, max_scroll] = self.viewport(h);
        let (_, step, row) = self.row_metrics();
        self.scroll = self.scroll.clamp(0.0, max_scroll);
        ui.set_clip(Some([0.0, top, w, (bottom - top).max(1.0)]));
        for (i, (label, detail, action, selected)) in self.choices.iter().enumerate() {
            let y = top + i as f32 * step - self.scroll;
            if y + row < top || y > bottom {
                continue;
            }
            if *selected {
                ui.fill(32.0, y + 9.0, 3.0, row - 18.0, theme.accent);
            }
            ui.fill(32.0, y + row, w - 64.0, 1.0, theme.border);
            let delete = self.deletes.get(i).copied().flatten();
            let text_w = w - 94.0 - if delete.is_some() { 80.0 } else { 0.0 };
            ui.text_clipped(
                Face::SemiBold,
                16.0,
                48.0,
                y + if detail.is_empty() {
                    (row - 24.0) * 0.5
                } else {
                    11.0
                },
                text_w,
                theme.text_primary,
                label,
            );
            ui.text_clipped(
                Face::Regular,
                13.0,
                48.0,
                y + 40.0,
                text_w,
                theme.text_muted,
                detail,
            );
            if let Some(c) = ui.clip_rect([32.0, y, w - 64.0, row]) {
                targets.push((c, *action));
            }
            // After the card's own target: the last one under a finger wins.
            if let Some(delete) = delete {
                let r = [w - 104.0, y + 14.0, 72.0, 44.0];
                ui.rounded(r[0], r[1], r[2], r[3], 5.0, with_alpha(theme.danger, 0.10));
                ui.centered_fit(Face::Medium, 14.0, r, theme.danger, tr("Delete"));
                if let Some(c) = ui.clip_rect(r) {
                    targets.push((c, delete));
                }
            }
        }
        ui.set_clip(None);
        button_rounded(
            ui,
            targets,
            [32.0, h - 56.0, 160.0, 44.0],
            tr("Cancel"),
            Action::Dismiss,
            false,
            10.0,
        );
    }
}
