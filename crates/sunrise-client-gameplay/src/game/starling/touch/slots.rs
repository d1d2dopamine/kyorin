//! Bedrock's touch inventory on the screens with slots, made of the clicks a mouse makes there (so
//! a server sees vanilla's): a tap picks a stack, framed, its tooltip beside the window; a tap on
//! another slot moves it there (onto the same item as much as fits, onto another item the two
//! swap); a finger held on a stack picks half of it, shown by a bar on the slot; a second quick
//! tap on the picked stack sends it to the other side (Shift-click); a tap outside the window
//! throws it. In creative an item of the tabs taps into a slot as a full stack, and a stack
//! tapped or let go on the Destroy Item slot is destroyed, on a tab's grid of items goes back to
//! the tab. With a stack picked (or a finger still on the half it held), a finger drawn across
//! slots shares it out among them, as the mouse's drag does (QUICK_CRAFT). Stacks slide to where
//! they went, and a finger on a slot's frame or just past it still means that slot. A finger
//! dragged across the player turns it round. A finger that moves from a slot (nothing picked)
//! scrolls or drags as the pointer does elsewhere.
use super::super::input_trace::InputOrigin;
use super::super::{Screen, event_loop::EventLoopCtl};
use std::time::{Duration, Instant};
use sunrise_client::{
    creative::Creative,
    hud::{HudAtlas, HudBatch, rgba},
    items::ItemStack,
};
use winit::{
    dpi::PhysicalPosition,
    event::{DeviceId, ElementState, MouseButton, Touch, TouchPhase, WindowEvent},
    keyboard::KeyCode,
    window::WindowId,
};

/// How long a finger rests on a stack to pick half of it.
const HOLD: Duration = Duration::from_millis(240);
/// A second tap on the picked stack this soon sends it across.
const DOUBLE_TAP: Duration = Duration::from_millis(400);
/// How long a moved stack takes to slide to its slot.
const SLIDE: Duration = Duration::from_millis(140);
/// How far from a slot's middle a finger still means it: half its 18-pixel cell and 4 beyond.
const REACH: f32 = 13.0;
/// Degrees the player turns for each GUI pixel a finger drags across it.
const TURN: f32 = 2.5;

/// Delay before holding -1 / +1 starts repeating, and interval between repeat steps.
const REPEAT_DELAY: Duration = Duration::from_millis(280);
const REPEAT_STEP: Duration = Duration::from_millis(85);
/// Width of the vanilla-styled mobile quick-action panel beside containers (GUI pixels).
const PANEL_W: f32 = 78.0;
const PANEL_GAP: f32 = 6.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PanelAction {
    ToggleQuickMove,
    DepositMatching,
    Sort,
    CraftMax,
    Dec,
    Half,
    Inc,
    TogglePlaceOne,
    QuickMovePicked,
    Back,
    Drop,
}

struct PanelHold {
    finger: u64,
    action: PanelAction,
    started: Instant,
    last_step: Instant,
}

#[derive(Default)]
pub(super) struct SlotTouch {
    /// The finger on a slot (or outside the window with a stack picked), not yet lifted or moved.
    down: Option<Down>,
    picked: Option<Picked>,
    /// Stacks sliding to the slots they went to.
    slides: Vec<Slide>,
    /// The finger turning the player, and where it was last (window pixels).
    turning: Option<(u64, f64)>,
    /// The finger drawing the pick across slots.
    spread: Option<Spread>,
    /// How far the player was turned, in degrees.
    spin: f32,
    /// Quick-transfer mode when no stack is picked: every tap Shift-clicks the slot.
    quick_move: bool,
    /// Single-item placement mode (mobile equivalent of PC Right-Click): each tap places 1 item.
    place_one: bool,
    /// Active finger holding a panel button (for repeat on -1 / +1).
    panel_hold: Option<PanelHold>,
    /// Briefly lights the panel button that was just tapped.
    panel_lit: Option<(PanelAction, Instant)>,
}

struct Slide {
    /// What the slot it goes to holds once it lands.
    stack: ItemStack,
    from: usize,
    to: usize,
    at: Instant,
}

/// A finger drawn across slots with a stack picked: the slots it crossed, in order, which share
/// the stack out once it lifts.
struct Spread {
    finger: u64,
    slots: Vec<usize>,
}

struct Down {
    /// Where it landed, to hand it to the pointer if it moves.
    touch: Touch,
    /// None: outside the window.
    slot: Option<usize>,
    at: Instant,
    /// The hold already picked half of the stack.
    held: bool,
}

#[derive(Clone, Copy)]
struct Picked {
    slot: usize,
    half: bool,
    /// Exact number of items chosen via the mobile split panel (`None` = full or `half`).
    amount: Option<u32>,
    at: Instant,
}

impl Picked {
    fn selected_count(self, stack_count: u32) -> u32 {
        let total = stack_count.max(1);
        if let Some(n) = self.amount {
            n.clamp(1, total)
        } else if self.half {
            total.div_ceil(2).max(1)
        } else {
            total
        }
    }
}

impl crate::game::ClientGame<'_> {
    /// The screens whose slots the fingers work as Bedrock's.
    fn slot_touch_screen(&self) -> bool {
        matches!(self.client.screen, Screen::Inventory | Screen::Creative)
            && self.client.title.0.is_none()
            && self.carried.is_none()
            && self.has_touch()
    }

    /// Suppresses vanilla's cursor-hover purple slot tooltip during direct touch so scrolling
    /// in Creative, chests, and inventories never pops up stray hover tooltips.
    pub(in crate::game) fn touch_suppresses_hover_tooltip(&self) -> bool {
        #[cfg(target_os = "android")]
        if self.client.mobile.ui.virtual_mouse {
            return false;
        }
        self.has_touch() && self.carried.is_none()
    }

    fn touch_gui_batch(&self) -> HudBatch {
        self.interface_batch(self.touch_size())
    }

    /// The slot under a window position, and whether it is outside the window.
    fn slot_touch_at(&mut self, p: PhysicalPosition<f64>) -> (Option<usize>, bool) {
        let batch = self.touch_gui_batch();
        let gui = self.interface_point([p.x as f32, p.y as f32], batch.scale);
        if self.client.touch.slots.spread.is_none() {
            self.bedrock_side(gui.0, batch.width);
        }
        let slot = self
            .slot_at(&batch, gui.0, gui.1)
            .or_else(|| self.touch_slot_near(&batch, gui));
        let cursor = std::mem::replace(&mut self.client.cursor, gui);
        let outside = slot.is_none() && self.clicked_outside(&batch);
        self.client.cursor = cursor;
        (slot, outside)
    }

    /// Whether a window position is on the player shown in the inventory (its box in the survival
    /// inventory, in the creative screen's inventory tab).
    fn touch_on_player(&self, p: PhysicalPosition<f64>) -> bool {
        let batch = self.touch_gui_batch();
        let (x, y) = self.interface_point([p.x as f32, p.y as f32], batch.scale);
        let (ox, oy) = self.inventory_origin(&batch);
        let [x0, y0, x1, y1] = if self.creative_inventory_open() {
            [73.0, 6.0, 105.0, 49.0]
        } else if self.client.screen == Screen::Inventory
            && self.container.is_none()
            && self.station.is_none()
            && self.craft_size != 3
            && !self.mount_active()
        {
            [26.0, 8.0, 75.0, 78.0]
        } else {
            return false;
        };
        (ox + x0..ox + x1).contains(&x) && (oy + y0..oy + y1).contains(&y)
    }

    /// How far a finger turned the inventory's player, in degrees, while using direct touch.
    /// Virtual Mouse uses the same cursor-following preview as a physical mouse.
    pub(in crate::game) fn player_spin(&self) -> Option<f32> {
        #[cfg(target_os = "android")]
        if self.client.mobile.ui.virtual_mouse {
            return None;
        }
        self.has_touch().then_some(self.client.touch.slots.spin)
    }

    /// The slot whose cell holds `gui` (its frame, a little past it), the nearest if two do.
    fn touch_slot_near(&self, batch: &HudBatch, gui: (f32, f32)) -> Option<usize> {
        let (ox, oy) = self.inventory_origin(batch);
        self.slots()
            .into_iter()
            .map(|i| {
                let (sx, sy) = self.slot_position(i);
                (i, ox + sx + 8.0 - gui.0, oy + sy + 8.0 - gui.1)
            })
            .filter(|&(_, dx, dy)| dx.abs() <= REACH && dy.abs() <= REACH)
            .min_by(|a, b| (a.1 * a.1 + a.2 * a.2).total_cmp(&(b.1 * b.1 + b.2 * b.2)))
            .map(|(i, ..)| i)
    }

    fn touch_has_stack(&mut self, slot: usize) -> bool {
        self.touch_stack(slot).is_some()
    }

    /// The stack a slot shows: a creative tab's display slots show the tab's list.
    fn touch_stack(&mut self, slot: usize) -> Option<ItemStack> {
        self.bedrock_for_slot(slot);
        if !self.touch_display_slot(slot) {
            return self.slot_view(slot);
        }
        let first = self.client.creative_screen.0.first_row(&self.pack.names);
        let items = self.client.creative_screen.0.items(&self.pack.names);
        items.get(first * 9 + slot - Creative::DISPLAY).cloned()
    }

    /// A finger on a screen with slots: true when it is the touch inventory's (the pointer then
    /// leaves it alone).
    pub(in crate::game) fn slot_touch_event(
        &mut self,
        event_loop: &dyn EventLoopCtl,
        id: WindowId,
        t: &Touch,
    ) -> bool {
        // A slot drag can hand its finger to the list pointer; that pointer
        // retains ownership through the matching release.
        if self.client.touch.pointer.owns(t.id) {
            let layout = self.touch_layout();
            let slop = sunrise_client::touch::slop(layout.width, layout.height);
            let mut scrolled = false;
            for event in self.client.touch.pointer.event(t, slop, Instant::now()) {
                if matches!(event, WindowEvent::MouseWheel { .. }) {
                    scrolled = true;
                }
                self.handle_window_event(event_loop, id, event, InputOrigin::User);
            }
            if scrolled || matches!(t.phase, TouchPhase::Ended | TouchPhase::Cancelled) {
                self.touch_unhover(event_loop, id, t.device_id);
            }
            return true;
        }
        if !self.slot_touch_screen() {
            self.client.touch.slots = SlotTouch::default();
            return false;
        }
        if let Some(hold) = &self.client.touch.slots.panel_hold
            && hold.finger == t.id
        {
            if matches!(t.phase, TouchPhase::Ended | TouchPhase::Cancelled) {
                self.client.touch.slots.panel_hold = None;
            }
            return true;
        }
        if let Some((finger, last)) = self.client.touch.slots.turning
            && finger == t.id
        {
            let scale = f64::from(self.touch_gui_batch().scale);
            // A rightward drag lowers the yaw (`mob_preview` adds the spin to the body's yaw), so
            // the model's front follows the finger, as the cursor turns it on desktop.
            self.client.touch.slots.spin -= ((t.location.x - last) / scale) as f32 * TURN;
            self.client.touch.slots.turning = match t.phase {
                TouchPhase::Ended | TouchPhase::Cancelled => None,
                _ => Some((finger, t.location.x)),
            };
            return true;
        }
        match t.phase {
            TouchPhase::Started => {
                if let Some(action) = self.slot_panel_hit(t.location) {
                    let now = Instant::now();
                    self.slot_panel_trigger(event_loop, id, t.device_id, action);
                    if matches!(action, PanelAction::Dec | PanelAction::Inc) {
                        self.client.touch.slots.panel_hold = Some(PanelHold {
                            finger: t.id,
                            action,
                            started: now,
                            last_step: now,
                        });
                    }
                    return true;
                }
                if self.client.touch.slots.down.is_some()
                    || self.client.touch.slots.turning.is_some()
                    || self.client.touch.slots.spread.is_some()
                {
                    return true;
                }
                let batch = self.touch_gui_batch();
                let (x, _) =
                    self.interface_point([t.location.x as f32, t.location.y as f32], batch.scale);
                self.bedrock_side(x, batch.width);
                if self.touch_on_player(t.location) {
                    self.client.touch.slots.turning = Some((t.id, t.location.x));
                    return true;
                }
                let (slot, outside) = self.slot_touch_at(t.location);
                let picked = self.client.touch.slots.picked.is_some();
                // With a stack picked, the creative screen's Destroy Item slot and a tab's grid
                // of items off its cells take a tap as outside the window does.
                let target = slot.is_some()
                    || (picked && (outside || self.touch_drop_at(t.location).is_some()));
                if !target {
                    // A button, a tab, the recipe book: the pointer's, and the pick is dropped.
                    if picked {
                        self.touch_unpick(event_loop, id, t.device_id);
                    }
                    return false;
                }
                self.client.touch.slots.down = Some(Down {
                    touch: *t,
                    slot,
                    at: Instant::now(),
                    held: false,
                });
                true
            }
            TouchPhase::Moved => {
                if let Some(spread) = &self.client.touch.slots.spread {
                    if spread.finger == t.id {
                        self.touch_spread_over(t.location);
                    }
                    return true;
                }
                let Some(down) = &self.client.touch.slots.down else {
                    return false;
                };
                if down.touch.id != t.id {
                    return true;
                }
                let layout = self.touch_layout();
                let slop = sunrise_client::touch::slop(layout.width, layout.height);
                let (dx, dy) = (
                    t.location.x - down.touch.location.x,
                    t.location.y - down.touch.location.y,
                );
                if (dx * dx + dy * dy).sqrt() < f64::from(slop) {
                    return true;
                }
                // From a slot with a stack picked (or the half the finger held): drawn across
                // slots, which share it out. A tab's items still scroll under a finger.
                if self.client.touch.slots.picked.is_some()
                    && let Some(slot) = down.slot
                    && !self.touch_display_slot(slot)
                {
                    let finger = down.touch.id;
                    self.client.touch.slots.down = None;
                    self.client.touch.slots.spread = Some(Spread {
                        finger,
                        slots: Vec::new(),
                    });
                    self.touch_spread_add(slot);
                    self.touch_spread_over(t.location);
                    return true;
                }
                if down.held {
                    return true;
                }
                // It moves: the pointer's from where it landed (a list scrolls, a scrollbar
                // drags).
                let start = self.client.touch.slots.down.take().expect("down").touch;
                let gui_scale = self.touch_gui_batch().scale;
                self.client.touch.pointer.set_gui_scale(
                    gui_scale,
                    self.client.settings.mouse_wheel_sensitivity as f32,
                );
                let now = Instant::now();
                let mut events = self.client.touch.pointer.event(&start, slop, now);
                events.extend(self.client.touch.pointer.event(t, slop, now));
                let mut scrolled = false;
                for mouse in events {
                    if matches!(mouse, WindowEvent::MouseWheel { .. }) {
                        scrolled = true;
                    }
                    self.handle_window_event(event_loop, id, mouse, InputOrigin::User);
                }
                if scrolled {
                    self.client.touch.slots.picked = None;
                    self.touch_unhover(event_loop, id, t.device_id);
                }
                true
            }
            TouchPhase::Ended | TouchPhase::Cancelled => {
                if let Some(spread) = self.client.touch.slots.spread.take_if(|s| s.finger == t.id) {
                    if t.phase == TouchPhase::Ended {
                        self.touch_spread_end(
                            event_loop,
                            id,
                            t.device_id,
                            spread.slots,
                            t.location,
                        );
                    }
                    return true;
                }
                let Some(down) = self.client.touch.slots.down.take_if(|d| d.touch.id == t.id)
                else {
                    return self.client.touch.slots.down.is_some();
                };
                if t.phase == TouchPhase::Ended && !down.held {
                    // Off the slots the tap is where the finger landed, the place it was judged.
                    let at = match down.slot {
                        Some(_) => t.location,
                        None => down.touch.location,
                    };
                    self.touch_slot_tap(event_loop, id, t.device_id, down.slot, at);
                }
                true
            }
        }
    }

    /// Once a frame: a finger resting on a stack picks half of it.
    pub(in crate::game) fn slot_touch_frame(
        &mut self,
        event_loop: &dyn EventLoopCtl,
        id: WindowId,
    ) {
        if !self.slot_touch_screen() {
            self.client.touch.slots = SlotTouch::default();
            return;
        }
        if let Some(action) = self.client.touch.slots.panel_hold.as_mut().and_then(|hold| {
            let now = Instant::now();
            if now.duration_since(hold.started) >= REPEAT_DELAY
                && now.duration_since(hold.last_step) >= REPEAT_STEP
            {
                hold.last_step = now;
                Some(hold.action)
            } else {
                None
            }
        }) {
            self.slot_panel_step(action);
        }
        let Some(down) = &self.client.touch.slots.down else {
            return;
        };
        let (Some(slot), false, device) = (down.slot, down.held, down.touch.device_id) else {
            return;
        };
        if down.at.elapsed() < HOLD || self.touch_display_slot(slot) || !self.touch_has_stack(slot)
        {
            return;
        }
        if let Some(down) = &mut self.client.touch.slots.down {
            down.held = true;
        }
        self.touch_pick(event_loop, id, device, slot, true);
        self.touch_vibrate(super::SPLIT_BUZZ);
    }

    /// A tap at `at`: on a slot (`Some`), or outside the window, on the Destroy Item slot or on a
    /// tab's grid of items off its cells.
    fn touch_slot_tap(
        &mut self,
        event_loop: &dyn EventLoopCtl,
        id: WindowId,
        device: DeviceId,
        slot: Option<usize>,
        at: PhysicalPosition<f64>,
    ) {
        let picked = self.client.touch.slots.picked;
        match (picked, slot) {
            (None, Some(slot)) => {
                if self.touch_has_stack(slot) {
                    if self.client.touch.slots.quick_move && !self.touch_display_slot(slot) {
                        let before = self.touch_contents();
                        self.touch_slot_click(
                            event_loop,
                            id,
                            device,
                            slot,
                            MouseButton::Left,
                            true,
                        );
                        self.touch_slide(&before, slot);
                        self.touch_vibrate(8);
                    } else {
                        self.touch_pick(event_loop, id, device, slot, false);
                    }
                }
            }
            (None, None) => {}
            (Some(p), None) => {
                // A mouse carrying it clicks there: out of the window it is thrown, on the
                // Destroy Item slot it is destroyed, on a tab's grid of items it goes back to the
                // tab. What the hand still holds goes back where the pick was.
                let at = self.touch_drop_at(at).unwrap_or(at);
                let want = self
                    .touch_stack(p.slot)
                    .map_or(1, |s| p.selected_count(s.count));
                self.touch_grab_exact(event_loop, id, device, p, want);
                self.touch_click_at(event_loop, id, device, at, MouseButton::Left, false);
                self.touch_put_back(event_loop, id, device, p);
                self.touch_unpick(event_loop, id, device);
            }
            (Some(p), Some(slot)) if slot == p.slot => {
                if !p.half
                    && p.amount.is_none()
                    && p.at.elapsed() < DOUBLE_TAP
                    && !self.touch_display_slot(slot)
                {
                    let before = self.touch_contents();
                    self.touch_slot_click(event_loop, id, device, slot, MouseButton::Left, true);
                    self.touch_slide(&before, p.slot);
                }
                self.touch_unpick(event_loop, id, device);
            }
            (Some(p), Some(slot)) => {
                let before = self.touch_contents();
                let swapping_different = !self.touch_display_slot(p.slot)
                    && self.slot_view(p.slot).zip(self.slot_view(slot)).is_some_and(
                        |(a, b)| a.item != b.item || a.extra != b.extra,
                    );
                if self.client.touch.slots.place_one
                    && !self.touch_display_slot(p.slot)
                    && !swapping_different
                {
                    self.touch_transfer_exact(event_loop, id, device, p, slot, 1);
                    self.touch_slide(&before, p.slot);
                    if let Some(rem) = self.slot_view(p.slot) {
                        if let Some(picked) = &mut self.client.touch.slots.picked {
                            if let Some(a) = picked.amount {
                                picked.amount = Some(a.saturating_sub(1).max(1).min(rem.count));
                            }
                            picked.half = false;
                        }
                    } else {
                        self.touch_unpick(event_loop, id, device);
                    }
                } else {
                    let want = self
                        .touch_stack(p.slot)
                        .map_or(1, |s| p.selected_count(s.count));
                    self.touch_transfer_exact(event_loop, id, device, p, slot, want);
                    self.touch_slide(&before, p.slot);
                    self.touch_unpick(event_loop, id, device);
                }
            }
        }
    }

    /// The slot under a finger drawing the pick across slots joins them.
    fn touch_spread_over(&mut self, at: PhysicalPosition<f64>) {
        if let (Some(slot), _) = self.slot_touch_at(at) {
            self.touch_spread_add(slot);
        }
    }

    /// Slot `slot` joins the slots the pick is shared out among: not the pick's own, a tab's
    /// display slot or a crafting result (200).
    fn touch_spread_add(&mut self, slot: usize) {
        let Some(p) = self.client.touch.slots.picked else {
            return;
        };
        if slot == p.slot || slot == 200 || self.touch_display_slot(slot) {
            return;
        }
        if let Some(spread) = &mut self.client.touch.slots.spread
            && !spread.slots.contains(&slot)
        {
            spread.slots.push(slot);
        }
    }

    /// The finger drawn across `slots` lifted at `at`: the pick shared out among them, as the
    /// mouse's drag does it (pressed on the first, moved over the rest, let go), what the hand
    /// keeps going back where the pick was. Across one slot it is a tap there.
    fn touch_spread_end(
        &mut self,
        event_loop: &dyn EventLoopCtl,
        id: WindowId,
        device: DeviceId,
        slots: Vec<usize>,
        at: PhysicalPosition<f64>,
    ) {
        let Some(p) = self.client.touch.slots.picked else {
            return;
        };
        // Let go over the Destroy Item slot or a tab's grid of items, the pick goes there,
        // whatever slots the finger crossed on its way.
        if self.touch_drop_at(at).is_some() {
            self.touch_slot_tap(event_loop, id, device, None, at);
            return;
        }
        match slots[..] {
            [] => {}
            [slot] => self.touch_slot_tap(event_loop, id, device, Some(slot), at),
            _ => {
                let before = self.touch_contents();
                let want = self
                    .touch_stack(p.slot)
                    .map_or(1, |s| p.selected_count(s.count));
                self.touch_grab_exact(event_loop, id, device, p, want);
                for (i, &slot) in slots.iter().enumerate() {
                    let position = self.touch_slot_center(slot);
                    self.handle_window_event(
                        event_loop,
                        id,
                        WindowEvent::CursorMoved {
                            device_id: device,
                            position,
                        },
                        InputOrigin::User,
                    );
                    if i == 0 {
                        self.touch_mouse_button(event_loop, id, device, ElementState::Pressed);
                    }
                }
                self.touch_mouse_button(event_loop, id, device, ElementState::Released);
                self.touch_put_back(event_loop, id, device, p);
                self.touch_slide(&before, p.slot);
                self.touch_unpick(event_loop, id, device);
            }
        }
    }

    /// What the hand still holds after the pick was used goes back where the pick was; what is
    /// left of a tab's item goes, as the creative screen's cursor does.
    fn touch_put_back(
        &mut self,
        event_loop: &dyn EventLoopCtl,
        id: WindowId,
        device: DeviceId,
        p: Picked,
    ) {
        if self.carried.is_none() {
            return;
        }
        if self.touch_display_slot(p.slot) {
            self.carried = None;
        } else {
            self.touch_slot_click(event_loop, id, device, p.slot, MouseButton::Left, false);
        }
    }

    /// Where a pick let go of at window position `p` is clicked with in hand when `p` is on no
    /// slot: the creative screen's Destroy Item slot (its middle, as a finger means a slot a
    /// little past its frame), or `p` on a tab's grid of items off its cells.
    fn touch_drop_at(&mut self, p: PhysicalPosition<f64>) -> Option<PhysicalPosition<f64>> {
        if self.client.screen != Screen::Creative {
            return None;
        }
        let batch = self.touch_gui_batch();
        let gui = self.interface_point([p.x as f32, p.y as f32], batch.scale);
        self.bedrock_side(gui.0, batch.width);
        let (ox, oy) = Self::creative_origin(&batch);
        if self.creative_inventory_open() && Creative::near_trash((gui.0 - ox, gui.1 - oy), REACH) {
            let (x, y) = Creative::TRASH_POSITION;
            return Some(self.interface_window_point((ox + x + 8.0, oy + y + 8.0), batch.scale));
        }
        self.creative_catalog_at(&batch, gui).then_some(p)
    }

    fn touch_mouse_button(
        &mut self,
        event_loop: &dyn EventLoopCtl,
        id: WindowId,
        device: DeviceId,
        state: ElementState,
    ) {
        self.handle_window_event(
            event_loop,
            id,
            WindowEvent::MouseInput {
                device_id: device,
                state,
                button: MouseButton::Left,
            },
            InputOrigin::User,
        );
    }

    /// What every slot holds now (a creative tab's display slots aside: they never change).
    fn touch_contents(&mut self) -> Vec<(usize, Option<ItemStack>)> {
        // Bedrock Inventory: its inventory's window has them all, whichever is worked with.
        self.bedrock_for_slot(0);
        let slots: Vec<usize> = self
            .slots()
            .into_iter()
            .filter(|&s| !self.touch_display_slot(s))
            .collect();
        slots.into_iter().map(|s| (s, self.slot_view(s))).collect()
    }

    /// Each slot that gained a stack since `before` gets it sliding in from the slot that lost
    /// it (else from `from`, the picked slot: a creative tab's).
    fn touch_slide(&mut self, before: &[(usize, Option<ItemStack>)], from: usize) {
        let same = |a: &ItemStack, b: &ItemStack| a.item == b.item && a.extra == b.extra;
        let (mut lost, mut gained) = (Vec::new(), Vec::new());
        for (slot, old) in before {
            let new = self.slot_view(*slot);
            match (old, new) {
                (old, new) if *old == new => {}
                (Some(o), Some(n)) if same(o, &n) => {
                    if n.count > o.count {
                        gained.push((*slot, n));
                    } else {
                        lost.push((*slot, o.clone()));
                    }
                }
                (old, new) => {
                    lost.extend(old.clone().map(|o| (*slot, o)));
                    gained.extend(new.map(|n| (*slot, n)));
                }
            }
        }
        let at = Instant::now();
        for (to, stack) in gained {
            let source = lost.iter().find(|(_, s)| same(s, &stack)).map(|(s, _)| *s);
            self.client.touch.slots.slides.push(Slide {
                stack,
                from: source.unwrap_or(from),
                to,
                at,
            });
        }
    }

    /// Takes the picked stack into the hand: all of it, half of it (the right button), or a full
    /// stack of a creative tab's item (Shift-click on it).
    fn touch_grab(
        &mut self,
        event_loop: &dyn EventLoopCtl,
        id: WindowId,
        device: DeviceId,
        p: Picked,
    ) {
        if self.touch_display_slot(p.slot) {
            self.touch_slot_click(event_loop, id, device, p.slot, MouseButton::Left, true);
        } else {
            let button = if p.half {
                MouseButton::Right
            } else {
                MouseButton::Left
            };
            self.touch_slot_click(event_loop, id, device, p.slot, button, false);
        }
    }

    /// Picks a stack (drawn by `draw_slot_pick`).
    fn touch_pick(
        &mut self,
        event_loop: &dyn EventLoopCtl,
        id: WindowId,
        device: DeviceId,
        slot: usize,
        half: bool,
    ) {
        self.client.touch.slots.picked = Some(Picked {
            slot,
            half,
            amount: None,
            at: Instant::now(),
        });
        self.touch_unhover(event_loop, id, device);
    }

    /// Lets go of the pick.
    fn touch_unpick(&mut self, event_loop: &dyn EventLoopCtl, id: WindowId, device: DeviceId) {
        self.client.touch.slots.picked = None;
        self.touch_unhover(event_loop, id, device);
    }

    /// The cursor out of the window: no slot shows hovered, no tooltip follows the finger.
    fn touch_unhover(&mut self, event_loop: &dyn EventLoopCtl, id: WindowId, device: DeviceId) {
        let away = PhysicalPosition::new(-1000.0, -1000.0);
        self.handle_window_event(
            event_loop,
            id,
            WindowEvent::CursorMoved {
                device_id: device,
                position: away,
            },
            InputOrigin::User,
        );
    }

    /// The middle of a slot, in window pixels.
    fn touch_slot_center(&mut self, slot: usize) -> PhysicalPosition<f64> {
        self.bedrock_for_slot(slot);
        let batch = self.touch_gui_batch();
        let (ox, oy) = self.inventory_origin(&batch);
        let (sx, sy) = self.slot_position(slot);
        self.interface_window_point((ox + sx + 8.0, oy + sy + 8.0), batch.scale)
    }

    /// Where `slot` is on the screen (GUI pixels), in whichever window shows it.
    fn touch_slot_gui(&mut self, slot: usize, batch: &HudBatch) -> (f32, f32) {
        self.bedrock_for_slot(slot);
        let (ox, oy) = self.inventory_origin(batch);
        let (sx, sy) = self.slot_position(slot);
        (ox + sx, oy + sy)
    }

    fn touch_display_slot(&self, slot: usize) -> bool {
        self.client.screen == Screen::Creative
            && (Creative::DISPLAY..Creative::DISPLAY + 54).contains(&slot)
    }

    fn touch_slot_click(
        &mut self,
        event_loop: &dyn EventLoopCtl,
        id: WindowId,
        device: DeviceId,
        slot: usize,
        button: MouseButton,
        shift: bool,
    ) {
        // Clear desktop double-click / quick-craft state so rapid synthetic swap clicks
        // (grab A -> place B -> return B to A) are never swallowed as double-click/drag.
        self.client.inv_clicks = Default::default();
        self.client.inv_drag = None;
        let at = self.touch_slot_center(slot);
        self.touch_click_at(event_loop, id, device, at, button, shift);
    }

    /// A mouse click at a window position, Shift held for it when asked.
    fn touch_click_at(
        &mut self,
        event_loop: &dyn EventLoopCtl,
        id: WindowId,
        device: DeviceId,
        at: PhysicalPosition<f64>,
        button: MouseButton,
        shift: bool,
    ) {
        let held = shift.then(|| {
            sunrise_client_input::modifiers::hold(
                &mut self.client.modifiers,
                &mut self.client.physical_keys,
                KeyCode::ShiftLeft,
            )
        });
        self.handle_window_event(
            event_loop,
            id,
            WindowEvent::CursorMoved {
                device_id: device,
                position: at,
            },
            InputOrigin::User,
        );
        for state in [ElementState::Pressed, ElementState::Released] {
            self.handle_window_event(
                event_loop,
                id,
                WindowEvent::MouseInput {
                    device_id: device,
                    state,
                    button,
                },
                InputOrigin::User,
            );
        }
        if let Some(held) = held {
            sunrise_client_input::modifiers::restore(
                &mut self.client.modifiers,
                &mut self.client.physical_keys,
                held,
            );
        }
    }

    /// The touch inventory over the screen: stacks sliding to their slots, the pick, and the
    /// vanilla-styled mobile quick-action panel beside the container.
    pub(in crate::game) fn draw_slot_touch(&mut self, batch: &mut HudBatch) {
        if !self.slot_touch_screen() {
            return;
        }
        self.draw_slides(batch);
        self.draw_slot_pick(batch);
        self.draw_spread(batch);
        self.draw_slot_panel(batch);
    }

    /// The slots a finger drew the pick across, framed, each with what it would get: the stack
    /// shared out evenly (AbstractContainerMenu.getQuickCraftPlaceCount).
    fn draw_spread(&mut self, batch: &mut HudBatch) {
        let (Some(p), Some(spread)) = (
            self.client.touch.slots.picked,
            &self.client.touch.slots.spread,
        ) else {
            return;
        };
        let slots = spread.slots.clone();
        let Some(stack) = self.touch_stack(p.slot) else {
            return;
        };
        let max = self
            .res
            .items()
            .get(&stack.item)
            .map_or(64, |i| i.max_stack)
            .max(1);
        let count = if self.touch_display_slot(p.slot) {
            max
        } else {
            p.selected_count(stack.count)
        };
        let share = count / slots.len().max(1) as u32;
        let white = rgba(255, 255, 255, 255);
        for slot in slots {
            let there = self.slot_view(slot);
            if there
                .as_ref()
                .is_some_and(|s| s.item != stack.item || s.extra != stack.extra)
            {
                continue;
            }
            let (x, y) = self.touch_slot_gui(slot, batch);
            let atlas = &self.client.gui.atlas;
            batch.fill(atlas, x - 1.0, y - 1.0, 18.0, 1.0, white);
            batch.fill(atlas, x - 1.0, y + 16.0, 18.0, 1.0, white);
            batch.fill(atlas, x - 1.0, y, 1.0, 16.0, white);
            batch.fill(atlas, x + 16.0, y, 1.0, 16.0, white);
            if share > 0 {
                let mut shown = stack.clone();
                shown.count = (there.map_or(0, |s| s.count) + share).min(max);
                self.draw_slot_item(batch, None, usize::MAX, &Some(shown), x, y);
            }
        }
    }

    /// A moved stack slides from where it was (eased out), its slot showing it once it lands.
    fn draw_slides(&mut self, batch: &mut HudBatch) {
        let slides = std::mem::take(&mut self.client.touch.slots.slides);
        let mut kept = Vec::new();
        for slide in slides {
            let t = slide.at.elapsed().as_secs_f32() / SLIDE.as_secs_f32();
            if t >= 1.0 {
                continue;
            }
            let eased = 1.0 - (1.0 - t).powi(3);
            let (fx, fy) = self.touch_slot_gui(slide.from, batch);
            let (tx, ty) = self.touch_slot_gui(slide.to, batch);
            // The slot's own drawing waits under its background colour.
            let slot_grey = rgba(139, 139, 139, 255);
            batch.fill(&self.client.gui.atlas, tx, ty, 16.0, 16.0, slot_grey);
            let (x, y) = (fx + (tx - fx) * eased, fy + (ty - fy) * eased);
            self.draw_slot_item(batch, None, usize::MAX, &Some(slide.stack.clone()), x, y);
            kept.push(slide);
        }
        self.client.touch.slots.slides = kept;
    }

    /// The pick as Bedrock shows it: the slot framed, a bar over it for half of the stack, and its
    /// tooltip beside the window at the slot's height, near the pick and over no slot (under the
    /// window where the screen is too narrow for that).
    fn draw_slot_pick(&mut self, batch: &mut HudBatch) {
        let Some(p) = self.client.touch.slots.picked else {
            return;
        };
        let Some(stack) = self.touch_stack(p.slot) else {
            return;
        };
        let (x, y) = self.touch_slot_gui(p.slot, batch);
        let white = rgba(255, 255, 255, 255);
        let atlas = &self.client.gui.atlas;
        batch.fill(atlas, x - 1.0, y - 1.0, 18.0, 1.0, white);
        batch.fill(atlas, x - 1.0, y + 16.0, 18.0, 1.0, white);
        batch.fill(atlas, x - 1.0, y, 1.0, 16.0, white);
        batch.fill(atlas, x + 16.0, y, 1.0, 16.0, white);
        batch.fill(atlas, x, y, 16.0, 16.0, rgba(255, 255, 255, 60));
        let want = p.selected_count(stack.count);
        if want < stack.count && stack.count > 1 {
            let fill_w = (14.0 * want as f32 / stack.count as f32).clamp(1.0, 14.0);
            batch.fill(atlas, x + 1.0, y + 1.0, 14.0, 2.0, rgba(60, 60, 60, 255));
            batch.fill(atlas, x + 1.0, y + 1.0, fill_w, 2.0, rgba(85, 255, 85, 255));
        }
        let window = self.window_image(batch);
        // Bedrock Inventory's two windows count as one: no slot of either under the tooltip.
        let (left, right) = if self.client.screen == Screen::Creative {
            Self::creative_bounds(batch)
        } else {
            (window.left as f32, (window.left + window.width) as f32)
        };
        let panel_side = self.slot_panel_rect(batch).map(|(_, on_right)| on_right);
        // Clear of the window's frame and of the mobile action panel.
        const GAP: f32 = 8.0;
        let (room_right, room_left) = (batch.width - right - GAP - 4.0, left - GAP - 4.0);
        let room = match panel_side {
            Some(true) => room_left,
            Some(false) => room_right,
            None => room_right.max(room_left),
        };
        let lines = self.wrap_tooltip(self.stack_tooltip(&stack), room);
        let width = lines
            .iter()
            .map(|(t, _)| self.client.gui.atlas.font.width_text(t))
            .fold(0.0, f32::max);
        let (tx, ty) = if panel_side != Some(true) && width <= room_right {
            (right + GAP, y + 4.0)
        } else if panel_side != Some(false) && width <= room_left {
            (left - GAP - width, y + 4.0)
        } else {
            let bottom = (window.top + window.height) as f32;
            ((x + 8.0 - width / 2.0).max(4.0), bottom + GAP)
        };
        // draw_tooltip puts the box 12 right of and 12 above the point it is given.
        self.draw_tooltip_lines(batch, &lines, tx - 12.0, ty + 12.0);
    }

    fn touch_left_handed(&self) -> bool {
        #[cfg(target_os = "android")]
        {
            self.client.mobile.controls.settings.left_handed
        }
        #[cfg(not(target_os = "android"))]
        {
            false
        }
    }

    /// Grabs exactly `want` items from `p.slot` into `self.carried` using vanilla clicks.
    fn touch_grab_exact(
        &mut self,
        event_loop: &dyn EventLoopCtl,
        id: WindowId,
        device: DeviceId,
        p: Picked,
        want: u32,
    ) {
        if self.touch_display_slot(p.slot) {
            self.touch_grab(event_loop, id, device, p);
            return;
        }
        let Some(stack) = self.slot_view(p.slot) else {
            return;
        };
        let count = stack.count.max(1);
        let want = want.clamp(1, count);
        let half = count.div_ceil(2);
        if want == count {
            self.touch_slot_click(event_loop, id, device, p.slot, MouseButton::Left, false);
        } else if want == half {
            self.touch_slot_click(event_loop, id, device, p.slot, MouseButton::Right, false);
        } else if want < half {
            // Grab half, return (half - want) one by one back into the source slot.
            self.touch_slot_click(event_loop, id, device, p.slot, MouseButton::Right, false);
            for _ in 0..(half - want) {
                self.touch_slot_click(event_loop, id, device, p.slot, MouseButton::Right, false);
            }
        } else {
            // Grab full stack, return (count - want) one by one back into the source slot.
            self.touch_slot_click(event_loop, id, device, p.slot, MouseButton::Left, false);
            for _ in 0..(count - want) {
                self.touch_slot_click(event_loop, id, device, p.slot, MouseButton::Right, false);
            }
        }
    }

    /// Transfers `want` items from `p.slot` to `target` using the shortest vanilla click sequence.
    fn touch_transfer_exact(
        &mut self,
        event_loop: &dyn EventLoopCtl,
        id: WindowId,
        device: DeviceId,
        p: Picked,
        target: usize,
        want: u32,
    ) {
        if self.touch_display_slot(p.slot) {
            self.touch_grab(event_loop, id, device, p);
            self.touch_slot_click(event_loop, id, device, target, MouseButton::Left, false);
            if self.carried.is_some() {
                self.carried = None;
            }
            return;
        }
        let Some(src) = self.slot_view(p.slot) else {
            return;
        };
        let count = src.count.max(1);
        let want = want.clamp(1, count);
        let half = count.div_ceil(2);
        let target_stack = self.slot_view(target);
        let different_item = target_stack
            .as_ref()
            .is_some_and(|t| t.item != src.item || t.extra != src.extra);
        // Bedrock-style automatic 1-tap swap: moving onto a slot holding a different item
        // cleanly exchanges the two stacks without leaving anything stuck on the cursor.
        if different_item {
            self.touch_slot_click(event_loop, id, device, p.slot, MouseButton::Left, false);
            self.touch_slot_click(event_loop, id, device, target, MouseButton::Left, false);
            if self.carried.is_some() {
                self.touch_slot_click(event_loop, id, device, p.slot, MouseButton::Left, false);
            }
            if self.carried.is_some() {
                // Fallback if `p.slot` couldn't accept the swapped item (e.g., armor/output slot):
                // place the displaced item into the first open player inventory slot.
                for fallback in 0..36 {
                    if self.slot_view(fallback).is_none() {
                        self.touch_slot_click(
                            event_loop,
                            id,
                            device,
                            fallback,
                            MouseButton::Left,
                            false,
                        );
                        break;
                    }
                }
            }
            return;
        }
        let can_right_drop = target_stack
            .as_ref()
            .is_none_or(|t| t.item == src.item && t.extra == src.extra);
        let return_clicks = if want == count || want == half {
            0
        } else if want < half {
            half - want
        } else {
            count - want
        };
        if can_right_drop && want < count && want < return_clicks {
            // Cheaper to grab all, drop `want` onto target via right-clicks, and return the rest.
            self.touch_slot_click(event_loop, id, device, p.slot, MouseButton::Left, false);
            for _ in 0..want {
                self.touch_slot_click(event_loop, id, device, target, MouseButton::Right, false);
            }
            self.touch_put_back(event_loop, id, device, p);
        } else {
            self.touch_grab_exact(event_loop, id, device, p, want);
            self.touch_slot_click(event_loop, id, device, target, MouseButton::Left, false);
            if self.carried.is_some() {
                self.touch_slot_click(event_loop, id, device, p.slot, MouseButton::Left, false);
            }
        }
    }

    /// Rectangle `[x, y, w, h]` of the vanilla mobile quick-action panel, and whether it sits on
    /// the right side of the container (`None` when the screen is too narrow beside the window).
    fn slot_panel_rect(&self, batch: &HudBatch) -> Option<([f32; 4], bool)> {
        let window = self.window_image(batch);
        let (left, right) = if self.client.screen == Screen::Creative {
            Self::creative_bounds(batch)
        } else {
            (window.left as f32, (window.left + window.width) as f32)
        };
        let room_right = batch.width - right - PANEL_GAP - 2.0;
        let room_left = left - PANEL_GAP - 2.0;
        let on_right = if self.touch_left_handed() {
            if room_left >= PANEL_W {
                false
            } else if room_right >= PANEL_W {
                true
            } else {
                return None;
            }
        } else if room_right >= PANEL_W {
            true
        } else if room_left >= PANEL_W {
            false
        } else {
            return None;
        };
        let has_pick = self.client.touch.slots.picked.is_some();
        let extra_idle = usize::from(self.has_storage_container())
            + usize::from(self.sortable_slots().is_some())
            + usize::from(self.has_craft_result());
        let h = if has_pick {
            114.0
        } else {
            30.0 + 24.0 * extra_idle as f32
        };
        let x = if on_right {
            (right + PANEL_GAP).floor()
        } else {
            (left - PANEL_GAP - PANEL_W).floor()
        };
        let y = (window.top as f32 + (window.height as f32 - h) * 0.5)
            .clamp(4.0, (batch.height - h - 4.0).max(4.0))
            .floor();
        Some(([x, y, PANEL_W, h], on_right))
    }

    fn has_storage_container(&self) -> bool {
        self.client.screen == Screen::Inventory
            && self.container.is_some()
            && self.common.open_container_size() >= 5
    }

    fn has_craft_result(&self) -> bool {
        self.client.screen == Screen::Inventory
            && self.container.is_none()
            && self.station.is_none()
            && !self.mount_active()
            && self.slot_view(200).is_some()
    }

    /// Slots eligible for 1-tap vanilla Sort: open storage container, or player backpack (9..36).
    /// Hotbar (0..9) is always left untouched.
    fn sortable_slots(&self) -> Option<Vec<usize>> {
        if self.has_storage_container() {
            let n = self.common.open_container_size();
            return Some((300..300 + n).collect());
        }
        if self.client.screen == Screen::Inventory
            && self.container.is_none()
            && self.station.is_none()
            && !self.mount_active()
        {
            return Some((9..36).collect());
        }
        None
    }

    fn slot_panel_buttons(&self, rect: [f32; 4]) -> Vec<(PanelAction, [f32; 4])> {
        let [x, y, _, _] = rect;
        let ix = x + 4.0;
        if self.client.touch.slots.picked.is_none() {
            let mut out = vec![(PanelAction::ToggleQuickMove, [ix, y + 5.0, 70.0, 20.0])];
            let mut next_y = y + 29.0;
            if self.has_storage_container() {
                out.push((PanelAction::DepositMatching, [ix, next_y, 70.0, 20.0]));
                next_y += 24.0;
            }
            if self.sortable_slots().is_some() {
                out.push((PanelAction::Sort, [ix, next_y, 70.0, 20.0]));
                next_y += 24.0;
            }
            if self.has_craft_result() {
                out.push((PanelAction::CraftMax, [ix, next_y, 70.0, 20.0]));
            }
            return out;
        }
        vec![
            (PanelAction::Dec, [ix, y + 28.0, 22.0, 18.0]),
            (PanelAction::Half, [ix + 23.0, y + 28.0, 24.0, 18.0]),
            (PanelAction::Inc, [ix + 48.0, y + 28.0, 22.0, 18.0]),
            (PanelAction::TogglePlaceOne, [ix, y + 49.0, 70.0, 18.0]),
            (PanelAction::QuickMovePicked, [ix, y + 70.0, 70.0, 18.0]),
            (PanelAction::Back, [ix, y + 91.0, 34.0, 18.0]),
            (PanelAction::Drop, [ix + 36.0, y + 91.0, 34.0, 18.0]),
        ]
    }

    fn slot_panel_hit(&self, p: PhysicalPosition<f64>) -> Option<PanelAction> {
        let batch = self.touch_gui_batch();
        let (rect, _) = self.slot_panel_rect(&batch)?;
        let (gx, gy) = self.interface_point([p.x as f32, p.y as f32], batch.scale);
        self.slot_panel_buttons(rect)
            .into_iter()
            .find(|(_, r)| gx >= r[0] && gx < r[0] + r[2] && gy >= r[1] && gy < r[1] + r[3])
            .map(|(a, _)| a)
    }

    /// Repeatable `-1` / `+1` step on the currently picked stack.
    fn slot_panel_step(&mut self, action: PanelAction) {
        let Some(p) = self.client.touch.slots.picked else {
            return;
        };
        if self.touch_display_slot(p.slot) {
            return;
        }
        let Some(stack) = self.touch_stack(p.slot) else {
            return;
        };
        let total = stack.count.max(1);
        let cur = p.selected_count(total);
        let next = match action {
            PanelAction::Dec => cur.saturating_sub(1).max(1),
            PanelAction::Inc => (cur + 1).min(total),
            PanelAction::Half => (cur / 2).max(1),
            _ => return,
        };
        if next != cur {
            if let Some(picked) = &mut self.client.touch.slots.picked {
                picked.amount = Some(next);
                picked.half = false;
            }
            self.touch_vibrate(6);
        }
    }

    fn slot_panel_trigger(
        &mut self,
        event_loop: &dyn EventLoopCtl,
        id: WindowId,
        device: DeviceId,
        action: PanelAction,
    ) {
        self.client.touch.slots.panel_lit = Some((action, Instant::now()));
        self.client.audio.0.play_button_click();
        self.touch_vibrate(10);
        match action {
            PanelAction::ToggleQuickMove => {
                self.client.touch.slots.quick_move ^= true;
            }
            PanelAction::DepositMatching => {
                if !self.has_storage_container() {
                    return;
                }
                let container_stacks: Vec<ItemStack> = self
                    .slots()
                    .into_iter()
                    .filter(|&s| (300..1000).contains(&s))
                    .filter_map(|s| self.slot_view(s))
                    .collect();
                if container_stacks.is_empty() {
                    return;
                }
                // Deposit matching stacks from the main inventory (9..36), keeping hotbar (0..9) safe.
                let mut moved = false;
                for slot in 9..36 {
                    let Some(stack) = self.slot_view(slot) else {
                        continue;
                    };
                    if container_stacks
                        .iter()
                        .any(|c| c.item == stack.item && c.extra == stack.extra)
                    {
                        self.touch_slot_click(event_loop, id, device, slot, MouseButton::Left, true);
                        moved = true;
                    }
                }
                if moved {
                    self.touch_vibrate(14);
                }
            }
            PanelAction::Sort => {
                if self.common.carried.is_some() {
                    return;
                }
                let Some(slots) = self.sortable_slots() else {
                    return;
                };
                let mut ops = 0usize;
                let mut changed = false;
                // Pass 1: merge partial stacks of identical items into earlier slots.
                for i in 0..slots.len() {
                    if ops >= 36 {
                        break;
                    }
                    let Some(target) = self.slot_view(slots[i]) else {
                        continue;
                    };
                    let max_stack = self
                        .common
                        .res
                        .items()
                        .get(&target.item)
                        .map_or(64, |info| info.max_stack)
                        .max(1);
                    if target.count >= max_stack {
                        continue;
                    }
                    for j in (i + 1)..slots.len() {
                        if ops >= 36 {
                            break;
                        }
                        let Some(cur_target) = self.slot_view(slots[i]) else {
                            break;
                        };
                        if cur_target.count >= max_stack {
                            break;
                        }
                        let Some(src) = self.slot_view(slots[j]) else {
                            continue;
                        };
                        if src.item == cur_target.item && src.extra == cur_target.extra {
                            self.touch_slot_click(
                                event_loop,
                                id,
                                device,
                                slots[j],
                                MouseButton::Left,
                                false,
                            );
                            self.touch_slot_click(
                                event_loop,
                                id,
                                device,
                                slots[i],
                                MouseButton::Left,
                                false,
                            );
                            if self.common.carried.is_some() {
                                self.touch_slot_click(
                                    event_loop,
                                    id,
                                    device,
                                    slots[j],
                                    MouseButton::Left,
                                    false,
                                );
                            }
                            ops += 1;
                            changed = true;
                        }
                    }
                }
                // Pass 2: deterministic selection sort by (item id, count descending).
                for i in 0..slots.len() {
                    if ops >= 64 {
                        break;
                    }
                    let mut best: Option<(usize, String, u32)> = None;
                    for j in i..slots.len() {
                        let Some(st) = self.slot_view(slots[j]) else {
                            continue;
                        };
                        let name = st.item.as_ref();
                        let better = match &best {
                            None => true,
                            Some((_, bn, bc)) => name < bn.as_str() || (name == bn.as_str() && st.count > *bc),
                        };
                        if better {
                            best = Some((j, name.to_owned(), st.count));
                        }
                    }
                    let Some((j, _, _)) = best else {
                        break;
                    };
                    if j != i {
                        self.touch_slot_click(
                            event_loop,
                            id,
                            device,
                            slots[j],
                            MouseButton::Left,
                            false,
                        );
                        self.touch_slot_click(
                            event_loop,
                            id,
                            device,
                            slots[i],
                            MouseButton::Left,
                            false,
                        );
                        if self.common.carried.is_some() {
                            self.touch_slot_click(
                                event_loop,
                                id,
                                device,
                                slots[j],
                                MouseButton::Left,
                                false,
                            );
                        }
                        ops += 1;
                        changed = true;
                    }
                }
                if changed {
                    self.touch_vibrate(14);
                }
            }
            PanelAction::CraftMax => {
                if self.has_craft_result() {
                    let before = self.touch_contents();
                    self.touch_slot_click(event_loop, id, device, 200, MouseButton::Left, true);
                    self.touch_slide(&before, 200);
                    self.touch_vibrate(12);
                }
            }
            PanelAction::Dec | PanelAction::Inc | PanelAction::Half => {
                self.slot_panel_step(action);
            }
            PanelAction::TogglePlaceOne => {
                self.client.touch.slots.place_one ^= true;
            }
            PanelAction::QuickMovePicked => {
                if let Some(p) = self.client.touch.slots.picked
                    && !self.touch_display_slot(p.slot)
                {
                    let before = self.touch_contents();
                    self.touch_slot_click(event_loop, id, device, p.slot, MouseButton::Left, true);
                    self.touch_slide(&before, p.slot);
                }
                self.touch_unpick(event_loop, id, device);
            }
            PanelAction::Back => {
                self.touch_unpick(event_loop, id, device);
            }
            PanelAction::Drop => {
                let Some(p) = self.client.touch.slots.picked else {
                    return;
                };
                let outside = PhysicalPosition::new(4.0, 4.0);
                if self.client.touch.slots.place_one && !self.touch_display_slot(p.slot) {
                    self.touch_grab_exact(event_loop, id, device, p, 1);
                    self.touch_click_at(event_loop, id, device, outside, MouseButton::Left, false);
                    self.touch_put_back(event_loop, id, device, p);
                    if let Some(rem) = self.slot_view(p.slot) {
                        if let Some(picked) = &mut self.client.touch.slots.picked {
                            if let Some(a) = picked.amount {
                                picked.amount = Some(a.saturating_sub(1).max(1).min(rem.count));
                            }
                            picked.half = false;
                        }
                    } else {
                        self.touch_unpick(event_loop, id, device);
                    }
                } else {
                    let want = self
                        .touch_stack(p.slot)
                        .map_or(1, |s| p.selected_count(s.count));
                    self.touch_grab_exact(event_loop, id, device, p, want);
                    self.touch_click_at(event_loop, id, device, outside, MouseButton::Left, false);
                    self.touch_put_back(event_loop, id, device, p);
                    self.touch_unpick(event_loop, id, device);
                }
            }
        }
    }

    /// Vanilla-styled Minecraft mobile quick-action panel beside containers.
    fn draw_slot_panel(&mut self, batch: &mut HudBatch) {
        let Some((rect, _)) = self.slot_panel_rect(batch) else {
            return;
        };
        let picked = self.client.touch.slots.picked;
        let stack = picked.and_then(|p| self.touch_stack(p.slot));
        if picked.is_some() && stack.is_none() {
            self.client.touch.slots.picked = None;
            return;
        }
        let lit = self
            .client
            .touch
            .slots
            .panel_lit
            .filter(|(_, at)| at.elapsed() < Duration::from_millis(140))
            .map(|(a, _)| a);
        let [x, y, w, h] = rect;
        draw_vanilla_panel(batch, &self.client.gui.atlas, x, y, w, h);
        let buttons = self.slot_panel_buttons(rect);
        let Some((p, stack)) = picked.zip(stack) else {
            let active = self.client.touch.slots.quick_move;
            let label = if active { "Move: ON" } else { "Move: OFF" };
            for (action, r) in buttons {
                match action {
                    PanelAction::ToggleQuickMove => draw_vanilla_btn(
                        batch,
                        &self.client.gui.atlas,
                        r,
                        label,
                        true,
                        active || lit == Some(PanelAction::ToggleQuickMove),
                    ),
                    PanelAction::DepositMatching => draw_vanilla_btn(
                        batch,
                        &self.client.gui.atlas,
                        r,
                        "Store Match",
                        true,
                        lit == Some(PanelAction::DepositMatching),
                    ),
                    PanelAction::Sort => draw_vanilla_btn(
                        batch,
                        &self.client.gui.atlas,
                        r,
                        "Sort",
                        true,
                        lit == Some(PanelAction::Sort),
                    ),
                    PanelAction::CraftMax => draw_vanilla_btn(
                        batch,
                        &self.client.gui.atlas,
                        r,
                        "Craft Max",
                        true,
                        lit == Some(PanelAction::CraftMax),
                    ),
                    _ => {}
                }
            }
            return;
        };
        let is_display = self.touch_display_slot(p.slot);
        let total = stack.count.max(1);
        let want = if is_display {
            total
        } else {
            p.selected_count(total)
        };
        // Header: vanilla recessed slot showing the held item + vanilla dark count label.
        draw_vanilla_slot(batch, &self.client.gui.atlas, x + 5.0, y + 6.0);
        let mut preview = stack.clone();
        preview.count = want;
        self.draw_slot_item(batch, None, usize::MAX, &Some(preview), x + 6.0, y + 7.0);
        let count_text = if is_display {
            format!("x{total}")
        } else {
            format!("{want}/{total}")
        };
        let label_col = rgba(64, 64, 64, 255);
        batch.text(
            &self.client.gui.atlas,
            &count_text,
            x + 27.0,
            y + 11.0,
            label_col,
            false,
        );
        let place_one = self.client.touch.slots.place_one;
        let atlas = &self.client.gui.atlas;
        for (action, r) in buttons {
            match action {
                PanelAction::Dec => draw_vanilla_btn(
                    batch,
                    atlas,
                    r,
                    "-1",
                    !is_display && want > 1,
                    lit == Some(PanelAction::Dec),
                ),
                PanelAction::Half => draw_vanilla_btn(
                    batch,
                    atlas,
                    r,
                    "1/2",
                    !is_display && want > 1,
                    lit == Some(PanelAction::Half),
                ),
                PanelAction::Inc => draw_vanilla_btn(
                    batch,
                    atlas,
                    r,
                    "+1",
                    !is_display && want < total,
                    lit == Some(PanelAction::Inc),
                ),
                PanelAction::TogglePlaceOne => draw_vanilla_btn(
                    batch,
                    atlas,
                    r,
                    if place_one { "x1: ON" } else { "x1 Mode" },
                    !is_display,
                    place_one || lit == Some(PanelAction::TogglePlaceOne),
                ),
                PanelAction::QuickMovePicked => draw_vanilla_btn(
                    batch,
                    atlas,
                    r,
                    "Quick Move",
                    !is_display,
                    lit == Some(PanelAction::QuickMovePicked),
                ),
                PanelAction::Back => draw_vanilla_btn(
                    batch,
                    atlas,
                    r,
                    "Back",
                    true,
                    lit == Some(PanelAction::Back),
                ),
                PanelAction::Drop => draw_vanilla_btn(
                    batch,
                    atlas,
                    r,
                    "Drop",
                    true,
                    lit == Some(PanelAction::Drop),
                ),
                PanelAction::ToggleQuickMove
                | PanelAction::DepositMatching
                | PanelAction::Sort
                | PanelAction::CraftMax => {}
            }
        }
    }

    /// Tooltip lines wrapped to `width` GUI pixels (left whole when that is too narrow to read).
    fn wrap_tooltip(
        &self,
        lines: Vec<(sunrise_client::text::Text, u32)>,
        width: f32,
    ) -> Vec<(sunrise_client::text::Text, u32)> {
        if width < 60.0 {
            return lines;
        }
        let font = &self.client.gui.atlas.font;
        lines
            .into_iter()
            .flat_map(|(text, colour)| {
                font.split(&text, width)
                    .into_iter()
                    .map(move |part| (part, colour))
            })
            .collect()
    }
}

/// Classic vanilla Minecraft container panel (#C6C6C6 face, clipped 1px black border,
/// 2px white top-left highlight and 2px dark grey bottom-right shadow).
fn draw_vanilla_panel(batch: &mut HudBatch, atlas: &HudAtlas, x: f32, y: f32, w: f32, h: f32) {
    let black = rgba(0, 0, 0, 255);
    let light = rgba(255, 255, 255, 255);
    let dark = rgba(85, 85, 85, 255);
    let face = rgba(198, 198, 198, 255);
    batch.fill(atlas, x + 1.0, y, w - 2.0, 1.0, black);
    batch.fill(atlas, x + 1.0, y + h - 1.0, w - 2.0, 1.0, black);
    batch.fill(atlas, x, y + 1.0, 1.0, h - 2.0, black);
    batch.fill(atlas, x + w - 1.0, y + 1.0, 1.0, h - 2.0, black);
    batch.fill(atlas, x + 1.0, y + 1.0, w - 2.0, h - 2.0, face);
    batch.fill(atlas, x + 1.0, y + 1.0, w - 3.0, 2.0, light);
    batch.fill(atlas, x + 1.0, y + 1.0, 2.0, h - 3.0, light);
    batch.fill(atlas, x + 2.0, y + h - 3.0, w - 3.0, 2.0, dark);
    batch.fill(atlas, x + w - 3.0, y + 2.0, 2.0, h - 3.0, dark);
}

/// Classic vanilla Minecraft recessed 18x18 item slot box.
fn draw_vanilla_slot(batch: &mut HudBatch, atlas: &HudAtlas, x: f32, y: f32) {
    let shadow = rgba(55, 55, 55, 255);
    let light = rgba(255, 255, 255, 255);
    let mid = rgba(139, 139, 139, 255);
    batch.fill(atlas, x, y, 18.0, 18.0, mid);
    batch.fill(atlas, x, y, 17.0, 1.0, shadow);
    batch.fill(atlas, x, y, 1.0, 17.0, shadow);
    batch.fill(atlas, x + 1.0, y + 17.0, 17.0, 1.0, light);
    batch.fill(atlas, x + 17.0, y + 1.0, 1.0, 17.0, light);
}

/// Vanilla Minecraft 9-slice button (`widget/button*`, resource-pack aware) with pixel font.
fn draw_vanilla_btn(
    batch: &mut HudBatch,
    atlas: &HudAtlas,
    r: [f32; 4],
    label: &str,
    enabled: bool,
    active: bool,
) {
    let sprite = if !enabled {
        "widget/button_disabled"
    } else if active {
        "widget/button_highlighted"
    } else {
        "widget/button"
    };
    sunrise_client::ui::nine_slice(batch, atlas, sprite, r[0], r[1], r[2], r[3], u32::MAX);
    let color = if !enabled {
        rgba(160, 160, 160, 255)
    } else if active {
        rgba(85, 255, 85, 255)
    } else {
        rgba(255, 255, 255, 255)
    };
    let tw = HudBatch::text_width(atlas, label);
    let tx = (r[0] + (r[2] - tw) / 2.0).floor();
    let ty = (r[1] + (r[3] - 8.0) / 2.0).floor();
    batch.text(atlas, label, tx, ty, color, true);
}
