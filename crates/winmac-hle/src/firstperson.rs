//! The title's first-person view (`winmac_game::hooks::FirstPerson`): the
//! settings' `first_person`, its row of the menu, or `F7`.
//!
//! The title's own test for that view is true when its view mode is 2; its
//! camera selector then picks the first-person camera. While the option is
//! on, the mode is kept at 2 from the selector's entry ([`selecting`]),
//! which runs on the title's camera thread; switched off, the value found
//! there is put back.

use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, Ordering};

const FIRST_PERSON: u32 = 2;

static ON: AtomicBool = AtomicBool::new(false);
/// The mode is ours, and what the title's was.
static HELD: AtomicBool = AtomicBool::new(false);
static SAVED: AtomicU32 = AtomicU32::new(0);
static SAVED_REQUEST: AtomicU32 = AtomicU32::new(u32::MAX);
static SAVED_VEHICLE_MODE: AtomicU32 = AtomicU32::new(0);
static SAVED_FORCED_FLAG: AtomicU8 = AtomicU8::new(0);
static SAVED_OVERRIDE_FLAG: AtomicU8 = AtomicU8::new(0);

/// Byte offsets within the title's camera view-state object.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ViewOffsets {
    /// Active `u32` view mode (`+0x98`; `2` selects first person).
    pub view_mode_at: usize,
    /// Requested `i32` view mode (`+0xA8`; `-1` when cleared, `2` for first person).
    pub request_at: usize,
    /// Follow-vehicle `u32` view mode (`+0xB4`; `2` selects first person inside vehicles).
    pub vehicle_mode_at: usize,
    /// Forced-request `u8` flag (`+0xD6`).
    pub forced_flag_at: usize,
    /// Request-override `u8` flag (`+0xEC`; `1` prevents the camera tick from resetting mode `2`).
    pub override_flag_at: usize,
}

/// Sets whether first-person view is active (`crate::settings`).
pub fn set(on: bool) {
    ON.store(on, Ordering::Release);
}

/// Toggles first-person view and returns the new state.
pub fn toggle() -> bool {
    !ON.fetch_xor(true, Ordering::AcqRel)
}

pub fn on() -> bool {
    ON.load(Ordering::Acquire)
}

/// At the entry of the title's camera selector: the view mode at `mode`
/// is made first person while the option is on, and the title's own again
/// once it is off.
///
/// # Safety
/// `mode` is the title's view mode, readable and writable, on the thread
/// that selects the camera.
pub unsafe fn selecting(mode: *mut u32) {
    // SAFETY: the caller's view mode.
    let now = unsafe { mode.read_unaligned() };
    if on() {
        if now != FIRST_PERSON {
            if !HELD.swap(true, Ordering::Relaxed) {
                SAVED.store(now, Ordering::Relaxed);
            }
            // SAFETY: as above.
            unsafe { mode.write_unaligned(FIRST_PERSON) };
        }
    } else if HELD.swap(false, Ordering::Relaxed) {
        // SAFETY: as above.
        unsafe { mode.write_unaligned(SAVED.load(Ordering::Relaxed)) };
    }
}

/// At the entry of the title's camera selector: forces both the active mode
/// and the request / follow-vehicle / override fields of the view-state object
/// at `state` so first-person holds on foot and inside vehicles, then restores
/// the saved fields once disabled.
///
/// # Safety
/// `state` must point to the title's live view-state object with valid
/// readable/writable fields at every offset in `off` on the camera thread.
pub unsafe fn selecting_view(state: usize, off: &ViewOffsets) {
    let mode_ptr = (state + off.view_mode_at) as *mut u32;
    let request_ptr = (state + off.request_at) as *mut u32;
    let vehicle_ptr = (state + off.vehicle_mode_at) as *mut u32;
    let forced_ptr = (state + off.forced_flag_at) as *mut u8;
    let override_ptr = (state + off.override_flag_at) as *mut u8;

    // SAFETY: caller guarantees `state` + `off` point to live fields on the camera thread.
    unsafe {
        let mode = mode_ptr.read_unaligned();
        let request = request_ptr.read_unaligned();
        let vehicle_mode = vehicle_ptr.read_unaligned();
        let forced = forced_ptr.read_unaligned();
        let override_flag = override_ptr.read_unaligned();

        if on() {
            if !HELD.swap(true, Ordering::Relaxed) {
                SAVED.store(mode, Ordering::Relaxed);
                SAVED_REQUEST.store(request, Ordering::Relaxed);
                SAVED_VEHICLE_MODE.store(vehicle_mode, Ordering::Relaxed);
                SAVED_FORCED_FLAG.store(forced, Ordering::Relaxed);
                SAVED_OVERRIDE_FLAG.store(override_flag, Ordering::Relaxed);
            }
            if mode != FIRST_PERSON {
                mode_ptr.write_unaligned(FIRST_PERSON);
            }
            if request != FIRST_PERSON {
                request_ptr.write_unaligned(FIRST_PERSON);
            }
            if vehicle_mode != FIRST_PERSON {
                vehicle_ptr.write_unaligned(FIRST_PERSON);
            }
            if override_flag != 1 {
                override_ptr.write_unaligned(1);
            }
        } else if HELD.swap(false, Ordering::Relaxed) {
            mode_ptr.write_unaligned(SAVED.load(Ordering::Relaxed));
            request_ptr.write_unaligned(SAVED_REQUEST.load(Ordering::Relaxed));
            vehicle_ptr.write_unaligned(SAVED_VEHICLE_MODE.load(Ordering::Relaxed));
            forced_ptr.write_unaligned(SAVED_FORCED_FLAG.load(Ordering::Relaxed));
            override_ptr.write_unaligned(SAVED_OVERRIDE_FLAG.load(Ordering::Relaxed));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    static TEST_LOCK: Mutex<()> = Mutex::new(());

    fn test_offsets() -> ViewOffsets {
        ViewOffsets {
            view_mode_at: 0x98,
            request_at: 0xA8,
            vehicle_mode_at: 0xB4,
            forced_flag_at: 0xD6,
            override_flag_at: 0xEC,
        }
    }

    fn reset_state() {
        set(false);
        HELD.store(false, Ordering::Relaxed);
        SAVED.store(0, Ordering::Relaxed);
        SAVED_REQUEST.store(u32::MAX, Ordering::Relaxed);
        SAVED_VEHICLE_MODE.store(0, Ordering::Relaxed);
        SAVED_FORCED_FLAG.store(0, Ordering::Relaxed);
        SAVED_OVERRIDE_FLAG.store(0, Ordering::Relaxed);
    }

    #[test]
    fn holds_first_person_and_gives_the_titles_mode_back() {
        let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        reset_state();
        let mut mode = 1u32;
        // SAFETY: a u32 of the test's own.
        let mut select = || unsafe {
            selecting(&mut mode);
            mode
        };
        assert_eq!(select(), 1);
        set(true);
        assert_eq!(select(), FIRST_PERSON);
        // Held: a second look does not take 2 for the title's mode.
        assert_eq!(select(), FIRST_PERSON);
        set(false);
        assert_eq!(select(), 1);
        assert_eq!(select(), 1);
    }

    #[repr(align(16))]
    struct MockViewState([u8; 0x100]);

    impl MockViewState {
        fn new(mode: u32, request: i32, vehicle: u32, forced: u8, ovr: u8) -> Self {
            let mut buf = [0u8; 0x100];
            let base = buf.as_mut_ptr() as usize;
            // SAFETY: offsets are inside 0x100 bytes.
            unsafe {
                ((base + 0x98) as *mut u32).write_unaligned(mode);
                ((base + 0xA8) as *mut i32).write_unaligned(request);
                ((base + 0xB4) as *mut u32).write_unaligned(vehicle);
                ((base + 0xD6) as *mut u8).write_unaligned(forced);
                ((base + 0xEC) as *mut u8).write_unaligned(ovr);
            }
            Self(buf)
        }

        fn read(&self) -> (u32, i32, u32, u8, u8) {
            let base = self.0.as_ptr() as usize;
            // SAFETY: offsets are inside 0x100 bytes.
            unsafe {
                (
                    ((base + 0x98) as *const u32).read_unaligned(),
                    ((base + 0xA8) as *const i32).read_unaligned(),
                    ((base + 0xB4) as *const u32).read_unaligned(),
                    ((base + 0xD6) as *const u8).read_unaligned(),
                    ((base + 0xEC) as *const u8).read_unaligned(),
                )
            }
        }
    }

    #[test]
    fn foot_to_vehicle_transition_keeps_first_person_until_toggled_off() {
        let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        reset_state();
        let off = test_offsets();
        let mut vs = MockViewState::new(0, -1, 1, 0, 0);
        let addr = vs.0.as_mut_ptr() as usize;

        // Off from boot: leaves native view-state completely untouched.
        unsafe { selecting_view(addr, &off) };
        assert_eq!(vs.read(), (0, -1, 1, 0, 0));

        // Enable first person on foot.
        set(true);
        unsafe { selecting_view(addr, &off) };
        assert_eq!(vs.read(), (2, 2, 2, 0, 1));

        // Simulate vehicle entry overwriting vehicle_mode (+0xB4) back to 1.
        unsafe { ((addr + 0xB4) as *mut u32).write_unaligned(1) };
        unsafe { selecting_view(addr, &off) };
        assert_eq!(vs.read(), (2, 2, 2, 0, 1));

        // Toggle off: restores original pre-first-person values once.
        set(false);
        unsafe { selecting_view(addr, &off) };
        assert_eq!(vs.read(), (0, -1, 1, 0, 0));

        // Further title mutations stay untouched while off.
        unsafe { ((addr + 0xB4) as *mut u32).write_unaligned(2) };
        unsafe { selecting_view(addr, &off) };
        assert_eq!(vs.read(), (0, -1, 2, 0, 0));
    }

    #[test]
    fn toggle_inside_vehicle_activates_and_restores_cleanly() {
        let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        reset_state();
        let off = test_offsets();
        let mut vs = MockViewState::new(1, -1, 1, 1, 0);
        let addr = vs.0.as_mut_ptr() as usize;

        set(true);
        unsafe { selecting_view(addr, &off) };
        assert_eq!(vs.read(), (2, 2, 2, 1, 1));

        // Even if active mode was already 2 while request/vehicle/override were unset, re-arming holds all fields.
        set(false);
        unsafe { selecting_view(addr, &off) };
        assert_eq!(vs.read(), (1, -1, 1, 1, 0));

        unsafe { ((addr + 0x98) as *mut u32).write_unaligned(2) };
        set(true);
        unsafe { selecting_view(addr, &off) };
        assert_eq!(vs.read(), (2, 2, 2, 1, 1));
        set(false);
        unsafe { selecting_view(addr, &off) };
        assert_eq!(vs.read(), (2, -1, 1, 1, 0));
    }
}
