//! Play is the left page. The facing page holds local files and the benchmark.
use super::{
    Action, Face, Launcher, Ui, button, color, journal_layout::Spread, my3_accent, my3_muted,
    my3_text,
};
use crate::ha_launcher::client::ui_theme::{ThemePreset, active_theme};

// An original stepped elevation survey. Static geometry; no texture or animation clock.
const RIDGES: &[(f32, f32, f32)] = &[
    (0., 31., 16.),
    (16., 24., 16.),
    (32., 16., 12.),
    (44., 8., 20.),
    (64., 14., 8.),
    (72., 22., 14.),
    (86., 29., 10.),
    (96., 20., 12.),
    (108., 12., 16.),
    (124., 7., 12.),
];
fn survey(ui: &mut Ui, x: f32, y: f32, ink: u32) {
    for dy in [0., 5., 10.] {
        let mut last = 31.0;
        for &(left, top, len) in RIDGES {
            ui.fill(x + left, y + dy + top, len, 1., ink);
            ui.fill(
                x + left,
                y + dy + top.min(last),
                1.,
                (top - last).abs(),
                ink,
            );
            last = top;
        }
    }
}

fn line(ui: &mut Ui, face: Face, size: f32, x: f32, y: f32, w: f32, ink: u32, label: &str) {
    let text = ui.fit_text(face, size, label, w);
    ui.text(face, size, x, y, ink, &text);
}

impl Launcher {
    pub(super) fn draw_journal(&mut self, ui: &mut Ui, x: f32, w: f32, h: f32, installed: bool) {
        let theme = active_theme();
        let slate = self.catalog.config.theme.preset == ThemePreset::KyorinSlate && !theme.is_light;
        let ivory = if slate {
            color::hex(0xF5EEDC, 255)
        } else {
            my3_text()
        };
        let brass = if slate {
            color::hex(0xE2B976, 255)
        } else {
            theme.accent_text
        };
        let crash = self
            .shader_crash
            .as_ref()
            .filter(|c| c.game_home == self.catalog.config.game_home(&self.home));
        let spread = Spread::new(x, w, h, crash.is_some() || self.available_update.is_some());
        let [left, top, width, height] = spread.hero;
        let [right, tools_y, tools_w, tools_h] = spread.tools;
        let split = right > left;
        if split {
            ui.fill((left + width + right) * 0.5, top, 1., height, theme.border);
        } else {
            ui.fill(left, tools_y - 7., width, 1., theme.border);
        }
        let large = height >= 192.;
        let action_h = (height * 0.26).clamp(34., 52.);
        let baseline = top + height - action_h;
        let profile_h = if large { 40. } else { 30. };
        let profile_y = baseline - (if large { 10. } else { 5. }) - profile_h;
        // The account list is already loaded by Login; never read credentials to draw a page.
        let needs_account = !starling_account::OFFLINE && self.login.profile.is_none();
        let state = if self.launching {
            if installed {
                "Starting Minecraft…"
            } else {
                "Opening setup…"
            }
        } else if needs_account {
            "Sign in required"
        } else if self.error.is_some() {
            "Needs attention"
        } else if installed {
            "Ready to play"
        } else {
            "Setup required"
        };
        let title_size = if large && width > 236. { 28. } else { 17. };
        if height > 235. && width >= 353. {
            survey(ui, left + width - 136., top + 3., theme.border_strong);
        }
        line(ui, Face::Medium, 12., left, top, width, brass, state);
        let title_y = top + if large { 24. } else { 16. };
        line(
            ui,
            Face::SemiBold,
            title_size,
            left,
            title_y,
            width,
            ivory,
            "Minecraft 26.3",
        );
        if profile_y - title_y >= title_size * 1.5 + 22. {
            let detail = if let Some(error) = self.error.as_deref() {
                error.lines().next().unwrap_or_default().to_owned()
            } else {
                format!("Java Edition  /  {}", self.catalog.config.renderer.label())
            };
            line(
                ui,
                Face::Regular,
                13.,
                left,
                title_y + title_size * 1.5,
                width,
                my3_muted(),
                &detail,
            );
        }
        let profile = format!("Profile {}", self.catalog.config.profile + 1);
        if self.launching {
            line(
                ui,
                Face::Medium,
                14.,
                left,
                profile_y,
                width,
                my3_muted(),
                &profile,
            );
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
            button(
                ui,
                &mut self.targets,
                [left, profile_y, width, profile_h],
                &format!("{profile} v"),
                Action::Profile,
                false,
            );
            let label = if needs_account {
                "Sign in"
            } else if self.error.is_some() {
                "Try again"
            } else if installed {
                "Play"
            } else {
                "Set up Kyorin"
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

        // Two pairs, in the same order as the Android import/export pathways.
        let row_h = ((tools_h - 8.) / 3.).min(43.);
        let label_h = if tools_h >= 183. { 23. } else { 0. };
        let gap = if label_h > 0. {
            ((tools_h - row_h * 3. - label_h * 2.) * 0.5).clamp(4., 24.)
        } else {
            4.
        };
        let bw = (tools_w - 6.) * 0.5;
        let terse = bw < 107.;
        for (i, (caption, items)) in [
            (
                "Worlds",
                [
                    ("Export world", "Export", Action::BackupWorldChooser),
                    ("Import world", "Import", Action::ImportWorldZip),
                ],
            ),
            (
                "Settings & layouts",
                [
                    ("Back up", "Back up", Action::BackupConfigZip),
                    ("Restore", "Restore", Action::RestoreConfigZip),
                ],
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let y = tools_y + i as f32 * (row_h + gap + label_h);
            if label_h > 0. {
                line(ui, Face::Medium, 13., right, y, tools_w, ivory, caption);
            }
            for (j, (long, short, act)) in items.into_iter().enumerate() {
                let name = if label_h > 0. && terse { short } else { long };
                button(
                    ui,
                    &mut self.targets,
                    [right + j as f32 * (bw + 6.), y + label_h, bw, row_h],
                    name,
                    act,
                    false,
                );
            }
        }
        let bench_y = tools_y + tools_h - row_h;
        let health_y = tools_y + 2. * (row_h + label_h) + gap + 6.;
        if bench_y - health_y >= 19. {
            line(
                ui,
                Face::Regular,
                12.,
                right,
                health_y,
                tools_w,
                my3_muted(),
                &self.health_line,
            );
        }
        button(
            ui,
            &mut self.targets,
            [right, bench_y, tools_w, row_h],
            "Benchmark",
            Action::Benchmark,
            false,
        );

        let notice = if let Some(c) = crash {
            Some((
                format!("Shader: {}", c.pack),
                Some(c.detail.as_str()),
                "Disable shader",
                Action::DisableCrashedShader,
            ))
        } else {
            self.available_update.as_ref().map(|u| {
                (
                    format!("Kyorin {} available", u.version),
                    None,
                    if self.update_download.is_some() {
                        "Downloading…"
                    } else {
                        "Update APK"
                    },
                    Action::DownloadKyorinUpdate,
                )
            })
        };
        if let Some((title, detail, label, action)) = notice {
            let y = spread.notice_y;
            let bw = 132.0_f32.min(w * 0.50);
            ui.fill(x, y, w, 1., theme.border);
            line(
                ui,
                Face::SemiBold,
                13.,
                x,
                y + if detail.is_some() { 4. } else { 13. },
                w - bw - 10.,
                brass,
                &title,
            );
            if let Some(text) = detail {
                line(
                    ui,
                    Face::Regular,
                    11.5,
                    x,
                    y + 22.,
                    w - bw - 10.,
                    my3_muted(),
                    text,
                );
            }
            button(
                ui,
                &mut self.targets,
                [x + w - bw, y + 5., bw, 37.],
                label,
                action,
                false,
            );
        }
    }
}
