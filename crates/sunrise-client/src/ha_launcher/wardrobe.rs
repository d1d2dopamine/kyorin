//! Thin native view over the shared account and wardrobe APIs.
use super::{
    login::Login,
    pages::{Action, button},
};
use crate::ha_launcher::client::{
    hud::rgba,
    skin_head::{self, HeadSkin},
    ui_theme::{Face, Ui},
};
use crate::ha_launcher::{
    account::{Accounts, Provider},
    skins::{
        self, Model, cloud,
        library::{Kind, Library},
        preview,
    },
};
use std::{
    path::{Path, PathBuf},
    sync::mpsc,
};

pub(super) enum CloudAction {
    Upload,
    Cape(usize),
}
pub(super) struct Wardrobe {
    pub root: PathBuf,
    default_skin: PathBuf,
    default_worker: Option<mpsc::Receiver<Result<Vec<u8>, String>>>,
    library: Library,
    key: String,
    provider: Option<Provider>,
    pub capes: bool,
    pub camera: preview::Camera,
    cache: cloud::Cache,
    pub view: [f32; 3],
    worker: Option<mpsc::Receiver<(String, Result<(cloud::Cache, bool), String>)>>,
    bitmap: Vec<([f32; 4], u32)>,
    rect: [f32; 4],
    fingers: std::collections::BTreeMap<u64, [f32; 2]>,
    note: String,
    damaged: bool,
    /// The account whose appearance is shown, used to key the head cache.
    name: String,
    /// Decoded head of the selected appearance, drawn by the launcher header.
    head: Option<HeadSkin>,
    pub selection_changed_at: Option<std::time::Instant>,
}
impl Wardrobe {
    pub fn new(home: &Path) -> Self {
        let root = home.join("wardrobe");
        let loaded = Library::load(&root);
        let damaged = loaded.is_err();
        let note = loaded.as_ref().err().cloned().unwrap_or_default();
        let mut value = Self {
            root,
            // Starling's prepared resources (the app's own files).
            default_skin: crate::ha_launcher::client::logging::private_home()
                .join("resources/assets/minecraft/textures/entity/player/wide/steve.png"),
            default_worker: None,
            library: loaded.unwrap_or_default(),
            key: String::new(),
            provider: None,
            capes: false,
            camera: Default::default(),
            cache: Default::default(),
            worker: None,
            bitmap: vec![],
            rect: [0.0; 4],
            view: [0.0; 3],
            fingers: Default::default(),
            note,
            damaged,
            name: String::new(),
            head: None,
            selection_changed_at: None,
        };
        value.ensure_default_skin();
        value.preview();
        value
    }
    // Fresh/older installations may not have vanilla player textures yet. Fetch
    // the official template once in the background; never ship Mojang's pixels.
    fn ensure_default_skin(&mut self) {
        if skins::read_file(&self.default_skin)
            .ok()
            .and_then(|b| skins::read_skin(&b).ok())
            .is_some()
        {
            return;
        }
        let cached = self.root.join("default-steve.png");
        if skins::read_file(&cached)
            .ok()
            .and_then(|b| skins::read_skin(&b).ok())
            .is_some()
        {
            self.default_skin = cached;
            return;
        }
        if self.default_worker.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.default_worker = Some(rx);
        std::thread::spawn(move || {
            use sha2::{Digest, Sha256};
            use std::io::Read;
            let result = (|| {
                let url = "https://assets.mojang.com/SkinTemplates/steve.png";
                let agent = crate::ha_launcher::proxy::agent(
                    ureq::AgentBuilder::new()
                        .timeout_connect(std::time::Duration::from_secs(10))
                        .timeout_read(std::time::Duration::from_secs(15)),
                    url,
                )
                .build();
                let mut bytes = Vec::new();
                agent
                    .get(url)
                    .call()
                    .map_err(|e| e.to_string())?
                    .into_reader()
                    .take(skins::MAX_IMPORT_BYTES as u64 + 1)
                    .read_to_end(&mut bytes)
                    .map_err(|e| e.to_string())?;
                skins::read_skin(&bytes)?;
                if format!("{:x}", Sha256::digest(&bytes))
                    != "4c7b0468044bfecacc43d00a3a69335a834b73937688292c20d3988cae58248d"
                {
                    return Err("Official default skin checksum mismatch".into());
                }
                Ok(bytes)
            })();
            let _ = tx.send(result);
        });
    }
    pub fn open(&mut self, offline: &str, client_id: &str) {
        self.ensure_default_skin();
        let account = Accounts::load().selected().cloned();
        let name = account
            .as_ref()
            .map(|a| a.name.clone())
            .unwrap_or_else(|| offline.to_owned());
        let key = account
            .as_ref()
            .map(|a| a.key())
            .unwrap_or_else(|| format!("offline:{}", offline.to_ascii_lowercase()));
        if self.key != key {
            // A previous provider's in-flight result must not delay this profile's cloud load.
            self.worker = None;
            self.fingers.clear();
            self.key = key.clone();
            self.provider = account.map(|a| a.provider);
            self.cache = Default::default();
            // The last head is on disk: show it on the first frame, then let
            // the local selection or cloud sync replace it.
            self.head = self.read_head(&key);
        }
        self.name = name;
        if let Some(head) = self.head {
            skin_head::remember(&self.name, head);
        }
        self.reload();
        if self.provider.is_some() && self.worker.is_none() {
            self.cloud(client_id, None);
        }
        self.preview();
    }
    pub fn reload(&mut self) {
        match Library::load(&self.root) {
            Ok(value) => {
                self.library = value;
                self.damaged = false;
                self.preview();
            }
            Err(error) => {
                self.damaged = true;
                self.note = error;
            }
        }
    }
    pub fn poll(&mut self) {
        if let Some(result) = self
            .default_worker
            .as_ref()
            .and_then(|rx| rx.try_recv().ok())
        {
            self.default_worker = None;
            match result {
                Ok(bytes) => {
                    let path = self.root.join("default-steve.png");
                    if std::fs::create_dir_all(&self.root)
                        .and_then(|_| std::fs::write(&path, bytes))
                        .is_ok()
                    {
                        self.default_skin = path;
                        self.preview();
                    }
                }
                Err(error) => log::warn!("Default skin unavailable: {error}"),
            }
        }
        if let Some((key, result)) = self.worker.as_ref().and_then(|r| r.try_recv().ok()) {
            self.worker = None;
            if key != self.key {
                return;
            }
            match result {
                Ok((cache, activated_cape)) => {
                    let selection = self.library.selections.entry(self.key.clone()).or_default();
                    if selection.skin.is_none() {
                        selection.model = if cache.slim {
                            Model::Slim
                        } else {
                            Model::Classic
                        };
                    }
                    if activated_cape {
                        selection.cape = None;
                        selection.hide_cape = false;
                        if let Err(error) = self.library.save(&self.root) {
                            self.note = error;
                            self.preview();
                            return;
                        }
                    }
                    self.cache = cache;
                    self.note =
                        "Cloud profile synchronized. Local overrides are kept separate.".into();
                    self.preview();
                }
                Err(error) => self.note = error,
            }
        }
    }
    fn kind(&self) -> Kind {
        if self.capes { Kind::Cape } else { Kind::Skin }
    }
    fn save(&mut self) {
        if let Err(error) = self.library.save(&self.root) {
            self.note = error;
        }
        self.preview();
    }
    pub fn select(&mut self, index: usize) {
        if self.damaged || crate::ha_launcher::documents::busy() {
            return;
        }
        if let Some(entry) = self.library.entries.get(index).cloned() {
            self.note = match self
                .library
                .select(&self.root, &self.key, &entry.id, entry.kind)
            {
                Ok(()) => "Applied locally. The account's cloud profile is unchanged.".into(),
                Err(error) => error,
            };
            self.selection_changed_at = Some(std::time::Instant::now());
            self.preview();
        }
    }
    pub fn import(&mut self) {
        if self.damaged {
            return;
        }
        self.note =
            match crate::ha_launcher::documents::begin_appearance(self.root.clone(), self.kind()) {
                Ok(()) => "Choose a PNG image in Android Files.".into(),
                Err(error) => error,
            };
    }
    pub fn use_cloud(&mut self) {
        if self.damaged || crate::ha_launcher::documents::busy() {
            return;
        }
        let selection = self.library.selections.entry(self.key.clone()).or_default();
        if self.capes {
            selection.cape = None;
            selection.hide_cape = false;
        } else {
            selection.skin = None;
        }
        self.note = if self.provider.is_some() {
            "Using the account's cloud appearance. No cloud changes were made."
        } else {
            "Local override cleared. Using the default appearance."
        }
        .into();
        self.save();
    }
    pub fn model(&mut self) {
        if self.damaged || crate::ha_launcher::documents::busy() {
            return;
        }
        let selection = self.library.selections.entry(self.key.clone()).or_default();
        selection.model = if selection.model == Model::Classic {
            Model::Slim
        } else {
            Model::Classic
        };
        self.save();
    }
    pub fn hide_cape(&mut self) {
        if self.damaged || crate::ha_launcher::documents::busy() {
            return;
        }
        let selection = self.library.selections.entry(self.key.clone()).or_default();
        selection.hide_cape = !selection.hide_cape;
        self.save();
    }
    pub fn cloud(&mut self, client_id: &str, action: Option<CloudAction>) {
        if self.worker.is_some() {
            return;
        }
        let Some(provider) = self.provider else {
            self.note = "Offline appearance is local to this installation.".into();
            return;
        };
        if provider == Provider::Ely && action.is_some() {
            self.note =
                "Ely.by cloud skins are managed at ely.by. Custom capes can be applied locally."
                    .into();
            if let Err(error) = crate::ha_launcher::platform::open_login_url("https://ely.by/skins")
            {
                self.note = error;
            }
            return;
        }
        let key = self.key.clone();
        let root = self.root.clone();
        let id = client_id.to_owned();
        let selection = self
            .library
            .selections
            .get(&key)
            .cloned()
            .unwrap_or_default();
        let cape = match &action {
            Some(CloudAction::Cape(index)) => {
                self.cache.snapshot.capes.get(*index).map(|c| c.id.clone())
            }
            _ => None,
        };
        if matches!(action, Some(CloudAction::Upload)) && selection.skin.is_none() {
            self.note = "Select a local skin before uploading to your Microsoft profile.".into();
            return;
        }
        if matches!(action, Some(CloudAction::Cape(_))) && cape.is_none() {
            return;
        }
        let (sender, receiver) = mpsc::channel();
        self.worker = Some(receiver);
        self.note = "Contacting account service...".into();
        std::thread::spawn(move || {
            let result = (|| {
                let (account, secrets) = Login::session(&id)?
                    .ok_or("Sign in before synchronizing your cloud appearance.")?;
                if account.key() != key {
                    return Err("The selected account changed. Open the gallery again.".into());
                }
                match action {
                    Some(CloudAction::Upload) => {
                        let path = Library::image(
                            &root,
                            selection.skin.as_deref().ok_or("Select a skin first.")?,
                        )?;
                        cloud::upload_skin(
                            &account,
                            &secrets,
                            &skins::read_file(&path)?,
                            selection.model,
                        )?;
                    }
                    Some(CloudAction::Cape(_)) => {
                        cloud::activate_cape(&account, &secrets, cape.as_deref())?
                    }
                    None => {}
                }
                cloud::fetch(&account, &secrets, &root)
                    .map(|cache| (cache, matches!(action, Some(CloudAction::Cape(_)))))
            })();
            let _ = sender.send((key, result));
        });
    }
    pub fn prepare_game(&mut self, offline: &str, game: &Path) -> Result<(), String> {
        let key = Accounts::load()
            .selected()
            .map(|a| a.key())
            .unwrap_or_else(|| format!("offline:{}", offline.to_ascii_lowercase()));
        let cloud = if key == self.key {
            self.cache
                .skin
                .as_deref()
                .map(|p| (p, self.cache.slim, self.cache.cape.as_deref()))
        } else {
            None
        };
        Library::load(&self.root)?.prepare_game(&self.root, &key, game, cloud)
    }
    fn head_path(&self, key: &str) -> PathBuf {
        let safe: String = key
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .take(96)
            .collect();
        self.root.join("heads").join(format!("{safe}.json"))
    }

    fn read_head(&self, key: &str) -> Option<HeadSkin> {
        let bytes = std::fs::read(self.head_path(key)).ok()?;
        serde_json::from_slice(&bytes).ok()
    }

    /// Keep the header head in memory and on disk, so the next launch paints
    /// the real face on its first frame without opening Skins first.
    fn set_head(&mut self, head: Option<HeadSkin>) {
        if self.head == head {
            return;
        }
        self.head = head;
        let Some(head) = head else {
            return;
        };
        if !self.name.is_empty() {
            skin_head::remember(&self.name, head);
        }
        if self.key.is_empty() {
            return;
        }
        let path = self.head_path(&self.key);
        if let Some(dir) = path.parent()
            && std::fs::create_dir_all(dir).is_err()
        {
            return;
        }
        if let Ok(bytes) = serde_json::to_vec(&head) {
            let _ = std::fs::write(path, bytes);
        }
    }

    pub fn preview(&mut self) {
        let selection = self
            .library
            .selections
            .get(&self.key)
            .cloned()
            .unwrap_or_default();
        let root = self.root.clone();
        let path =
            |id: &Option<String>| id.as_deref().and_then(|id| Library::image(&root, id).ok());
        let chosen = path(&selection.skin)
            .or_else(|| self.cache.skin.clone())
            .and_then(|p| skins::read_file(&p).ok())
            .and_then(|b| skins::read_skin(&b).ok());
        let skin = chosen.clone().or_else(|| {
            let bytes = skins::read_file(&self.default_skin).ok()?;
            skins::read_skin(&bytes).ok()
        });
        let Some(skin) = skin else {
            // Do not present a gray checkerboard as the player's default skin.
            self.bitmap.clear();
            return;
        };
        // A real selection owns the head; with none, keep the cached cloud
        // head until the cloud fetch answers, rather than flashing Steve.
        if let Some(image) = &chosen {
            self.set_head(skin_head::from_rgba(
                image.width(),
                image.height(),
                image.as_raw(),
            ));
        } else if self.head.is_none() {
            self.set_head(skin_head::from_rgba(
                skin.width(),
                skin.height(),
                skin.as_raw(),
            ));
        }
        let cape = if selection.hide_cape {
            None
        } else {
            path(&selection.cape)
                .or_else(|| self.cache.cape.clone())
                .and_then(|p| skins::read_file(&p).ok())
                .and_then(|b| skins::read_cape(&b).ok())
        };
        let model = selection.model;
        let image = preview::render(&skin, cape.as_ref(), model, self.camera, [160, 200]);
        self.bitmap.clear();
        for y in 0..image.height() {
            let mut x = 0;
            while x < image.width() {
                let color = image.get_pixel(x, y).0;
                let start = x;
                x += 1;
                while x < image.width() && image.get_pixel(x, y).0 == color {
                    x += 1;
                }
                if color[3] > 0 {
                    self.bitmap.push((
                        [start as f32, y as f32, (x - start) as f32, 1.0],
                        rgba(color[0], color[1], color[2], color[3]),
                    ));
                }
            }
        }
    }
    pub fn is_animating(&self) -> bool {
        let now = std::time::Instant::now();
        self.worker.is_some()
            || crate::ha_launcher::documents::busy()
            || (!crate::ha_launcher::client::ui_theme::motion::reduced_motion()
                && self
                    .selection_changed_at
                    .is_some_and(|t| now.duration_since(t).as_secs_f32() < 0.18))
    }

    pub fn set_tab(&mut self, capes: bool) {
        if self.capes != capes {
            self.capes = capes;
            // Orient camera to showcase the back when switching to Capes, or front when switching to Skins
            if capes && (self.camera.yaw < 70.0 || self.camera.yaw > 290.0) {
                self.camera.yaw = 155.0;
                self.camera.pitch = -6.0;
            } else if !capes && (self.camera.yaw >= 90.0 && self.camera.yaw <= 270.0) {
                self.camera.yaw = 335.0;
                self.camera.pitch = -8.0;
            }
            self.preview();
        }
    }

    pub fn cancel_gesture(&mut self) {
        self.fingers.clear();
    }

    pub fn gesture(&mut self, touch: &winit::event::Touch, density: f32) -> bool {
        use winit::event::TouchPhase;
        let point = [
            touch.location.x as f32 / density,
            touch.location.y as f32 / density,
        ];
        if touch.phase == TouchPhase::Started {
            let [x, y, w, h] = self.rect;
            if point[0] >= x && point[0] < x + w && point[1] >= y && point[1] < y + h {
                self.fingers.insert(touch.id, point);
                return true;
            }
            return false;
        }
        let Some(old) = self.fingers.get(&touch.id).copied() else {
            return false;
        };
        if matches!(touch.phase, TouchPhase::Ended | TouchPhase::Cancelled) {
            self.fingers.remove(&touch.id);
            return true;
        }
        if let Some(other) = self
            .fingers
            .iter()
            .find_map(|(id, p)| (*id != touch.id).then_some(*p))
        {
            let distance =
                |p: [f32; 2]| ((p[0] - other[0]).powi(2) + (p[1] - other[1]).powi(2)).sqrt();
            let before = distance(old);
            if before > 1.0 {
                self.camera.zoom(distance(point) / before);
            }
        } else {
            // Horizontal & vertical drag matches user finger direction in both front and back views
            self.camera.drag(point[0] - old[0], point[1] - old[1]);
        }
        self.fingers.insert(touch.id, point);
        self.preview();
        true
    }

    pub fn draw(
        &mut self,
        ui: &mut Ui,
        targets: &mut Vec<([f32; 4], Action)>,
        list_targets: &mut Vec<([f32; 4], Action)>,
        scroll: f32,
        x: f32,
        w: f32,
        top: f32,
    ) {
        use crate::ha_launcher::client::ui_theme::{Icon, active_theme, motion};
        let theme = active_theme();
        let now = std::time::Instant::now();
        let wide = w >= 470.0 || ui.h < 482.0;
        let bottom = ui.h - if self.note.is_empty() { 8.0 } else { 42.0 };
        let count = |kind| {
            self.library
                .entries
                .iter()
                .filter(|e| e.kind == kind)
                .count()
        };
        let capes = count(Kind::Cape)
            + if self.provider.is_some() {
                self.cache.snapshot.capes.len()
            } else {
                0
            };
        let tabs_w = if w >= 550.0 { 286.0 } else { w };
        if w >= 550.0 {
            ui.text(
                Face::SemiBold,
                20.0,
                x,
                top + 5.0,
                theme.text_primary,
                "Appearance",
            );
        }
        let half = tabs_w * 0.5;
        for (i, (name, cape)) in [
            (format!("Skins ({})", count(Kind::Skin)), false),
            (format!("Capes ({capes})"), true),
        ]
        .into_iter()
        .enumerate()
        {
            let tx = x + w - tabs_w + i as f32 * half;
            let rect = [tx, top, half, 40.0];
            let active = self.capes == cape;
            ui.centered_fit(
                Face::Medium,
                14.0,
                rect,
                if active {
                    theme.text_primary
                } else {
                    theme.text_muted
                },
                &name,
            );
            ui.fill(
                tx,
                top + 39.0,
                half,
                if active { 2.0 } else { 1.0 },
                if active { theme.accent } else { theme.border },
            );
            targets.push((rect, Action::WardrobeKind(cape)));
        }
        let selection = self
            .library
            .selections
            .get(&self.key)
            .cloned()
            .unwrap_or_default();
        let selected = if self.capes {
            selection.cape.as_deref()
        } else {
            selection.skin.as_deref()
        };
        let preview_y = top + 48.0;
        let pw = if wide { (w * 0.38).min(256.0) } else { w };
        let ph = if wide {
            (bottom - preview_y - 46.0).clamp(58.0, 330.0)
        } else {
            (bottom - preview_y - 214.0).clamp(90.0, 236.0)
        };
        let center = x + pw * 0.5;
        // The rotation controls sit beside the model, outside the camera gesture area.
        let orbit = pw >= 128.0;
        let side = if orbit { 40.0 } else { 0.0 };
        let dock = if orbit { 0.0 } else { 36.0 };
        self.rect = [x + side, preview_y, pw - 2.0 * side, ph - dock];
        let pop = if motion::reduced_motion() {
            1.0
        } else {
            0.98 + 0.02
                * motion::ease_out_cubic(motion::progress(self.selection_changed_at, now, 0.18))
        };
        let scale = ((self.rect[2] / 160.0).min(self.rect[3] / 200.0)) * pop;
        let ox = center - 80.0 * scale;
        let oy = preview_y + (self.rect[3] - 200.0 * scale) * 0.5;
        if self.bitmap.is_empty() {
            ui.centered_fit(
                Face::Regular,
                12.0,
                self.rect,
                theme.text_muted,
                if self.default_worker.is_some() {
                    "Loading..."
                } else {
                    "No preview"
                },
            );
        } else {
            for ([bx, by, bw, bh], col) in &self.bitmap {
                ui.fill(
                    ox + bx * scale,
                    oy + by * scale,
                    bw * scale,
                    bh * scale,
                    *col,
                );
            }
        }
        for (i, (label, action)) in [
            ("<", Action::WardrobeRotate(-1)),
            (">", Action::WardrobeRotate(1)),
        ]
        .into_iter()
        .enumerate()
        {
            let rect = if orbit {
                [
                    x + i as f32 * (pw - 40.0),
                    preview_y + (ph - 40.0) * 0.5,
                    40.0,
                    40.0,
                ]
            } else {
                [
                    x + i as f32 * (pw + 4.0) * 0.5,
                    preview_y + ph - dock,
                    (pw - 4.0) * 0.5,
                    dock,
                ]
            };
            button(ui, targets, rect, label, action, false);
        }
        let (label, action) = if self.capes {
            (
                if selection.hide_cape {
                    "Show cape"
                } else {
                    "Hide cape"
                },
                Action::WardrobeHideCape,
            )
        } else {
            (
                if selection.model == Model::Slim {
                    "Slim arms"
                } else {
                    "Classic arms"
                },
                Action::WardrobeModel,
            )
        };
        button(
            ui,
            targets,
            [x, preview_y + ph + 6.0, pw, 40.0],
            label,
            action,
            false,
        );

        let lx = if wide { x + pw + 12.0 } else { x };
        let lw = x + w - lx;
        let header = if wide {
            preview_y
        } else {
            preview_y + ph + 58.0
        };
        let import_w = (lw * 0.42).clamp(65.0, 110.0);
        let title = self
            .library
            .entries
            .iter()
            .find(|e| Some(e.id.as_str()) == selected && e.kind == self.kind())
            .map(|e| e.title.as_str())
            .unwrap_or_else(|| {
                if self.capes {
                    if selection.hide_cape {
                        "Hidden"
                    } else {
                        self.cache
                            .snapshot
                            .capes
                            .iter()
                            .find(|c| c.active)
                            .map_or("No cape", |c| c.title.as_str())
                    }
                } else if self.provider.is_some() {
                    &self.name
                } else {
                    "Default skin"
                }
            });
        let info = if self.worker.is_some() {
            "Syncing..."
        } else if crate::ha_launcher::documents::busy() {
            "Choosing file..."
        } else if self.capes {
            "64×32 PNG"
        } else {
            "64×64 PNG"
        };
        let info_w = lw - import_w - 8.0;
        ui.text_clipped(
            Face::Medium,
            14.0,
            lx,
            header,
            info_w,
            theme.text_primary,
            title,
        );
        ui.text_clipped(
            Face::Regular,
            12.0,
            lx,
            header + 20.0,
            info_w,
            theme.text_muted,
            info,
        );
        button(
            ui,
            targets,
            [lx + lw - import_w, header, import_w, 40.0],
            "Import",
            Action::WardrobeImport,
            true,
        );
        let list_start = header + 46.0;
        let mut row = list_start - scroll;
        ui.set_clip(Some([lx, list_start, lw, (bottom - list_start).max(1.0)]));
        let mut gallery_item =
            |row: f32, title: &str, source: &str, active: bool, action: Action| {
                let rect = [lx, row, lw, 48.0];
                list_targets.push((rect, action));
                if let Some(hit) = ui.clip_rect(rect) {
                    if ui.pressed == Some(hit) {
                        ui.fill(lx, row, lw, 48.0, theme.surface_bright);
                    }
                    ui.fill(lx, row, lw, 1.0, theme.border);
                    ui.text_clipped(
                        Face::Medium,
                        14.0,
                        lx,
                        row + 4.0,
                        lw - 26.0,
                        theme.text_primary,
                        title,
                    );
                    ui.text_clipped(
                        Face::Regular,
                        12.0,
                        lx,
                        row + 24.0,
                        lw - 26.0,
                        theme.text_muted,
                        source,
                    );
                    if active {
                        ui.icon(
                            Icon::Check,
                            lx + lw - 20.0,
                            row + 15.0,
                            18.0,
                            theme.text_primary,
                        );
                    }
                    targets.push((hit, action));
                }
            };
        if self.capes && self.provider.is_some() {
            for (index, cape) in self.cache.snapshot.capes.iter().enumerate() {
                let active = cape.active && selected.is_none() && !selection.hide_cape;
                gallery_item(
                    row,
                    &cape.title,
                    "Account",
                    active,
                    Action::WardrobeActivateCape(index),
                );
                row += 48.0;
            }
        }
        for (index, entry) in self
            .library
            .entries
            .iter()
            .enumerate()
            .filter(|(_, e)| e.kind == self.kind())
        {
            let active =
                selected == Some(entry.id.as_str()) && !(self.capes && selection.hide_cape);
            gallery_item(
                row,
                &entry.title,
                "On this device",
                active,
                Action::WardrobeSelect(index),
            );
            row += 48.0;
        }
        let empty = if self.capes {
            capes == 0
        } else {
            count(Kind::Skin) == 0
        };
        if empty {
            ui.text_clipped(
                Face::Regular,
                13.0,
                lx,
                row + 10.0,
                lw,
                theme.text_muted,
                if self.capes {
                    "No custom capes"
                } else {
                    "No custom skins"
                },
            );
            row += 44.0;
        }
        let mut gallery_button = |text: &str, action: Action| {
            let rect = [lx, row, lw, 40.0];
            list_targets.push((rect, action));
            if ui.clip_rect(rect).is_some() {
                button(ui, targets, rect, text, action, false);
            }
            row += 46.0;
        };
        if self.provider.is_none() {
            gallery_button(
                if self.capes {
                    "Remove local cape"
                } else {
                    "Use default skin"
                },
                Action::WardrobeUseCloud,
            );
        } else {
            gallery_button("Use account appearance", Action::WardrobeUseCloud);
            gallery_button(
                if self.worker.is_some() {
                    "Syncing..."
                } else {
                    "Refresh account"
                },
                Action::WardrobeCloud,
            );
            if !self.capes {
                gallery_button(
                    if self.provider == Some(Provider::Microsoft) {
                        "Upload to Microsoft"
                    } else {
                        "Manage on Ely.by"
                    },
                    Action::WardrobeUpload,
                );
            }
        }
        ui.set_clip(None);
        self.view = [list_start, bottom, (row + scroll - bottom).max(0.0)];
        if !self.note.is_empty() {
            ui.text_clipped(
                Face::Regular,
                12.5,
                x,
                bottom + 8.0,
                w,
                if self.damaged {
                    theme.danger
                } else {
                    theme.text_muted
                },
                &self.note,
            );
        }
    }
}
