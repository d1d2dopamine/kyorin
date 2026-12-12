//! The selected installation and its launch action share a single baseline.
use super::{
    Action, Face, Launcher, Ui, button, color, journal_layout::Spread, my3_accent, my3_muted,
    my3_text,
};
use crate::ha_launcher::client::ui_theme::{Icon, active_theme};
use crate::ha_launcher::launcher_locale::tr;

#[path = "journal_art.rs"]
mod art;

fn line(ui: &mut Ui, face: Face, size: f32, x: f32, y: f32, w: f32, ink: u32, label: &str) {
    let text = ui.fit_text(face, size, label, w);
    ui.text(face, size, x, y, ink, &text);
}

impl Launcher {
    pub(super) fn draw_journal(&mut self, ui: &mut Ui, x: f32, w: f32, h: f32, installed: bool) {
        let theme = active_theme();
        let crash = self
            .shader_crash
            .as_ref()
            .filter(|c| c.game_home == self.catalog.config.game_home(&self.home));
        let has_notice = crash.is_some() || self.available_update.is_some();
        let spread = Spread::new(ui.w, h, x, has_notice);
        let [left, top, width, height] = spread.panel;
        let wide = spread.artwork[2] < ui.w;
        let short = spread.short;
        // Keep the launch cluster within thumb reach without hiding the readiness line.
        let row_h = if short {
            ((height - 47.) / 3.).clamp(40., 44.)
        } else {
            44.
        };
        let profile_h = row_h;
        let action_h = if short { row_h } else { 54. };
        let tools_y = top + height - row_h;
        // A notification can leave exactly three touch rows in a small split window.
        let gaps = if short {
            (height - 3. * row_h).clamp(0., 5.)
        } else {
            20.
        };
        let baseline = tools_y - action_h - gaps * 0.4;
        let profile_y = tools_y - action_h - profile_h - gaps;
        let title_size = if short {
            16.
        } else if width < 255. {
            21.
        } else {
            25.
        };
        let title_y = top + ((profile_y - top - title_size * 1.4 - 22.) * 0.5).clamp(0., 35.);
        art::inlet(ui, spread.artwork);
        if title_y + title_size * 1.4 <= profile_y {
            line(
                ui,
                Face::SemiBold,
                title_size,
                left,
                title_y,
                width,
                my3_text(),
                "Minecraft 26.3",
            );
        }
        let needs_account = !starling_account::OFFLINE && self.login.profile.is_none();
        let detail = if self.launching {
            if installed {
                tr("Starting Minecraft…").into()
            } else {
                tr("Opening setup…").into()
            }
        } else if needs_account {
            tr("Sign in to play").into()
        } else if self.error.is_some() {
            tr("Launch failed").into()
        } else if installed {
            format!("Java Edition  ·  {}", self.catalog.config.renderer.label())
        } else {
            tr("Download game files to play").into()
        };
        if title_y + title_size * 1.4 + 19. <= profile_y {
            line(
                ui,
                Face::Regular,
                13.,
                left,
                title_y + title_size * 1.4,
                width,
                my3_muted(),
                &detail,
            );
        }
        let profile = format!("{} {}", tr("Profile"), u64::from(self.catalog.config.profile) + 1);
        let rect = [left, profile_y, width, profile_h];
        if !self.launching {
            self.targets.push((rect, Action::Profile));
            ui.icon(
                Icon::ChevronDown,
                left + width - 18.,
                profile_y + (profile_h - 14.) * 0.5,
                14.,
                my3_muted(),
            );
        }
        ui.fill(left, profile_y, width, 1., theme.border);
        line(
            ui,
            Face::Medium,
            15.,
            left,
            profile_y + (profile_h - 21.) * 0.5,
            width - 24.,
            my3_text(),
            &profile,
        );
        if self.launching {
            let segment = width * 0.32;
            ui.fill(left, baseline + action_h * 0.5, width, 4., theme.border);
            ui.fill(
                left + (width - segment) * self.anim.shimmer_phase.clamp(0., 1.),
                baseline + action_h * 0.5,
                segment,
                4.,
                my3_accent(),
            );
        } else {
            let label = if needs_account {
                "Sign in"
            } else if self.error.is_some() {
                "Try again"
            } else if installed {
                "Play"
            } else {
                "Install game"
            };
            button(
                ui,
                &mut self.targets,
                [left, baseline, width, action_h],
                label,
                Action::Play,
                true,
            );
        }
        let [ax, ay, aw, ah] = spread.artwork;
        if ah >= 95. {
            let panel_h = if ah > 150. { 57. } else { 38. };
            let text_x = ax + x.min(24.);
            let text_w = aw - 2. * x.min(24.);
            let bottom = ay + ah;
            ui.fill(ax, bottom - panel_h, aw, panel_h, color::hex(0x102529, 248));
            let save = if self.save_profile != Some(self.catalog.config.profile)
                || self.save_scan.is_some()
            {
                tr("Checking saves…")
            } else {
                self.latest_save.as_deref().unwrap_or(tr("No saves found"))
            };
            if panel_h > 40. {
                line(
                    ui,
                    Face::Medium,
                    12.,
                    text_x,
                    bottom - 49.,
                    text_w,
                    color::hex(0xB6CECA, 255),
                    tr("Latest save"),
                );
            }
            line(
                ui,
                Face::SemiBold,
                15.,
                text_x,
                bottom - 30.,
                text_w,
                color::hex(0xF6F4E8, 255),
                save,
            );
        }
        let tools = [
            (tr("Backups"), Action::Backups),
            (tr("Benchmark"), Action::Benchmark),
        ];
        for (index, (name, action)) in tools.into_iter().enumerate() {
            let rect = [
                left + width * 0.5 * index as f32,
                tools_y,
                width * 0.5,
                row_h,
            ];
            ui.centered_fit(Face::Medium, 13., rect, my3_text(), name);
            self.targets.push((rect, action));
        }
        let notice = if let Some(c) = crash {
            Some((
                format!("Shader: {}", c.pack),
                Some(c.detail.as_str()),
                tr("Disable shader"),
                Action::DisableCrashedShader,
            ))
        } else {
            self.available_update.as_ref().map(|u| {
                (
                    format!("Kyorin {} available", u.version),
                    None,
                    if self.update_download.is_some() {
                        tr("Downloading…")
                    } else {
                        tr("Update APK")
                    },
                    Action::DownloadKyorinUpdate,
                )
            })
        };
        if let Some((title, detail, label, action)) = notice {
            let y = spread.notice_y;
            let (x, w) = if wide && short {
                (8., aw - 16.)
            } else {
                (x, w)
            };
            let bw = 132.0_f32.min(w * 0.50);
            let copy_w = w - bw - 10.;
            ui.fill(x, y, w, 1., theme.border);
            line(
                ui,
                Face::SemiBold,
                13.,
                x,
                y + if detail.is_some() { 4. } else { 13. },
                copy_w,
                my3_text(),
                &title,
            );
            if let Some(text) = detail {
                line(
                    ui,
                    Face::Regular,
                    11.5,
                    x,
                    y + 22.,
                    copy_w,
                    my3_muted(),
                    text,
                );
            }
            button(
                ui,
                &mut self.targets,
                [x + w - bw, y + 2., bw, 44.],
                label,
                action,
                false,
            );
        }
    }
}
