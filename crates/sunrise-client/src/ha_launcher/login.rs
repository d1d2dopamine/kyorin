//! Native account panel; authentication is shared with the desktop launcher.
use super::pages::{Action, button};
use crate::ha_launcher::launcher_locale::{is_ru, tr};
use crate::ha_launcher::account::{self, Account, Accounts, Secrets, SignIn, SignInState};
use crate::ha_launcher::client::ui_theme::{Face, Icon, Ui, color};
use crate::ha_launcher::skin_head::AvatarHead as _;

pub(super) struct Login {
    pub choosing: bool,
    pub providers: bool,
    pub offline: bool,
    pub saved_accounts: Vec<Account>,
    pub account_offset: usize,
    pub ely: bool,
    pub username: String,
    pub password: String,
    pub otp: String,
    pub visible: bool,
    pub signed_in: bool,
    pub profile: Option<String>,
    task: Option<SignIn>,
    auto_open_device: bool,
    state: Option<SignInState>,
    message: String,
}
impl Login {
    pub fn new() -> Self {
        let mut login = Self {
            choosing: false,
            providers: false,
            offline: false,
            saved_accounts: vec![],
            account_offset: 0,
            ely: false,
            username: String::new(),
            password: String::new(),
            otp: String::new(),
            visible: false,
            signed_in: false,
            profile: None,
            task: None,
            auto_open_device: false,
            state: None,
            message: String::new(),
        };
        login.refresh_status();
        login
    }
    pub(super) fn refresh_status(&mut self) {
        let accounts = Accounts::load();
        let account = accounts.selected().cloned();
        self.saved_accounts = accounts.accounts;
        self.profile = account.as_ref().map(|a| a.name.clone());
        self.signed_in = account.is_some_and(|a| {
            account::store()
                .get(&a.key())
                .ok()
                .flatten()
                .is_some_and(|s| serde_json::from_str::<Secrets>(&s).is_ok())
        });
    }
    fn provider_name(&self) -> &'static str {
        self.profile
            .as_deref()
            .and_then(|name| self.saved_accounts.iter().find(|a| a.name == name))
            .map(|a| match a.provider {
                account::Provider::Ely => "Ely.by",
                account::Provider::Microsoft => "Microsoft",
            })
            .unwrap_or("Microsoft")
    }

    pub fn status(&self, offline_name: &str) -> String {
        match (&self.profile, self.signed_in) {
            (Some(name), true) if is_ru() => format!("В сети: {name} · {}", self.provider_name()),
            (Some(name), false) if is_ru() => format!("Войдите как {name}"),
            (Some(name), true) => {
                format!("Already signed in as {name} · {}", self.provider_name())
            }
            (Some(name), false) => format!("Sign-in required for {name}"),
            _ if self.pending() => tr("Signing in...").into(),
            _ if is_ru() && !offline_name.trim().is_empty() => format!("Без сети: {offline_name}"),
            _ if !offline_name.trim().is_empty() => format!("Offline: {offline_name}"),
            _ => tr("Offline / Sign in").into(),
        }
    }

    pub fn pending(&self) -> bool {
        self.task.is_some()
    }
    pub fn hide(&mut self) {
        self.password.clear();
        self.otp.clear();
        self.visible = false;
    }
    pub fn close(&mut self) {
        self.password.clear();
        self.otp.clear();
        self.auto_open_device = false;
        if let Some(task) = self.task.take() {
            task.cancel();
        }
        self.state = None;
        self.visible = false;
    }
    pub fn start(&mut self, id: &str) {
        self.start_device(id);
        self.auto_open_device = true;
    }
    pub fn start_device(&mut self, id: &str) {
        self.close();
        self.ely = false;
        self.choosing = false;
        self.visible = true;
        let id = id.trim();
        if !account::legacy_client(id)
            && (id.len() != 36
                || !id.chars().enumerate().all(|(i, c)| {
                    if [8, 13, 18, 23].contains(&i) {
                        c == '-'
                    } else {
                        c.is_ascii_hexdigit()
                    }
                }))
        {
            self.message =
                "Register our Microsoft public client application first, then enter its client ID."
                    .into();
            return;
        }
        self.message.clear();
        self.task = Some(SignIn::start_with_client_id(Some(id.into())));
        self.state = Some(SignInState::Starting);
    }
    /// Reports completion so views can switch their provider-scoped selection,
    /// including when the account panel was closed during browser sign-in.
    pub fn poll(&mut self, dirty: &mut bool) -> bool {
        let mut completed = false;
        if let Some(task) = &self.task {
            let next = task.state();
            // The browser code can appear or change before completion.
            *dirty |= match (&self.state, &next) {
                (Some(SignInState::Starting), SignInState::Starting) => false,
                (Some(SignInState::Code(old)), SignInState::Code(new)) => {
                    old.user_code != new.user_code || old.verification_uri != new.verification_uri
                }
                _ => true,
            };
            self.state = Some(next);
            if let Some(SignInState::Done(result)) = &self.state {
                self.message = match result {
                    Ok(a) if is_ru() => format!("Вход выполнен: {}", a.name),
                    Ok(a) => format!("Signed in as {}", a.name),
                    Err(e) => e.clone(),
                };
                self.task = None;
                self.refresh_status();
                completed = true;
            }
        }
        if self.auto_open_device && matches!(self.state, Some(SignInState::Code(_))) {
            self.auto_open_device = false;
            self.open_link();
        }
        completed
    }
    pub fn start_ely(&mut self) {
        if let Some(task) = self.task.take() {
            task.cancel();
        }
        self.message.clear();
        self.task = Some(SignIn::start_ely(
            self.username.clone(),
            std::mem::take(&mut self.password),
            std::mem::take(&mut self.otp),
        ));
        self.state = Some(SignInState::Starting);
    }
    pub fn field(&self, name: &str) -> Option<&str> {
        match name {
            "ely_username" => Some(&self.username),
            "ely_password" => Some(&self.password),
            "ely_otp" => Some(&self.otp),
            _ => None,
        }
    }
    pub fn edit(
        &mut self,
        field: Option<&str>,
        output: &crate::ha_launcher::client::osk::Output,
    ) -> bool {
        let value = match field {
            Some("ely_username") => &mut self.username,
            Some("ely_password") => &mut self.password,
            Some("ely_otp") => &mut self.otp,
            _ => return false,
        };
        match output {
            crate::ha_launcher::client::osk::Output::Text(text)
                if value.len() + text.len() <= 1024 =>
            {
                value.push_str(text);
            }
            crate::ha_launcher::client::osk::Output::Backspace => {
                value.pop();
            }
            _ => {}
        }
        true
    }
    pub fn sign_out(&mut self) {
        self.close();
        self.visible = true;
        let mut accounts = Accounts::load();
        if let Some(a) = accounts.selected().cloned() {
            self.message = match accounts
                .remove_when_idle(account::store(), &a.key())
                .and_then(|_| accounts.save())
            {
                Ok(()) => "Signed out. Offline play is available.".into(),
                Err(e) => e,
            };
        }
        self.refresh_status();
    }
    pub fn copy_code(&mut self) {
        if let Some(SignInState::Code(code)) = &self.state {
            self.message = if crate::ha_launcher::platform::copy_login_code(&code.user_code) {
                "Code copied. Paste it on the Microsoft page.".into()
            } else {
                "Could not copy the code. Try again.".into()
            };
        }
    }
    /// Microsoft's page, as the game's own sign-in opens it: the plain verification link, with the
    /// code copied to paste there. With the code in the link (`?otc=`, Horizon Android's way)
    /// login.live.com refused Starling's app as "a first party application" (28/11).
    pub fn open_link(&mut self) {
        if let Some(SignInState::Code(code)) = &self.state {
            let url = code.verification_uri.clone();
            self.copy_code();
            if let Err(e) = crate::ha_launcher::platform::open_login_url(&url) {
                self.message = e;
            }
        }
    }
    pub fn review_app(&mut self) {
        if let Err(e) =
            crate::ha_launcher::platform::open_login_url("https://aka.ms/mce-reviewappid")
        {
            self.message = e;
        }
    }
    pub fn session(id: &str) -> Result<Option<(Account, Secrets)>, String> {
        account::session::selected_session(id.trim())
    }
    #[allow(clippy::too_many_arguments)]
    fn account_row(
        &self,
        ui: &mut Ui,
        targets: &mut Vec<([f32; 4], Action)>,
        rect: [f32; 4],
        name: &str,
        detail: &str,
        current: bool,
        action: Action,
    ) {
        let [x, y, w, h] = rect;
        let theme = crate::ha_launcher::client::ui_theme::active_theme();
        if ui.pressed == Some(rect) {
            ui.fill(x, y, w, h, theme.surface_bright);
        }
        let avatar = (h - 8.0).clamp(24.0, 40.0);
        ui.avatar_head_2d(x, y + (h - avatar) * 0.5, avatar, name);
        let tx = x + avatar + 10.0;
        let available = x + w - tx - 26.0;
        if h < 46.0 {
            let suffix = (available * 0.42).min(105.0);
            ui.text_clipped(
                Face::Medium,
                14.0,
                tx,
                y + (h - 20.0) * 0.5,
                available - suffix - 6.0,
                theme.text_primary,
                name,
            );
            ui.text_clipped(
                Face::Regular,
                12.0,
                tx + available - suffix,
                y + (h - 17.0) * 0.5,
                suffix,
                theme.text_muted,
                detail,
            );
        } else {
            let line = y + (h - 39.0) * 0.5;
            ui.text_clipped(
                Face::Medium,
                15.0,
                tx,
                line,
                available,
                theme.text_primary,
                name,
            );
            ui.text_clipped(
                Face::Regular,
                12.0,
                tx,
                line + 21.0,
                available,
                theme.text_muted,
                detail,
            );
        }
        if current {
            ui.icon(
                Icon::Check,
                x + w - 20.0,
                y + (h - 18.0) * 0.5,
                18.0,
                theme.text_primary,
            );
        }
        ui.fill(x, y + h - 1.0, w, 1.0, theme.border);
        targets.push((rect, action));
    }

    pub fn draw(
        &self,
        ui: &mut Ui,
        targets: &mut Vec<([f32; 4], Action)>,
        offline_name: &str,
        editing: Option<&str>,
        modal_anim: f32,
    ) {
        targets.clear();
        let theme = crate::ha_launcher::client::ui_theme::active_theme();
        ui.fill(
            0.0,
            0.0,
            ui.w,
            ui.h,
            color::with_alpha(theme.bg_solid, 0.72 * modal_anim.clamp(0.2, 1.0)),
        );
        let editor = editing
            .filter(|key| self.ely && key.starts_with("ely_") || self.offline && *key == "name");
        let viewport = if editor.is_some() {
            crate::ha_launcher::native_ime::viewport_bottom()
                .map_or(ui.h, |px| (px as f32 / ui.density).clamp(100.0, ui.h))
        } else {
            ui.h
        };
        let single = editor.is_some() && viewport < 350.0;
        let w = (ui.w - 24.0).min(488.0);
        let desired = if single {
            132.0
        } else if self.providers {
            if starling_account::OFFLINE {
                322.0
            } else {
                216.0
            }
        } else if self.offline {
            242.0
        } else if self.ely {
            354.0
        } else {
            356.0
        };
        let h = (viewport - 12.0).min(desired);
        let x = (ui.w - w) * 0.5;
        let y = (viewport - h) * 0.5;
        ui.rounded(x, y, w, h, 6.0, theme.surface);
        let body = x + 16.0;
        let width = w - 32.0;
        let compact = h < 306.0;
        let header = if single {
            0.0
        } else if compact {
            44.0
        } else {
            72.0
        };
        let top = y + header;
        let bottom = y + h - 8.0;
        let footer = bottom - 42.0;
        let gap = 6.0;

        if !single {
            let (title, hint) = if self.providers {
                if starling_account::OFFLINE {
                    ("Accounts", "Choose a sign-in method")
                } else {
                    ("Accounts", "Use an account that owns Minecraft: Java Edition.")
                }
            } else if self.choosing {
                ("Saved accounts", "Select an account to switch")
            } else if self.ely {
                ("Ely.by", "Sign in at authserver.ely.by")
            } else if self.offline {
                ("Offline profile", "Single-player and LAN only")
            } else {
                ("Microsoft account", "Minecraft: Java Edition")
            };
            let text_x = if self.providers { body } else { x + 50.0 };
            if !self.providers {
                let back = [x + 4.0, y + 1.0, 42.0, 42.0];
                ui.icon(
                    Icon::ArrowLeft,
                    back[0] + 12.0,
                    back[1] + 12.0,
                    18.0,
                    theme.text_primary,
                );
                targets.push((
                    back,
                    if self.choosing && self.signed_in {
                        Action::CloseLogin
                    } else {
                        Action::Account
                    },
                ));
            }
            let close = [x + w - 46.0, y + 1.0, 42.0, 42.0];
            ui.icon(
                Icon::Close,
                close[0] + 12.0,
                close[1] + 12.0,
                18.0,
                theme.text_primary,
            );
            targets.push((close, Action::CloseLogin));
            let max = close[0] - text_x - 4.0;
            ui.text_clipped(
                Face::SemiBold,
                20.0,
                text_x,
                y + 7.0,
                max,
                theme.text_primary,
                tr(title),
            );
            if !compact {
                ui.text_clipped(
                    Face::Regular,
                    12.5,
                    text_x,
                    y + 36.0,
                    max,
                    theme.text_muted,
                    tr(hint),
                );
            }
            ui.fill(body, top - 1.0, width, 1.0, theme.border);
        }
        if self.providers {
            let count = if starling_account::OFFLINE { 4.0 } else { 2.0 };
            let row = ((bottom - top) / count).min(68.0);
            for (i, (name, note, action)) in [
                (
                    "Microsoft",
                    if starling_account::OFFLINE { "Xbox and Minecraft" } else { "Minecraft: Java Edition required" },
                    Action::MicrosoftAccount,
                ),
                ("Ely.by", "Ely.by account", Action::ElySignIn),
                ("Offline", "Single-player and LAN", Action::OfflineAccount),
                ("Saved accounts", "Switch account", Action::SavedAccounts),
            ]
            .into_iter()
            .filter(|(_, _, a)| {
                starling_account::OFFLINE
                    || !matches!(a, Action::ElySignIn | Action::OfflineAccount)
            })
            .enumerate()
            {
                let ry = top + row * i as f32;
                let rect = [body, ry, width, row];
                if ui.pressed == Some(rect) {
                    ui.fill(body, ry, width, row, theme.surface_bright);
                }
                let description = row >= 52.0;
                let ty = ry + (row - if description { 40.0 } else { 22.0 }) * 0.5;
                ui.text_clipped(
                    Face::Medium,
                    15.0,
                    body,
                    ty,
                    width - 28.0,
                    theme.text_primary,
                    tr(name),
                );
                if description {
                    ui.text_clipped(
                        Face::Regular,
                        12.0,
                        body,
                        ty + 21.0,
                        width - 28.0,
                        theme.text_muted,
                        tr(note),
                    );
                }
                ui.icon(
                    Icon::ArrowRight,
                    body + width - 18.0,
                    ry + (row - 16.0) * 0.5,
                    16.0,
                    theme.text_muted,
                );
                if (i + 1) as f32 != count {
                    ui.fill(body, ry + row - 1.0, width, 1.0, theme.border);
                }
                targets.push((rect, action));
            }
            return;
        }
        if self.choosing {
            let offline = usize::from(starling_account::OFFLINE);
            // SavedPage advances by three. Make room for exactly that many accounts
            // and the offline identity even on a short landscape phone.
            let row = ((footer - gap - top) / (3 + offline) as f32).min(56.0);
            if starling_account::OFFLINE {
                let name = if offline_name.trim().is_empty() {
                    tr("Offline player")
                } else {
                    offline_name
                };
                self.account_row(
                    ui,
                    targets,
                    [body, top, width, row],
                    name,
                    tr("Offline"),
                    self.profile.is_none(),
                    Action::SelectOffline,
                );
            }
            for (n, (index, account)) in self
                .saved_accounts
                .iter()
                .enumerate()
                .skip(self.account_offset)
                .take(3)
                .enumerate()
            {
                let provider = if account.provider == account::Provider::Ely {
                    "Ely.by"
                } else {
                    "Microsoft"
                };
                let current = self.profile.as_deref() == Some(account.name.as_str());
                self.account_row(
                    ui,
                    targets,
                    [body, top + (n + offline) as f32 * row, width, row],
                    &account.name,
                    provider,
                    current,
                    Action::SelectAccount(index),
                );
            }
            if self.saved_accounts.is_empty() {
                ui.text_clipped(
                    Face::Regular,
                    13.0,
                    body,
                    top + offline as f32 * row + 12.0,
                    width,
                    theme.text_muted,
                    tr("No saved accounts"),
                );
            }
            let mut cursor = body;
            for (label, next, enabled) in [
                ("<", false, self.account_offset > 0),
                (
                    ">",
                    true,
                    self.account_offset + 3 < self.saved_accounts.len(),
                ),
            ] {
                if enabled {
                    button(
                        ui,
                        targets,
                        [cursor, footer, 42.0, 42.0],
                        label,
                        Action::SavedPage(next),
                        false,
                    );
                    cursor += 42.0 + gap;
                }
            }
            button(
                ui,
                targets,
                [cursor, footer, body + width - cursor, 42.0],
                "Add account",
                Action::AddAccount,
                true,
            );
            return;
        }
        if self.ely || self.offline {
            let editing_now = editor.is_some();
            let fields = if self.ely { 3.0 } else { 1.0 };
            let note = if !editing_now && self.ely && !self.message.is_empty() {
                if compact { 20.0 } else { 38.0 }
            } else {
                0.0
            };
            let field_h = if single {
                (footer - top - gap).min(54.0)
            } else {
                ((footer - top - note) / fields - gap).min(56.0)
            };
            for (i, (key, label, value, secret)) in [
                (
                    "ely_username",
                    "Username or email",
                    self.username.as_str(),
                    false,
                ),
                ("ely_password", "Password", self.password.as_str(), true),
                (
                    "ely_otp",
                    "Two-factor code (optional)",
                    self.otp.as_str(),
                    true,
                ),
                ("name", "Player name", offline_name, false),
            ]
            .into_iter()
            .filter(|(key, ..)| {
                if single {
                    editor == Some(*key)
                } else {
                    self.ely == key.starts_with("ely_")
                }
            })
            .enumerate()
            {
                let field = top + i as f32 * (field_h + gap);
                let display = if secret {
                    "*".repeat(value.chars().count().min(40))
                } else {
                    value.to_owned()
                };
                let rect = ui.text_field(
                    body,
                    field,
                    width,
                    field_h,
                    tr(label),
                    &display,
                    tr(label),
                    editor == Some(key),
                );
                targets.push((rect, Action::Field(key)));
            }
            if note > 0.0 {
                paragraph(
                    ui,
                    body,
                    footer - note,
                    width,
                    tr(&self.message),
                    theme.text_primary,
                    if compact { 1 } else { 2 },
                );
            }
            if self.offline && !single {
                let count = format!("{}/16", offline_name.chars().count());
                ui.text_clipped(
                    Face::Regular,
                    12.0,
                    body,
                    top + field_h + 8.0,
                    width,
                    theme.text_muted,
                    &count,
                );
            }
            let (label, action) = if editing_now {
                ("Done editing", Action::FinishNameEdit)
            } else if self.offline {
                ("Use offline account", Action::SelectOffline)
            } else {
                (
                    if self.pending() {
                        "Signing in..."
                    } else {
                        "Sign in to Ely.by"
                    },
                    Action::SubmitEly,
                )
            };
            button(
                ui,
                targets,
                [body, footer, width, 42.0],
                label,
                action,
                true,
            );
            return;
        }

        // Keep the code and the actions visible together. The browser action also
        // copies the code; a separate Copy button supports a different device.
        let secondary = footer - 48.0;
        let half = (width - gap) * 0.5;
        let code = if let Some(SignInState::Code(value)) = &self.state {
            Some(value)
        } else {
            None
        };
        let message = if matches!(&self.state, Some(SignInState::Starting)) {
            "Requesting a sign-in code..."
        } else {
            self.message.as_str()
        };
        let review = message.contains("not approved by Mojang");
        let mut row_y = top;
        if let Some(code) = code {
            ui.text_clipped(
                Face::SemiBold,
                24.0,
                body,
                row_y + 3.0,
                width,
                theme.text_primary,
                &code.user_code,
            );
            row_y += 40.0;
        } else {
            let name = self.profile.as_deref().unwrap_or(offline_name);
            let status = self.status(offline_name);
            ui.avatar_head_2d(body, top + 3.0, 34.0, name);
            ui.text_clipped(
                Face::Medium,
                14.0,
                body + 44.0,
                top + 9.0,
                width - 44.0,
                theme.text_primary,
                &status,
            );
            row_y += 44.0;
        }
        let end = secondary - if review { 44.0 } else { 4.0 };
        let lines = ((end - row_y) / 18.0).floor().max(0.0) as usize;
        if lines > 0 {
            let detail = if !message.is_empty() {
                message
            } else if code.is_some() {
                "Enter this code in your browser."
            } else if self.signed_in {
                "Your account is saved on this device."
            } else {
                "Sign in on the Microsoft website."
            };
            paragraph(
                ui,
                body,
                row_y,
                width,
                tr(detail),
                theme.text_muted,
                lines.min(3),
            );
        }
        if review {
            button(
                ui,
                targets,
                [body, end, width, 38.0],
                "Request Minecraft API approval",
                Action::ReviewApp,
                false,
            );
        }
        let (label, action) = if code.is_some() {
            ("Copy code and open browser", Action::LoginLink)
        } else if self.pending() {
            ("Restart browser sign-in", Action::SignIn)
        } else if self.signed_in {
            ("Switch Microsoft account", Action::SignIn)
        } else {
            ("Sign in with browser", Action::SignIn)
        };
        button(
            ui,
            targets,
            [body, footer, width, 42.0],
            label,
            action,
            true,
        );
        let (first_label, first_action) = if code.is_some() {
            ("Copy code", Action::CopyLoginCode)
        } else {
            ("Device code", Action::DeviceSignIn)
        };
        button(
            ui,
            targets,
            [body, secondary, half, 42.0],
            first_label,
            first_action,
            false,
        );
        let (second_label, second_action) = if self.pending() {
            ("Cancel", Action::CancelLogin)
        } else if self.profile.is_some() {
            ("Sign out", Action::SignOut)
        } else {
            ("Back", Action::Account)
        };
        button(
            ui,
            targets,
            [body + half + gap, secondary, half, 42.0],
            second_label,
            second_action,
            false,
        );
    }
}

impl Drop for Login {
    fn drop(&mut self) {
        if let Some(task) = &self.task {
            task.cancel();
        }
    }
}

fn paragraph(ui: &mut Ui, x: f32, y: f32, w: f32, text: &str, tone: u32, max_lines: usize) -> f32 {
    let limit = (w / 6.8).max(16.0) as usize;
    let mut line = String::new();
    let mut row = 0usize;
    for word in text.split_whitespace() {
        if !line.is_empty() && line.len() + word.len() + 1 > limit {
            ui.text_clipped(
                Face::Regular,
                12.5,
                x,
                y + row as f32 * 18.0,
                w,
                tone,
                &line,
            );
            row += 1;
            line.clear();
            if row >= max_lines {
                break;
            }
        }
        if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(word);
    }
    if row < max_lines && !line.is_empty() {
        ui.text_clipped(
            Face::Regular,
            12.5,
            x,
            y + row as f32 * 18.0,
            w,
            tone,
            &line,
        );
        row += 1;
    }
    y + row as f32 * 18.0
}
