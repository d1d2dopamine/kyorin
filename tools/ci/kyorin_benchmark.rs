//! Host-only test root for Kyorin's real recorder and renderer timing modules.
//! No client, window, GPU or Android runtime is linked here.
#![allow(dead_code)]

extern crate self as sunrise_client_render;

#[path = "../../crates/sunrise-client-render/src/gfx/benchmark_wait.rs"]
mod benchmark_wait;
mod gfx {
    pub use crate::benchmark_wait::WaitPhases;
}
#[path = "../../crates/sunrise-client/src/benchmark/mobile.rs"]
mod mobile;

// Host wiring only: a fixture seed, an isolated output directory and a
// timestamp for unique test paths. No measurement or report code lives here.
const SEED: i64 = 1234;
mod logging {
    pub use std::env::temp_dir as private_home;
}
mod diagnostics {
    pub fn timestamp() -> i64 {
        chrono::Utc::now().timestamp_millis()
    }
}
