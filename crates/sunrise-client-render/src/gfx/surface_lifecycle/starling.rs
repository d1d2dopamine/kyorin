//! Starling's part of surface_lifecycle.rs, out of Sunrise's file (tools/starling/move_out.py): what Starling
//! adds there lives here, so a sync with Sunrise meets only the `mod` line.
#![allow(clippy::wildcard_imports)]

#[allow(unused_imports)]
use super::*;

impl Renderer {
    /// The window is going away (Android destroys it in the background): drop its surface now,
    /// while the window it was made from still exists, and draw nothing until `resume`. Not kept
    /// as the spare (`release_surface`): `resume` would take it back, on a window that is gone,
    /// and draw to nothing (a black screen on the way back from the browser or the file picker).
    /// The submit thread's last frame is presented first, as `release_surface` and
    /// `recreate_surface` wait for it: presenting to a surface already dropped panicked on that
    /// thread ("Cannot get non-existent resource SurfaceId"), and the game closed on its way to the
    /// background (a Mali-G57 on Preview 6, 30/11).
    pub fn suspend(&mut self) {
        self.frame_gen.stop();
        self.queue.wait();
        self.surface = None;
        *self
            .spare_surface
            .get_mut()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
        self.suspended = true;
        self.detached = true;
    }

    /// Kyorin (Android): releases empty GPU arena pages and drained staging buffers under
    /// `onTrimMemory` or background suspend so Android is far less likely to kill the game.
    pub fn trim_memory(&mut self) {
        self.queue.wait();
        self.graveyard.add(self.arena.trim());
        if let Some(arena) = &mut self.translucent_arena {
            self.graveyard.add(arena.trim());
        }
        self.graveyard.add(self.sorted_indices.trim());
        if let Some(flat) = &mut self.flat {
            let translucent = self.translucent_arena.as_ref();
            flat.trim(|key| match key.checked_sub(crate::gfx::flat::TRANSLUCENT_KEYS) {
                Some(page) => translucent.is_some_and(|a| a.has_page(page)),
                None => self.arena.has_page(key),
            });
        }
        for _ in 0..3 {
            crate::gfx::arena::free_later(self.graveyard.advance());
        }
        let _ = self.device.poll(wgpu::PollType::Poll);
    }

    /// The loading screen's surface (`BootRenderer::give_surface`) for a renderer made on its
    /// device while it drew. It goes where `resume` takes its surface from, so the window keeps the
    /// one surface it has: a second one on the same window fails on Android (the window is in use)
    /// and on Wayland.
    pub fn adopt_surface(
        &mut self,
        surface: wgpu::Surface<'static>,
        width: u32,
        height: u32,
    ) -> Result<()> {
        *self
            .spare_surface
            .get_mut()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(surface);
        self.resume(width, height)
    }

    /// The window is back, maybe at another size: a new surface on it.
    pub fn resume(&mut self, width: u32, height: u32) -> Result<()> {
        if !drawable_size(width, height, self.device.limits().max_texture_dimension_2d) {
            return Ok(());
        }
        let previous = [self.config.width, self.config.height];
        self.config.width = width;
        self.config.height = height;
        if let Err(error) = self.recreate_surface() {
            // A retry at this size still needs to update the old depth view.
            [self.config.width, self.config.height] = previous;
            return Err(error);
        }
        if [width, height] != previous {
            self.resize_world_views();
        }
        self.suspended = false;
        self.detached = false;
        Ok(())
    }
}
