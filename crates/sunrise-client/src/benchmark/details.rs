//! The private preference is sampled once per run. No timer or file work in the frame path.
use super::{Capture, Frame};
use serde::Serialize;
use serde_json::{Value, json};
use std::io;
use std::path::PathBuf;
use std::sync::{
    OnceLock,
    atomic::{AtomicBool, Ordering},
};

static ENABLED: OnceLock<AtomicBool> = OnceLock::new();
fn marker() -> PathBuf {
    crate::logging::private_home().join("kyorin-benchmark-details")
}

pub fn detail_enabled() -> bool {
    ENABLED
        .get_or_init(|| AtomicBool::new(marker().is_file()))
        .load(Ordering::Relaxed)
}

pub fn reload_detail_setting() {
    let enabled = marker().is_file();
    ENABLED
        .get_or_init(|| AtomicBool::new(enabled))
        .store(enabled, Ordering::Relaxed);
}

pub fn set_detail_enabled(on: bool) -> io::Result<()> {
    let path = marker();
    if on {
        if !path.is_file() {
            std::fs::File::create_new(path)?;
        }
    } else if let Err(e) = std::fs::remove_file(path)
        && e.kind() != io::ErrorKind::NotFound
    {
        return Err(e);
    }
    ENABLED
        .get_or_init(|| AtomicBool::new(on))
        .store(on, Ordering::Relaxed);
    Ok(())
}

// The four control legs, three arenas and three repeated legs in route 1.
const CUTS: [u32; 10] = [
    0, 15000, 30000, 45000, 60000, 120000, 180000, 240000, 255000, 270000,
];

#[derive(Serialize)]
struct Snapshot {
    camera_ms: u32,
    pending_uploads: usize,
    terrain_loading: bool,
    frame_index: Option<usize>,
    t_ms: Option<u32>,
}
#[derive(Serialize)]
struct Cut {
    scheduled_ms: u32,
    #[serde(flatten)]
    first: Snapshot,
    after_500ms: Option<Snapshot>,
}
// The route sends at most one batch at a time and advances only after every
// command has replied. Never retain command text, coordinates or reply bodies.
#[derive(Serialize)]
struct Batch {
    scheduled_ms: u32,
    dispatch_tick_ms: u32,
    pending_uploads: usize,
    replies_tick_ms: Option<u32>,
}

pub(super) struct Scenes {
    batches: Vec<Batch>,
    cuts: Vec<Cut>,
    next: u32,
}

impl Capture {
    pub fn with_details(enabled: bool) -> Self {
        Self {
            scenes: enabled.then(|| Scenes {
                batches: Vec::with_capacity(20), // One per scripted batch in route 1.
                cuts: Vec::with_capacity(CUTS.len()),
                next: 0,
            }),
            ..Self::default()
        }
    }

    pub fn details_enabled(&self) -> bool {
        self.scenes.is_some()
    }

    /// Called once per scripted event, after the local server accepted the batch.
    /// Use the tick's existing clock, not a new timer in the frame path.
    pub fn scene_dispatched(&mut self, scheduled_ms: u32, tick_ms: u32, pending_uploads: usize) {
        if let Some(s) = &mut self.scenes {
            s.batches.push(Batch {
                scheduled_ms,
                dispatch_tick_ms: tick_ms,
                pending_uploads,
                replies_tick_ms: None,
            });
        }
    }

    /// The client noticed the final successful reply on this tick. This is
    /// neither a server completion timestamp nor proof that a frame drew it.
    pub fn scene_replies_seen(&mut self, tick_ms: u32) {
        if let Some(batch) = self.scenes.as_mut().and_then(|s| s.batches.last_mut()) {
            batch.replies_tick_ms.get_or_insert(tick_ms);
        }
    }

    /// Camera application comes after this frame's streaming update. Only sample
    /// queue counters at the actual cut and once more half a second later.
    pub fn record_camera(&mut self, ms: u32, queues: impl FnOnce() -> (usize, bool)) {
        let Some(s) = self.scenes.as_mut() else {
            return;
        };
        if ms < s.next || ms >= super::DURATION_MS {
            return;
        }
        let leg = CUTS.partition_point(|&t| t <= ms) - 1;
        let scheduled_ms = CUTS[leg];
        let (pending_uploads, terrain_loading) = queues();
        let sample = Snapshot {
            camera_ms: ms,
            pending_uploads,
            terrain_loading,
            frame_index: None,
            t_ms: None,
        };
        let following = CUTS.get(leg + 1).copied().unwrap_or(super::DURATION_MS);
        if let Some(cut) = s.cuts.last_mut().filter(|c| c.scheduled_ms == scheduled_ms) {
            cut.after_500ms = Some(sample);
            s.next = following;
        } else {
            s.cuts.push(Cut {
                scheduled_ms,
                first: sample,
                after_500ms: None,
            });
            s.next = (ms + 500).min(following);
        }
    }
}

impl Scenes {
    pub(super) fn recorded(&mut self, index: usize, f: &Frame) {
        if let Some(cut) = self.cuts.last_mut() {
            let sample = cut.after_500ms.as_mut().unwrap_or(&mut cut.first);
            if sample.frame_index.is_none() && f.t_ms >= sample.camera_ms {
                sample.frame_index = Some(index);
                sample.t_ms = Some(f.t_ms);
            }
        }
    }
    pub(super) fn append(&self, summary: &mut Value) {
        summary["scene_batches"] = json!(self.batches);
        summary["scene_batch_note"] = json!(
            "scheduled_ms is the route target. dispatch_tick_ms and replies_tick_ms are the clock readings on the ticks that send the batch and observe the last successful reply. pending_uploads counts waiting meshes at dispatch. These are not exact server timings or proof that any change was visible."
        );
        summary["scene_transitions"] = json!(self.cuts);
        summary["scene_note"] = json!(
            "scheduled_ms is the route boundary. camera_ms is the first camera application, after that redraw's world update; pending_uploads counts waiting meshes and terrain_loading describes near terrain at that point. after_500ms samples again on the first camera update at least 500 ms later in that leg. frame_index is zero-based in frames.jsonl; t_ms is its post-render sample. Null means no matching sample. frame_ms ends before camera application, so inspect subsequent intervals too."
        );
    }
}
