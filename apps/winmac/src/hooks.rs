//! The hooks placed in the title's own code. For the Metal structures'
//! memory (`WINMAC_METAL_RT_FREE`): the table is the profile's `[bvh]`, else
//! `winmac_game::hooks` (`crate::tables::bvh`). For the crowd and traffic
//! densities and the draw distance (`winmac_hle::population`): the table is
//! `winmac_game::hooks`. The detours are the loader's.

use std::sync::atomic::{AtomicUsize, Ordering};

/// `xmem_alloc_wc_256_or_break` and `xmem_free_bvh` as they were.
static BVH_ALLOC: AtomicUsize = AtomicUsize::new(0);
static BVH_FREE: AtomicUsize = AtomicUsize::new(0);

/// Beside `xmem_alloc_wc_256_or_break(size)`: the function as it was makes the block, and the
/// layer remembers it (`winmac_gpu::bvh::structure_block`). The title's structure memory
/// stays the title's.
extern "system" fn bvh_alloc(size: u64) -> u64 {
    // SAFETY: the function as it was, which takes the size and returns the address.
    let original: extern "system" fn(u64) -> u64 = unsafe { std::mem::transmute(BVH_ALLOC.load(Ordering::Acquire)) };
    let at = original(size);
    winmac_hle::bvh::structure_block(at, size);
    at
}

/// Beside `xmem_free_bvh(memory)`: the layer ends what it holds at the address
/// (`winmac_gpu::bvh::structure_freed`), then the function as it was gives the memory back;
/// its `rax` is passed back.
extern "system" fn bvh_freed(memory: u64) -> u64 {
    winmac_hle::bvh::structure_freed(memory);
    // SAFETY: the function as it was, which takes the address.
    let original: extern "system" fn(u64) -> u64 = unsafe { std::mem::transmute(BVH_FREE.load(Ordering::Acquire)) };
    original(memory)
}

/// mac (`WINMAC_METAL_RT`): where the title counts its failed allocations of structure memory, for the
/// counters' line.
/// Read only where the structure memory's alloc is the code the table names.
pub fn bvh_failures(base: usize) {
    let Ok(Some((table, _))) = crate::tables::bvh(None) else { return };
    let (alloc, Some(at)) = (&table.alloc, table.alloc_fail) else { return };
    // SAFETY: the image is mapped at `base`; the entry's bytes are read.
    if unsafe { std::slice::from_raw_parts((base + alloc.rva) as *const u8, alloc.entry.len()) } == &alloc.entry[..] {
        winmac_hle::bvh::alloc_failures_at(base + at);
    }
}

/// mac (`WINMAC_METAL_RT_FREE=1`): detours `xmem_alloc_wc_256_or_break`
/// and `xmem_free_bvh` in the image at `base`, both or neither (both entries compared first),
/// to observe them, and gives `winmac_gpu::bvh` the structure arena's global. Call before the
/// title runs.
pub fn bvh_memory(base: usize) -> bool {
    let (table, origin) = match crate::tables::bvh(None) {
        Ok(Some(found)) => found,
        Ok(None) => {
            tracing::warn!("hook: none in the table (xmem_alloc_wc_256_or_break, xmem_free_bvh, g_mem_bvh_arena_q): WINMAC_METAL_RT_FREE does nothing");
            return false;
        }
        Err(why) => {
            tracing::warn!("hook: {why}: WINMAC_METAL_RT_FREE does nothing");
            return false;
        }
    };
    let (alloc, free) = (&table.alloc, &table.free);
    // SAFETY: the image is mapped at `base`; each entry's bytes are read.
    let differs = [("xmem_alloc_wc_256_or_break", alloc), ("xmem_free_bvh", free)]
        .into_iter()
        .find(|(_, f)| unsafe { std::slice::from_raw_parts((base + f.rva) as *const u8, f.entry.len()) } != &f.entry[..]);
    if let Some((name, f)) = differs {
        tracing::warn!("hook: {name} at title+{:#x} is not the code the table names ({origin}): WINMAC_METAL_RT_FREE does nothing", f.rva);
        return false;
    }
    winmac_hle::bvh::arena_at(base + table.arena);
    if let Some(at) = table.alloc_fail {
        winmac_hle::bvh::alloc_failures_at(base + at);
    }
    let placed = [
        ("xmem_alloc_wc_256_or_break", alloc, bvh_alloc as *const () as usize, &BVH_ALLOC),
        ("xmem_free_bvh", free, bvh_freed as *const () as usize, &BVH_FREE),
    ];
    for (name, f, hook, original) in placed {
        // SAFETY: the image is mapped at `base`, its entries compared above (the code the table names), and
        // no title code runs yet. Each detour alone only observes and runs the function as it was.
        match unsafe { winmac_loader::detour(base + f.rva, &f.entry, &f.rip_relative, hook, original) } {
            Ok(()) => tracing::debug!("hook: {name} at title+{:#x} (Metal structures' frees)", f.rva),
            Err(e) => {
                tracing::warn!("hook: {name} at title+{:#x} not placed: {e}", f.rva);
                return false;
            }
        }
    }
    println!("metal rt       the title's structure memory's alloc and free are observed ({origin}; WINMAC_METAL_RT_FREE=1)");
    true
}

/// The density getters as they were.
static ORIG_CROWD_ACTIVE: AtomicUsize = AtomicUsize::new(0);
static ORIG_CROWD: AtomicUsize = AtomicUsize::new(0);
static ORIG_CROWD_PLACES: AtomicUsize = AtomicUsize::new(0);
static ORIG_TRAFFIC: AtomicUsize = AtomicUsize::new(0);
static ORIG_TRAFFIC_PARKED: AtomicUsize = AtomicUsize::new(0);

/// What each group's answers are multiplied by (`winmac_hle::population` keeps them).
static SCALE_CROWD_ACTIVE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1.0_f32.to_bits());
static SCALE_CROWD: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1.0_f32.to_bits());
static SCALE_TRAFFIC: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1.0_f32.to_bits());

// The getter as it was, then its answer in xmm0 times the scale.
macro_rules! density_hook {
    ($name:ident, $orig:ident, $scale:ident) => {
        #[unsafe(naked)]
        extern "C" fn $name() {
            core::arch::naked_asm!(
                "pushfq",
                "sub rsp, 0x20",
                "call qword ptr [rip + {orig}]",
                "vmulss xmm0, xmm0, dword ptr [rip + {scale}]",
                "add rsp, 0x20",
                "popfq",
                "ret",
                orig = sym $orig,
                scale = sym $scale,
            )
        }
    };
}

density_hook!(crowd_active_hook, ORIG_CROWD_ACTIVE, SCALE_CROWD_ACTIVE);
density_hook!(crowd_hook, ORIG_CROWD, SCALE_CROWD);
density_hook!(crowd_places_hook, ORIG_CROWD_PLACES, SCALE_CROWD);
density_hook!(traffic_hook, ORIG_TRAFFIC, SCALE_TRAFFIC);
density_hook!(traffic_parked_hook, ORIG_TRAFFIC_PARKED, SCALE_TRAFFIC);

type DensityHook<'a> = (&'a str, &'a winmac_game::hooks::Function, usize, &'a AtomicUsize);

/// Whether every function of `group` starts in the image at `base` with the bytes the table has.
fn group_matches(base: usize, group: &[DensityHook]) -> bool {
    group.iter().all(|&(name, f, _, _)| {
        // SAFETY: the image is mapped at `base`; the entry's bytes are read.
        let same = unsafe { std::slice::from_raw_parts((base + f.rva) as *const u8, f.entry.len()) } == f.entry;
        if !same {
            tracing::warn!("hook: {name} at title+{:#x} is not the code the table names", f.rva);
        }
        same
    })
}

/// Detours every function of `group`; `false` at the first not placed.
fn place_group(base: usize, group: &[DensityHook]) -> bool {
    group.iter().all(|&(name, f, hook, original)| {
        // SAFETY: the image is mapped at `base`, the group's entries were compared with the table
        // (`group_matches`), and no title code runs yet. Each detour runs the function as it was.
        match unsafe { winmac_loader::detour(base + f.rva, f.entry, f.rip_relative, hook, original) } {
            Ok(()) => {
                tracing::debug!("hook: {name} at title+{:#x}", f.rva);
                true
            }
            Err(e) => {
                tracing::warn!("hook: {name} at title+{:#x} not placed: {e}", f.rva);
                false
            }
        }
    })
}

/// `WINMAC_CROWD_DENSITY`, `WINMAC_TRAFFIC_DENSITY`: detours the title's density getters in the image at
/// `base`, a group only where its switch is set and every entry of the group is the code the table
/// names (all compared before any is written). A group not placed stays at 1. Call before the title runs.
pub fn population(base: usize) {
    winmac_hle::population::read_switches();
    let (crowd_asked, traffic_asked) = (winmac_hle::population::crowd_asked(), winmac_hle::population::traffic_asked());
    if !crowd_asked && !traffic_asked {
        return;
    }
    let Some(p) = winmac_game::hooks::hooks().population.as_ref() else {
        tracing::warn!("hook: none in the table (the density getters): WINMAC_CROWD_DENSITY and WINMAC_TRAFFIC_DENSITY do nothing");
        return;
    };
    let crowd: [DensityHook; 3] = [
        ("the crowd's active share", &p.crowd_active, crowd_active_hook as *const () as usize, &ORIG_CROWD_ACTIVE),
        ("the crowd density", &p.crowd, crowd_hook as *const () as usize, &ORIG_CROWD),
        ("the crowd density at set places", &p.crowd_places, crowd_places_hook as *const () as usize, &ORIG_CROWD_PLACES),
    ];
    let traffic: [DensityHook; 2] = [
        ("the traffic density", &p.traffic, traffic_hook as *const () as usize, &ORIG_TRAFFIC),
        ("the parked traffic density", &p.traffic_parked, traffic_parked_hook as *const () as usize, &ORIG_TRAFFIC_PARKED),
    ];
    let crowd_ok = crowd_asked && group_matches(base, &crowd) && place_group(base, &crowd);
    let traffic_ok = traffic_asked && group_matches(base, &traffic) && place_group(base, &traffic);
    winmac_hle::population::set_hook_targets(&SCALE_CROWD_ACTIVE, &SCALE_CROWD, &SCALE_TRAFFIC);
    winmac_hle::population::mark_hooked(crowd_ok, traffic_ok);
    let says = |asked: bool, ok: bool, value: f32| match (asked, ok) {
        (false, _) => "not set, no hook".to_owned(),
        (true, false) => "1, its hooks not placed".to_owned(),
        (true, true) => value.to_string(),
    };
    println!(
        "population     crowd density {}, traffic density {} (WINMAC_CROWD_DENSITY, WINMAC_TRAFFIC_DENSITY)",
        says(crowd_asked, crowd_ok, winmac_hle::population::crowd()),
        says(traffic_asked, traffic_ok, winmac_hle::population::traffic()),
    );
}

/// `WINMAC_DRAW_SCALE`: holds the title's world detail distance scale at the title's own value times the
/// switch (`winmac_hle::population::hold_detail`). The global is found from the start-up code that stores
/// it, and only where that code is what the table names; no title code is changed. Call before the title runs.
pub fn draw_scale(base: usize) {
    let Some(scale) = winmac_hle::population::draw_scale() else { return };
    let Some(store) = winmac_game::hooks::hooks().detail_scale.as_ref() else {
        tracing::warn!("hook: none in the table (the world detail scale): WINMAC_DRAW_SCALE does nothing");
        return;
    };
    // SAFETY: the image is mapped at `base`; the code's bytes are read.
    let code = unsafe { std::slice::from_raw_parts((base + store.rva) as *const u8, store.code.len()) };
    let Some(at) = (code == store.code).then(|| store.global(code)).flatten() else {
        tracing::warn!("hook: the code at title+{:#x} is not the code the table names: WINMAC_DRAW_SCALE does nothing", store.rva);
        return;
    };
    // SAFETY: the f32 global the title's own start-up code stores, in the image mapped for the process's life.
    unsafe { winmac_hle::population::hold_detail(base + at, scale) };
    println!("draw distance  the world detail scale is held at {scale} of the title's own (WINMAC_DRAW_SCALE)");
}

static SETTINGS_APPLY: AtomicUsize = AtomicUsize::new(0);
static PRESET_KIND: std::sync::OnceLock<winmac_game::hooks::GraphicsPreset> = std::sync::OnceLock::new();
static OUTPUT_SIZE_OVERRIDE: std::sync::OnceLock<(u32, u32)> = std::sync::OnceLock::new();
static RENDER_SIZE_ORIG: AtomicUsize = AtomicUsize::new(0);
static RENDER_SCALE_BITS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Detour of `frame_settings_mgr_apply(manager, settings, flag)`: enforces `WINMAC_GRAPHICS_PRESET`
/// overrides (and strict 30 FPS limit) inside the title's `0x6F8`-byte settings block before applying.
extern "system" fn settings_applied(manager: usize, settings: *mut u8, flag: u32) -> u64 {
    if !settings.is_null()
        && let Some(&preset) = PRESET_KIND.get()
    {
        // SAFETY: `frame_settings_mgr_apply` takes the title's live `0x6F8`-byte settings block.
        let block = unsafe { std::slice::from_raw_parts_mut(settings, winmac_game::hooks::SETTINGS_BLOCK_LEN) };
        static LOGGED_BEFORE: std::sync::Once = std::sync::Once::new();
        LOGGED_BEFORE.call_once(|| {
            let defaults = winmac_game::hooks::describe_block_fields(block);
            tracing::info!(defaults = %defaults, "Series S initial settings before preset");
        });
        let written = winmac_game::hooks::apply_preset_to_block(block, preset);
        if let Some(&(ow, oh)) = OUTPUT_SIZE_OVERRIDE.get() {
            let _ = winmac_game::hooks::apply_output_size_to_block(block, ow, oh);
        }
        static LOGGED: std::sync::Once = std::sync::Once::new();
        LOGGED.call_once(|| {
            tracing::info!(
                preset = preset.as_str(),
                fields = written,
                output_size = ?OUTPUT_SIZE_OVERRIDE.get(),
                "graphics preset applied inside frame_settings_mgr_apply"
            );
        });
    }
    // SAFETY: pointer written by `winmac_loader::detour` before any title thread executes.
    let original: extern "system" fn(usize, *mut u8, u32) -> u64 =
        unsafe { std::mem::transmute(SETTINGS_APPLY.load(Ordering::Acquire)) };
    original(manager, settings, flag)
}

/// Detour of `frame_upscaler_fsr_render_size(fsr, width, height, out_width, out_height)`:
/// replaces output internal render dimensions with `WINMAC_RENDER_SCALE * out` aligned to 16 px.
extern "system" fn fsr_render_size(
    fsr: usize,
    width: *mut i32,
    height: *mut i32,
    out_width: i32,
    out_height: i32,
) -> i32 {
    // SAFETY: pointer written by `winmac_loader::detour` before any title thread executes.
    let original: extern "system" fn(usize, *mut i32, *mut i32, i32, i32) -> i32 =
        unsafe { std::mem::transmute(RENDER_SIZE_ORIG.load(Ordering::Acquire)) };
    let orig_h = original(fsr, width, height, out_width, out_height);
    let scale = f64::from_bits(RENDER_SCALE_BITS.load(Ordering::Acquire));
    if width.is_null() || height.is_null() || out_width <= 0 || out_height <= 0 || scale <= 0.0 {
        return orig_h;
    }
    let (w, h) = winmac_game::hooks::scaled_render_size(out_width, out_height, scale);
    // SAFETY: `width` and `height` are valid writable out-parameters populated by `original`.
    unsafe {
        width.write(w);
        height.write(h);
    }
    static LOGGED: std::sync::Once = std::sync::Once::new();
    LOGGED.call_once(|| {
        tracing::info!(
            out_width,
            out_height,
            render_width = w,
            render_height = h,
            scale,
            "WINMAC_RENDER_SCALE applied in frame_upscaler_fsr_render_size"
        );
    });
    h
}

/// Installs opt-in graphics preset (`WINMAC_GRAPHICS_PRESET=low|ultralow`) and internal render-scale
/// (`WINMAC_RENDER_SCALE=<0.25..1.0>`) detours before title execution begins.
pub fn graphics_tuning(base: usize) {
    let hooks = winmac_game::hooks::hooks();

    if let Some((ow, oh)) = winmac_game::hooks::parse_output_size(
        std::env::var("WINMAC_OUTPUT_SIZE").ok().as_deref(),
    ) {
        let series_x = std::env::var("WINMAC_CONSOLE")
            .ok()
            .is_some_and(|v| v.trim().eq_ignore_ascii_case("series-x"));
        let is_stock = (!series_x && (ow, oh) == (1920, 1080))
            || (series_x && (ow, oh) == (3840, 2160));
        let pool_ok = if is_stock {
            true
        } else {
            let pool = winmac_game::hooks::ui_pool_bytes_for(ow, oh).to_le_bytes();
            let (rva, stock) = if series_x {
                (winmac_game::hooks::UI_POOL_SERIES_X_RVA, winmac_game::hooks::UI_POOL_SERIES_X_STOCK)
            } else {
                (winmac_game::hooks::UI_POOL_SERIES_S_RVA, winmac_game::hooks::UI_POOL_SERIES_S_STOCK)
            };
            let rep = [stock[0], pool[0], pool[1], pool[2], pool[3]];
            let ok = winmac_loader::patch_code(base as u64, rva, &stock, &rep);
            if ok {
                println!(
                    "ui memory pool : {} MiB for {ow}x{oh} at title+{rva:#x}",
                    u32::from_le_bytes(pool) >> 20
                );
            } else {
                tracing::warn!("hook: UI pool at title+{rva:#x} did not match stock bytes; skipping WINMAC_OUTPUT_SIZE");
            }
            ok
        };
        if pool_ok {
            let _ = OUTPUT_SIZE_OVERRIDE.set((ow, oh));
        }
    }

    if let Some(preset) = winmac_game::hooks::GraphicsPreset::parse(
        std::env::var("WINMAC_GRAPHICS_PRESET").ok().as_deref(),
    ) && let Some(f) = hooks.settings_apply
    {
        let _ = PRESET_KIND.set(preset);
        // SAFETY: image mapped at `base`, prologue checked inside `detour`, no title thread running yet.
        match unsafe { winmac_loader::detour(base + f.rva, f.entry, f.rip_relative, settings_applied as *const () as usize, &SETTINGS_APPLY) } {
            Ok(()) => println!("graphics preset: {} enforced at frame_settings_mgr_apply (title+{:#x})", preset.as_str(), f.rva),
            Err(e) => tracing::warn!("hook: frame_settings_mgr_apply at title+{:#x} not placed: {e}", f.rva),
        }
    }

    if let Some(scale) = winmac_game::hooks::parse_render_scale(
        std::env::var("WINMAC_RENDER_SCALE").ok().as_deref(),
    ) && let Some(f) = hooks.render_size
    {
        RENDER_SCALE_BITS.store(scale.to_bits(), Ordering::Release);
        // SAFETY: image mapped at `base`, prologue checked inside `detour`, no title thread running yet.
        match unsafe { winmac_loader::detour(base + f.rva, f.entry, f.rip_relative, fsr_render_size as *const () as usize, &RENDER_SIZE_ORIG) } {
            Ok(()) => println!("render scale   : {:.2}x enforced at frame_upscaler_fsr_render_size (title+{:#x})", scale, f.rva),
            Err(e) => tracing::warn!("hook: frame_upscaler_fsr_render_size at title+{:#x} not placed: {e}", f.rva),
        }
    }
}
