//! What the player is doing right now вЂ” on foot, in a car, on a bike, in a
//! boat, or in the air вЂ” read from the title's own state, so the KeyHint
//! panel (`victory_gpu::overlay::keyhint`) can show the keys that mean
//! something there.
//!
//! `[+0xab760c8]` is the player's current vehicle (the same global the
//! Cheats tab reads before repairing it); the vehicle's model info
//! (`+0x20`) carries the RAGE vehicle class (`+0x3da & 0x1f`), the byte
//! `title_cheats` resolves for the spawner's categories.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicU8, AtomicU64, Ordering::Relaxed};

use victory_gpu::overlay::feed::{self, Controls};

use crate::title_settings::peek;

/// `[+0xab760c8]`: the player's (current) vehicle.
const PLAYER_VEHICLE: usize = 0xab7_60c8;
/// `[+0xab56e38]`: the player's ped (`title_cheats` reads the same global).
const PLAYER_PED: usize = 0xab5_6e38;
/// The entity's model info pointer.
const ENTITY_MODEL_INFO: usize = 0x20;
/// `CVehicleModelInfo + 0x3da`: the vehicle class in the low five bits.
const MODEL_CLASS: usize = 0x3da;

/// How often the state is read: ten times a second is plenty for a legend.
const EVERY_MS: u64 = 100;

static LAST: AtomicU8 = AtomicU8::new(0);
static LAST_LOG: AtomicU64 = AtomicU64::new(0);

fn millis() -> u64 {
    static START: OnceLock<std::time::Instant> = OnceLock::new();
    START.get_or_init(std::time::Instant::now).elapsed().as_millis() as u64 + 1
}

/// Whether the reads are to be logged (`VICTORY_KEYHINT_DEBUG=1`).
fn debugging() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_KEYHINT_DEBUG").is_some_and(|v| v != "0"))
}

/// Reads what the player is doing and publishes it when it changed. Its own
/// thread: the title's settings update is where the Cheats tab gets its turn,
/// but it comes rarely, and a legend has to follow the player within a frame
/// or two. The reads are copies of the title's memory, safe from any thread.
pub(crate) fn start(base: usize) {
    let _ = std::thread::Builder::new().name("victory-keyhint".into()).spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(1));
        tracing::info!(base, "keyhint: watching what the player is doing");
        loop {
            update(base);
            std::thread::sleep(std::time::Duration::from_millis(EVERY_MS));
        }
    });
}

fn update(base: usize) {
    let now = millis();
    // No ped, no world yet: the profile picker, a loading screen, the end of
    // a session. The panel is of no use there, and it stays down.
    static IN_WORLD: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    let ped = peek(base + PLAYER_PED, 8).unwrap_or(0);
    let in_world = ped != 0;
    if IN_WORLD.swap(in_world, Relaxed) != in_world {
        feed::publish_in_world(in_world);
        tracing::info!(in_world, "keyhint: the world");
    }
    let controls = read(base);
    if LAST.swap(controls as u8, Relaxed) != controls as u8 {
        feed::publish_controls(controls);
        tracing::info!(?controls, "keyhint: what the player is doing");
    }
    // A probe of the read itself: the ped (always there in the world) beside
    // the vehicle, so a read that cannot work shows at once.
    if debugging() && now.saturating_sub(LAST_LOG.load(Relaxed)) >= 5_000 {
        LAST_LOG.store(now, Relaxed);
        tracing::info!(
            ped = peek(base + PLAYER_PED, 8).unwrap_or(0),
            vehicle = peek(base + PLAYER_VEHICLE, 8).unwrap_or(0),
            ?controls,
            "keyhint: probe"
        );
    }
}

/// What the player is doing, from the player's vehicle and its class.
fn read(base: usize) -> Controls {
    let vehicle = peek(base + PLAYER_VEHICLE, 8).unwrap_or(0) as usize;
    if vehicle == 0 {
        return Controls::Foot;
    }
    let class = peek(vehicle + ENTITY_MODEL_INFO, 8)
        .map(|info| info as usize)
        .filter(|&info| info != 0)
        .and_then(|info| peek(info + MODEL_CLASS, 1))
        .map(|byte| (byte as u8) & 0x1f);
    of_class(class)
}

/// The context a RAGE vehicle class means (`eVehicleClass`: 8 motorcycles,
/// 13 cycles, 14 boats, 15 helicopters, 16 planes; the rest share a car's
/// keys).
fn of_class(class: Option<u8>) -> Controls {
    match class {
        Some(8 | 13) => Controls::Bike,
        Some(14) => Controls::Boat,
        Some(15 | 16) => Controls::Air,
        _ => Controls::Car,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_vehicle_class_picks_the_context() {
        assert_eq!(of_class(Some(8)), Controls::Bike);
        assert_eq!(of_class(Some(13)), Controls::Bike);
        assert_eq!(of_class(Some(14)), Controls::Boat);
        assert_eq!(of_class(Some(15)), Controls::Air);
        assert_eq!(of_class(Some(16)), Controls::Air);
        assert_eq!(of_class(Some(0)), Controls::Car);
        assert_eq!(of_class(Some(6)), Controls::Car);
        assert_eq!(of_class(Some(21)), Controls::Car);
        // A vehicle whose model info cannot be read keeps the car's keys
        // rather than dropping the panel.
        assert_eq!(of_class(None), Controls::Car);
    }
}
