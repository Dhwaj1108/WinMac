//! The hooks we place in the title's own code: where each
//! function is, what its first instructions are (the signature a detour
//! checks before it writes, and what it moves), and what the function
//! means to us.

/// A title function to detour.
#[derive(Debug, Clone, Copy)]
pub struct Function {
    /// Its offset in the image.
    pub rva: usize,
    /// Its first whole instructions, five bytes or more: what the detour's
    /// jump displaces. None is a relative branch or a branch's target.
    pub entry: &'static [u8],
    /// Offsets in `entry` of the 32-bit displacements of RIP-relative
    /// operands.
    pub rip_relative: &'static [usize],
}

/// A small fixed code patch at a known RVA.
#[derive(Debug, Clone, Copy)]
pub struct Load {
    pub rva: usize,
    pub old: &'static [u8],
    pub new: &'static [u8],
}

/// Weather progression and seasonal schedule hook table.
#[derive(Debug, Clone, Copy)]
pub struct Weather {
    pub overtime_persist_patch: Load,
    pub clear_weather_persist: Function,
    pub reset_weather_overrides: Function,
    pub find_weather_in_season: Function,
    pub handoff_to_dynamic: Function,
    pub eval_offset_hours: Function,
    pub get_prev_day_pattern: Function,
    pub update_dynamic: Function,
    pub update_overtime: Function,
    pub weather_clock_save: Function,
    pub weather_clock_load: Function,
    pub calls: WeatherCalls,
    pub globals: WeatherGlobals,
    pub story_stages: [(u32, u32, u32); 5],
}

/// Title functions called by the weather fix, by offset in the image.
#[derive(Debug, Clone, Copy)]
pub struct WeatherCalls {
    pub lock_mutex: usize,
    pub unlock_mutex: usize,
    pub condition_is_active: usize,
    pub get_ms_per_game_min: usize,
    pub eval_dynamic_at_date: usize,
    pub set_weather_cycle_season: usize,
    pub clear_forced_weather: usize,
    pub start_overtime_weather: usize,
    pub find_segment_end_time: usize,
    pub find_segment_start_time: usize,
    pub get_time_scale_for_tod: usize,
    pub frac_day_to_hms: usize,
    pub diff_seconds: usize,
    pub add_seconds: usize,
    pub add_days: usize,
    pub epoch_seconds: usize,
    pub days_since_year: usize,
}

/// Title globals read or updated by the weather fix, by offset in the image.
#[derive(Debug, Clone, Copy)]
pub struct WeatherGlobals {
    pub story_cond_slots: usize,
    pub story_cond_table_ptr: usize,
    pub script_mutex: usize,
    pub atmos_preset_mgr_ptr: usize,
    pub on_mission_flag: usize,
    pub clock_paused_flag: usize,
    pub clock: usize,
    pub frame_dt: usize,
    pub clock_time_scale: usize,
    pub day_offset: usize,
    pub time_offset: usize,
    pub over_type_idx: usize,
    pub over_dur_ms: usize,
    pub over_rem_ms: usize,
    pub release_dur: usize,
    pub persist_after_over: usize,
    pub release_pending: usize,
    pub hold_until_epoch_sec: usize,
    pub force_type_idx: usize,
    pub freeze_weather: usize,
    pub script_trans_prev: usize,
    pub script_trans_next: usize,
    pub override_type_idx: usize,
    pub transition_frac: usize,
    pub day_patterns_ptr: usize,
    pub day_patterns_count: usize,
    pub weather_sets_ptr: usize,
    pub weather_set_count: usize,
    pub active_cycle_idx: usize,
    pub active_season_idx: usize,
}

/// The title's first-person camera selector hook (`winmac_hle::firstperson`).
#[derive(Debug, Clone, Copy)]
pub struct FirstPerson {
    /// The camera selector on the title's camera thread.
    pub select: Function,
    /// Offset in the image of the no-argument view-state accessor.
    pub view_state: usize,
    /// Offset of the `u32` view mode inside the view-state object.
    pub view_mode_at: usize,
    /// Offset of the `i32` requested view mode inside the view-state object.
    pub request_at: usize,
    /// Offset of the `u32` follow-vehicle view mode inside the view-state object.
    pub vehicle_mode_at: usize,
    /// Offset of the `u8` forced-request flag inside the view-state object.
    pub forced_flag_at: usize,
    /// Offset of the `u8` override flag inside the view-state object.
    pub override_flag_at: usize,
}

/// The darker vignette when aiming or moving fast (`aim_vignette`).
#[derive(Debug, Clone, Copy)]
pub struct AimVignette {
    /// Offsets in the image of the two blocks' guards, each ending in `jne rel8` (`75 xx`).
    pub guards: [(usize, &'static [u8]); 2],
}

impl AimVignette {
    /// Offsets in the image of the two guards' `jne rel8`.
    pub const fn jumps(&self) -> [usize; 2] {
        let [(aim, a), (fast, f)] = self.guards;
        [aim + a.len() - 2, fast + f.len() - 2]
    }
}

/// The title's graphics settings manager (`frame_settings_mgr_apply` and `needs_update`).
#[derive(Debug, Clone, Copy)]
pub struct SettingsManager {
    pub apply: Function,
    pub needs_update: Function,
    pub current_at: usize,
    pub pending_flag_at: usize,
    pub set_slot: usize,
}

/// Bounded append guard for the 47,500-entry instance array (`WINMAC_INSTANCE_LIST_GUARD=1`).
#[derive(Debug, Clone, Copy)]
pub struct InstanceList {
    pub add: Function,
    /// Start of the 32-byte records, relative to the image.
    pub first: usize,
    /// RVA of the next-record pointer immediately after the array.
    pub end_at: usize,
}

/// The hooks in the title's code.
#[derive(Debug, Clone, Copy)]
pub struct Hooks {
    /// `xmem_alloc_wc_256_or_break(size) -> address`: a
    /// block of ray-tracing structure memory from the write-combined heap. Its callers: the
    /// structure arena's block, each top level's block, the cube's and the quad's. Detoured
    /// with `bvh_free`, or neither is.
    pub bvh_alloc: Option<Function>,
    /// `xmem_free_bvh(memory)`: gives the memory of a ray-tracing structure back (to the
    /// structure arena when the arena's owns entry says it holds it, else to the
    /// write-combined heap); every caller delays it past the GPU's last use.
    pub bvh_free: Option<Function>,
    /// Offset in the image of `g_mem_bvh_arena_q`: the ray-tracing structure arena, an
    /// allocator object (null before it is made and after the device's end) whose vtable entry
    /// +0x48 takes (this, address) and returns, under a lock of the title's, the size of the
    /// range it handed out there, 0 for an address it did not hand out, and entry +0xC0 (this,
    /// address) whether the address lies in its block (`winmac_gpu::bvh`).
    pub bvh_arena: Option<usize>,
    /// Offset in the image of `g_mem_bvh_alloc_fail_count_q`: two qwords counting the title's
    /// failed allocations of structure memory.
    pub bvh_alloc_fail: Option<usize>,
    /// The title's crowd and traffic density getters, whose answers the density options scale
    /// (`winmac_hle::population`).
    pub population: Option<Population>,
    /// Where the title's start-up stores its world detail distance scale, which the draw
    /// distance option holds (`winmac_hle::population`).
    pub detail_scale: Option<ScaleStore>,
    /// Weather progression and seasonal schedule hooks (`WINMAC_WEATHER_FIX`, `WINMAC_RAIN_FIX`).
    pub weather: Option<Weather>,
    /// The title's camera selector for first-person view (`winmac_hle::firstperson`).
    pub first_person: Option<FirstPerson>,
    /// The aim and speed vignette's two guard blocks (`aim_vignette`).
    pub aim_vignette: Option<AimVignette>,
    /// The title's frame settings manager (for `motion_blur`, `motion_blur_limit`, `motion_blur_scale`).
    pub settings: Option<SettingsManager>,
    /// Bounded append guard for the 47,500-entry instance array (`WINMAC_INSTANCE_LIST_GUARD=1`).
    pub instance_list: Option<InstanceList>,
    /// `frame_settings_mgr_apply(manager, settings, flag) -> u64`: commits the title's `0x6F8`-byte
    /// settings block before graphics/render passes read from it.
    pub settings_apply: Option<Function>,
    /// `frame_upscaler_fsr_render_size(fsr, *width, *height, out_width, out_height) -> height`:
    /// picks the internal 3D render size passed to FidelityFX.
    pub render_size: Option<Function>,
}

/// The title's density getters. Each returns a `f32` multiplier in `xmm0`; a detour runs the
/// getter as it was and multiplies its answer. Three are the crowd's (the share of the wanted
/// crowd that is active, the ambient density, the density at set places) and two the
/// traffic's (on the road, parked). A group is detoured whole or not at all.
#[derive(Debug, Clone, Copy)]
pub struct Population {
    /// The share of the wanted crowd that is active, `0..=1.0`.
    pub crowd_active: Function,
    /// The ambient crowd density (a leaf).
    pub crowd: Function,
    /// The crowd density at set places (a leaf).
    pub crowd_places: Function,
    /// The density of vehicles on the road (a leaf).
    pub traffic: Function,
    /// The density of parked vehicles (a leaf).
    pub traffic_parked: Function,
}

/// Code that stores a `f32` global through a RIP-relative operand: the global is found from
/// the code, where the code is what is written here.
#[derive(Debug, Clone, Copy)]
pub struct ScaleStore {
    /// The code's offset in the image.
    pub rva: usize,
    /// The code, up to the end of the instruction that stores the global.
    pub code: &'static [u8],
    /// Offset in `code` of that instruction's 32-bit displacement, its last four bytes.
    pub displacement: usize,
}

impl ScaleStore {
    /// The global's offset in the image, from `code` as read from the image.
    pub fn global(&self, code: &[u8]) -> Option<usize> {
        let d = code.get(self.displacement..self.displacement + 4)?;
        let d = i32::from_le_bytes([d[0], d[1], d[2], d[3]]) as i64;
        usize::try_from(self.rva as i64 + self.code.len() as i64 + d).ok()
    }
}

const HOOKS: Hooks = Hooks {
    // sub rsp, 28h; mov dl, 1.
    bvh_alloc: Some(Function { rva: 0x56A_BF90, entry: &[0x48, 0x83, 0xEC, 0x28, 0xB2, 0x01], rip_relative: &[] }),
    // A push and the frame's allocation.
    bvh_free: Some(Function { rva: 0xBF_AFB0, entry: &[0x56, 0x48, 0x83, 0xEC, 0x20], rip_relative: &[] }),
    bvh_arena: Some(0x842_0808),
    bvh_alloc_fail: Some(0x840_DB20),
    population: Some(Population {
        // sub rsp, 48h; vmovaps [rsp+30h], xmm7.
        crowd_active: Function {
            rva: 0x4_0580,
            entry: &[0x48, 0x83, 0xEC, 0x48, 0xC5, 0xF8, 0x29, 0x7C, 0x24, 0x30],
            rip_relative: &[],
        },
        // The four leaves each start with vmovss xmm0, [rip+disp32].
        crowd: Function { rva: 0x4ED_4F00, entry: &[0xC5, 0xFA, 0x10, 0x05, 0x78, 0x09, 0xF0, 0x01], rip_relative: &[4] },
        crowd_places: Function { rva: 0xE_9F40, entry: &[0xC5, 0xFA, 0x10, 0x05, 0x3C, 0xB9, 0xCE, 0x06], rip_relative: &[4] },
        traffic: Function { rva: 0x513_F300, entry: &[0xC5, 0xFA, 0x10, 0x05, 0x0C, 0x8A, 0x36, 0x05], rip_relative: &[4] },
        traffic_parked: Function { rva: 0x4F5_66A0, entry: &[0xC5, 0xFA, 0x10, 0x05, 0x78, 0x16, 0x55, 0x05], rip_relative: &[4] },
    }),
    // sub rsp, 28h; vbroadcastss xmm0, [rip+disp32]; vmovups [rip+disp32], xmm0.
    detail_scale: Some(ScaleStore {
        rva: 0x1DF_5040,
        code: &[
            0x48, 0x83, 0xEC, 0x28, 0xC4, 0xE2, 0x79, 0x18, 0x05, 0x8B, 0x1E, 0x1D, 0x04, 0xC5, 0xF8, 0x11, 0x05, 0xAB, 0x91,
            0x36, 0x08,
        ],
        displacement: 17,
    }),
    weather: Some(Weather {
        // `mov r8b, 1` -> `mov r8b, bl` inside SET_WEATHER_TYPE (honors bPersist=0 on overtime transitions).
        overtime_persist_patch: Load {
            rva: 0x3E9_5141,
            old: &[0x41, 0xB0, 0x01],
            new: &[0x41, 0x88, 0xD8],
        },
        // mov ecx, [rip + 0x06C8DCB6] (m_forceTypeIndex).
        clear_weather_persist: Function {
            rva: 0x3EB_8510,
            entry: &[0x8B, 0x0D, 0xB6, 0xDC, 0xC8, 0x06],
            rip_relative: &[2],
        },
        // push rsi; sub rsp, 20h.
        reset_weather_overrides: Function {
            rva: 0x3E8_FC40,
            entry: &[0x56, 0x48, 0x83, 0xEC, 0x20],
            rip_relative: &[],
        },
        // push r15, r14, r13.
        find_weather_in_season: Function {
            rva: 0x237_0A60,
            entry: &[0x41, 0x57, 0x41, 0x56, 0x41, 0x55],
            rip_relative: &[],
        },
        // push rsi, rdi, rbx; sub rsp, 40h.
        handoff_to_dynamic: Function {
            rva: 0x237_0C10,
            entry: &[0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x40],
            rip_relative: &[],
        },
        // sub rsp, 38h; mov r8, rdx.
        eval_offset_hours: Function {
            rva: 0x237_0E40,
            entry: &[0x48, 0x83, 0xEC, 0x38, 0x49, 0x89, 0xD0],
            rip_relative: &[],
        },
        // mov edx, [rcx]; mov rax, [rip + 0x087D562F] (m_weatherSetsPtr).
        get_prev_day_pattern: Function {
            rva: 0x237_0F00,
            entry: &[0x8B, 0x11, 0x48, 0x8B, 0x05, 0x2F, 0x56, 0x7D, 0x08],
            rip_relative: &[5],
        },
        // push rsi; sub rsp, 50h.
        update_dynamic: Function {
            rva: 0x237_0F50,
            entry: &[0x56, 0x48, 0x83, 0xEC, 0x50],
            rip_relative: &[],
        },
        // push r14, rsi, rdi, rbx.
        update_overtime: Function {
            rva: 0x237_1B40,
            entry: &[0x41, 0x56, 0x56, 0x57, 0x53],
            rip_relative: &[],
        },
        // push rsi, rdi; sub rsp, 28h.
        weather_clock_save: Function {
            rva: 0x288_0CB0,
            entry: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x28],
            rip_relative: &[],
        },
        // push rsi; sub rsp, 20h.
        weather_clock_load: Function {
            rva: 0x288_0D50,
            entry: &[0x56, 0x48, 0x83, 0xEC, 0x20],
            rip_relative: &[],
        },
        calls: WeatherCalls {
            lock_mutex: 0x000_4B40,
            unlock_mutex: 0x4D9_DAB0,
            condition_is_active: 0x00F_CE80,
            get_ms_per_game_min: 0x036_39B0,
            eval_dynamic_at_date: 0x158_12E0,
            set_weather_cycle_season: 0x237_0890,
            clear_forced_weather: 0x237_0E70,
            start_overtime_weather: 0x237_0EB0,
            find_segment_end_time: 0x237_1ED0,
            find_segment_start_time: 0x237_1F30,
            get_time_scale_for_tod: 0x434_5340,
            frac_day_to_hms: 0x4EB_B950,
            diff_seconds: 0x51A_CF50,
            add_seconds: 0x51A_CFB0,
            add_days: 0x51A_D0A0,
            epoch_seconds: 0x535_1DC0,
            days_since_year: 0x535_1DF0,
        },
        globals: WeatherGlobals {
            story_cond_slots: 0x9DF_7A28,
            story_cond_table_ptr: 0x9DF_7A30,
            script_mutex: 0xAAD_44E0,
            atmos_preset_mgr_ptr: 0x856_E340,
            on_mission_flag: 0x9E4_0E38,
            clock_paused_flag: 0x7F0_28B3,
            clock: 0xAB5_CDC0,
            frame_dt: 0xABB_EF4C,
            clock_time_scale: 0xAB4_9E78,
            day_offset: 0xAB4_6140,
            time_offset: 0xAB4_6144,
            over_type_idx: 0xAB4_61B0,
            over_dur_ms: 0xAB4_61B4,
            over_rem_ms: 0xAB4_61B8,
            release_dur: 0xAB4_61C0,
            persist_after_over: 0xAB4_61C5,
            release_pending: 0xAB4_61C6,
            hold_until_epoch_sec: 0xAB4_61C8,
            force_type_idx: 0xAB4_61CC,
            freeze_weather: 0xAB4_61D0,
            script_trans_prev: 0xAB4_61E8,
            script_trans_next: 0xAB4_61EC,
            override_type_idx: 0xAB4_6418,
            transition_frac: 0xAB4_651C,
            day_patterns_ptr: 0xAB4_6528,
            day_patterns_count: 0xAB4_6530,
            weather_sets_ptr: 0xAB4_6538,
            weather_set_count: 0xAB4_6540,
            active_cycle_idx: 0xAB4_6548,
            active_season_idx: 0xAB4_654C,
        },
        // Opaque progression condition hashes -> minimum (cycle_idx, season_idx), checked highest first.
        story_stages: [
            (0x9817_5B29, 3, 0),
            (0x47B0_3A5C, 2, 0),
            (0x35C1_167E, 1, 1),
            (0x63F7_F2EB, 1, 0),
            (0x0161_2DBB, 0, 1),
        ],
    }),
    first_person: Some(FirstPerson {
        // push r15, r14, rsi, rdi, rbx.
        select: Function { rva: 0x83_17A0, entry: &[0x41, 0x57, 0x41, 0x56, 0x56, 0x57, 0x53], rip_relative: &[] },
        view_state: 0x507_3C20,
        view_mode_at: 0x98,
        request_at: 0xA8,
        vehicle_mode_at: 0xB4,
        forced_flag_at: 0xD6,
        override_flag_at: 0xEC,
    }),
    aim_vignette: Some(AimVignette {
        guards: [
            // cmp byte [rip+7700FF6h], 1; jne +27h: SPOTMETER_aiming's block.
            (0x49_6aaf, &[0x80, 0x3d, 0xf6, 0x0f, 0x70, 0x07, 0x01, 0x75, 0x27]),
            // test al, 40h; sete cl; or cl, bl; test cl, 1; jne +43h: SPOTMETER_fast's block.
            (0x49_6b47, &[0xa8, 0x40, 0x0f, 0x94, 0xc1, 0x08, 0xd9, 0xf6, 0xc1, 0x01, 0x75, 0x43]),
        ],
    }),
    settings: Some(SettingsManager {
        apply: Function {
            rva: 0x1D7_0C40,
            entry: &[0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53],
            rip_relative: &[],
        },
        needs_update: Function {
            rva: 0x4F_6C90,
            entry: &[0x8B, 0x91, 0x40, 0x08, 0x00, 0x00, 0xB0, 0x01],
            rip_relative: &[],
        },
        current_at: 0x848,
        pending_flag_at: 0x2488,
        set_slot: 0x40,
    }),
    instance_list: Some(InstanceList {
        add: Function {
            rva: 0x25E_6310,
            entry: &[0x56, 0x57, 0x53, 0xB8, 0x20, 0x00, 0x00, 0x00],
            rip_relative: &[],
        },
        first: 0x940_BFF0,
        end_at: 0x957_F170,
    }),
    // push r15, r14, r13, r12, rsi, rdi, rbp, rbx.
    settings_apply: Some(Function {
        rva: 0x1D7_0C40,
        entry: &[0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53],
        rip_relative: &[],
    }),
    // push r14, rsi, rdi, rbx.
    render_size: Some(Function {
        rva: 0x28E_F680,
        entry: &[0x41, 0x56, 0x56, 0x57, 0x53],
        rip_relative: &[],
    }),
};

/// Size of the `frame_settings_mgr_apply` settings structure (`0x6F8` bytes).
pub const SETTINGS_BLOCK_LEN: usize = 0x6F8;

/// Byte offsets of `video.resolutionFullscreen` and legacy 4K UI overlay layout inside [`SETTINGS_BLOCK_LEN`].
pub const OUTPUT_WIDTH_OFFSET: usize = 0x654;
pub const OUTPUT_HEIGHT_OFFSET: usize = 0x658;
pub const LEGACY_UI_FLAG_OFFSET: usize = 0x638;
pub const LEGACY_UI_WIDTH_OFFSET: usize = 0x63C;
pub const LEGACY_UI_HEIGHT_OFFSET: usize = 0x640;

/// Verified retail RVAs and stock mov-immediate bytes for Series S / Series X UI memory pools.
pub const UI_POOL_SERIES_S_RVA: u32 = 0x0247_AD45;
pub const UI_POOL_SERIES_S_STOCK: [u8; 5] = [0xB8, 0x00, 0x00, 0x20, 0x05];
pub const UI_POOL_SERIES_X_RVA: u32 = 0x0247_AD4A;
pub const UI_POOL_SERIES_X_STOCK: [u8; 5] = [0xB9, 0x00, 0x00, 0x00, 0x04];

/// Alignment grid the title's render targets and upscaler require on both axes.
pub const RENDER_SIZE_GRID: i32 = 16;

/// Named graphics presets supported by `WINMAC_GRAPHICS_PRESET`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GraphicsPreset {
    Inspect,
    Cap,
    Shadows,
    Visual,
    Low,
    UltraLow,
}

impl GraphicsPreset {
    /// Parses `WINMAC_GRAPHICS_PRESET` (`inspect`, `cap`, `shadows`, `visual`/`balanced`, `low`, or `ultralow`/`lowest`).
    pub fn parse(raw: Option<&str>) -> Option<Self> {
        let value = raw?.trim();
        if value.eq_ignore_ascii_case("inspect") {
            Some(Self::Inspect)
        } else if value.eq_ignore_ascii_case("cap") {
            Some(Self::Cap)
        } else if value.eq_ignore_ascii_case("shadows") {
            Some(Self::Shadows)
        } else if value.eq_ignore_ascii_case("visual") || value.eq_ignore_ascii_case("balanced") {
            Some(Self::Visual)
        } else if value.eq_ignore_ascii_case("low") {
            Some(Self::Low)
        } else if value.eq_ignore_ascii_case("ultralow") || value.eq_ignore_ascii_case("lowest") {
            Some(Self::UltraLow)
        } else {
            None
        }
    }

    /// Short printable name for logs.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Inspect => "inspect",
            Self::Cap => "cap",
            Self::Shadows => "shadows",
            Self::Visual => "visual",
            Self::Low => "low",
            Self::UltraLow => "ultralow",
        }
    }
}

/// Typed scalar field value inside the title's settings block.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PresetValue {
    I32(i32),
    U32(u32),
    F32(f32),
    Bool(bool),
}

/// One settings-block field override for a preset.
#[derive(Debug, Clone, Copy)]
pub struct SettingOverride {
    pub name: &'static str,
    pub offset: usize,
    pub value: PresetValue,
}

/// Tested 30 FPS cap and motion-blur off (`Page::Picture` fields).
pub const CAP_PRESET_OVERRIDES: &[SettingOverride] = &[
    SettingOverride { name: "frame_rate", offset: 0x660, value: PresetValue::U32(30) },
    SettingOverride { name: "motion_blur", offset: 0x56C, value: PresetValue::Bool(false) },
];

/// Ray-traced and heavy shadow reductions (`shadows` + `low`).
pub const SHADOW_PRESET_OVERRIDES: &[SettingOverride] = &[
    SettingOverride { name: "dir_shadows", offset: 0x4a0, value: PresetValue::I32(0) },
    SettingOverride { name: "local_shadows", offset: 0x4b8, value: PresetValue::I32(0) },
    SettingOverride { name: "dir_ss_shadows", offset: 0x50c, value: PresetValue::F32(0.0) },
    SettingOverride { name: "rt_directional_shadows", offset: 0x588, value: PresetValue::I32(0) },
    SettingOverride { name: "rt_local_shadows", offset: 0x58c, value: PresetValue::I32(0) },
    SettingOverride { name: "rt_lod_light_shadows", offset: 0x590, value: PresetValue::Bool(false) },
    SettingOverride { name: "rt_dynamic_shadows", offset: 0x591, value: PresetValue::Bool(false) },
    SettingOverride { name: "shadow_alpha", offset: 0x59c, value: PresetValue::I32(0) },
    SettingOverride { name: "shadow_soft_shadows", offset: 0x5ac, value: PresetValue::I32(0) },
    SettingOverride { name: "shadow_grass_shadows", offset: 0x5a4, value: PresetValue::I32(0) },
    SettingOverride { name: "shadow_long_shadows", offset: 0x5a8, value: PresetValue::Bool(false) },
    SettingOverride { name: "shadow_particle_shadows", offset: 0x5a9, value: PresetValue::Bool(false) },
    SettingOverride { name: "height_shadows", offset: 0x614, value: PresetValue::F32(0.0) },
];

/// Lighting/volumetric/SSRO/geometry reductions (`low` Apple Silicon profile).
/// Preserves Series S `alpha_transmission`, `water_*` (except `water_tess=0`), and skin limits so
/// water refraction/lighting/SSR reflections, sky, faces, and boot stability remain normal.
pub const LIGHTING_LOW_OVERRIDES: &[SettingOverride] = &[
    SettingOverride { name: "gi", offset: 0x4a8, value: PresetValue::I32(0) },
    SettingOverride { name: "lighting_quality", offset: 0x4b4, value: PresetValue::I32(0) },
    SettingOverride { name: "mirror_quality", offset: 0x4bc, value: PresetValue::I32(0) },
    SettingOverride { name: "reflections", offset: 0x4c4, value: PresetValue::I32(0) },
    SettingOverride { name: "volumetrics", offset: 0x4d8, value: PresetValue::I32(0) },
    SettingOverride { name: "decal_quality", offset: 0x500, value: PresetValue::I32(0) },
    SettingOverride { name: "deepsurface_quality", offset: 0x508, value: PresetValue::I32(0) },
    SettingOverride { name: "hair_gpu_memory_budget", offset: 0x51c, value: PresetValue::I32(0) },
    SettingOverride { name: "hair_simulation_quality", offset: 0x520, value: PresetValue::I32(0) },
    SettingOverride { name: "texture_distance_all", offset: 0x528, value: PresetValue::F32(1.0) },
    SettingOverride { name: "texture_streaming_quality", offset: 0x564, value: PresetValue::I32(0) },
    SettingOverride { name: "vol_lighting", offset: 0x5e0, value: PresetValue::I32(0) },
    SettingOverride { name: "vol_unclamped", offset: 0x5e8, value: PresetValue::Bool(false) },
    SettingOverride { name: "sharpen", offset: 0x5b4, value: PresetValue::F32(0.75) },
    SettingOverride { name: "ssro_samples", offset: 0x5b8, value: PresetValue::I32(1) },
    SettingOverride { name: "tree_quality", offset: 0x5c8, value: PresetValue::I32(0) },
    SettingOverride { name: "tree_tessellation_enabled", offset: 0x5cc, value: PresetValue::Bool(false) },
    SettingOverride { name: "imposter_quality", offset: 0x5d0, value: PresetValue::I32(0) },
    SettingOverride { name: "vehicle_hd_count", offset: 0x5dc, value: PresetValue::I32(0) },
    SettingOverride { name: "water_tess", offset: 0x60c, value: PresetValue::I32(0) },
    SettingOverride { name: "timecycle_quality", offset: 0x61c, value: PresetValue::I32(0) },
    SettingOverride { name: "tessellation", offset: 0x4d0, value: PresetValue::I32(0) },
    SettingOverride { name: "pom", offset: 0x584, value: PresetValue::I32(0) },
    SettingOverride { name: "particles", offset: 0x4c0, value: PresetValue::I32(0) },
    SettingOverride { name: "grass_lod", offset: 0x518, value: PresetValue::F32(0.5) },
    SettingOverride { name: "detail_dist", offset: 0x524, value: PresetValue::F32(0.75) },
];

/// Additional draw-distance and small-object culling reductions when `WINMAC_GRAPHICS_PRESET=ultralow`.
pub const ULTRALOW_EXTRA_OVERRIDES: &[SettingOverride] = &[
    SettingOverride { name: "grass_lod", offset: 0x518, value: PresetValue::F32(0.25) },
    SettingOverride { name: "detail_dist", offset: 0x524, value: PresetValue::F32(0.5) },
    SettingOverride { name: "small_cull", offset: 0x55c, value: PresetValue::F32(2.0) },
];

/// Balanced visual/30 FPS Apple Silicon profile (`visual` / `balanced`):
/// Cuts heavy shadow passes (dir/local/RT/soft/grass/particle/height), volumetrics, tessellation, POM,
/// and mirror RT passes while keeping Series S lighting quality, decals, deepsurface, particles,
/// and detail distance (`0.80`), with moderate sharpening (`0.45`) for crisp Retina upscaling.
pub const VISUAL_BALANCED_OVERRIDES: &[SettingOverride] = &[
    SettingOverride { name: "dir_shadows", offset: 0x4a0, value: PresetValue::I32(0) },
    SettingOverride { name: "local_shadows", offset: 0x4b8, value: PresetValue::I32(0) },
    SettingOverride { name: "dir_ss_shadows", offset: 0x50c, value: PresetValue::F32(0.0) },
    SettingOverride { name: "rt_directional_shadows", offset: 0x588, value: PresetValue::I32(0) },
    SettingOverride { name: "rt_local_shadows", offset: 0x58c, value: PresetValue::I32(0) },
    SettingOverride { name: "rt_lod_light_shadows", offset: 0x590, value: PresetValue::Bool(false) },
    SettingOverride { name: "rt_dynamic_shadows", offset: 0x591, value: PresetValue::Bool(false) },
    SettingOverride { name: "shadow_alpha", offset: 0x59c, value: PresetValue::I32(0) },
    SettingOverride { name: "shadow_soft_shadows", offset: 0x5ac, value: PresetValue::I32(0) },
    SettingOverride { name: "shadow_grass_shadows", offset: 0x5a4, value: PresetValue::I32(0) },
    SettingOverride { name: "shadow_long_shadows", offset: 0x5a8, value: PresetValue::Bool(false) },
    SettingOverride { name: "shadow_particle_shadows", offset: 0x5a9, value: PresetValue::Bool(false) },
    SettingOverride { name: "height_shadows", offset: 0x614, value: PresetValue::F32(0.0) },
    SettingOverride { name: "gi", offset: 0x4a8, value: PresetValue::I32(0) },
    SettingOverride { name: "mirror_quality", offset: 0x4bc, value: PresetValue::I32(0) },
    SettingOverride { name: "reflections", offset: 0x4c4, value: PresetValue::I32(0) },
    SettingOverride { name: "volumetrics", offset: 0x4d8, value: PresetValue::I32(0) },
    SettingOverride { name: "hair_gpu_memory_budget", offset: 0x51c, value: PresetValue::I32(0) },
    SettingOverride { name: "hair_simulation_quality", offset: 0x520, value: PresetValue::I32(0) },
    SettingOverride { name: "texture_distance_all", offset: 0x528, value: PresetValue::F32(1.0) },
    SettingOverride { name: "texture_streaming_quality", offset: 0x564, value: PresetValue::I32(0) },
    SettingOverride { name: "vol_lighting", offset: 0x5e0, value: PresetValue::I32(0) },
    SettingOverride { name: "vol_unclamped", offset: 0x5e8, value: PresetValue::Bool(false) },
    SettingOverride { name: "sharpen", offset: 0x5b4, value: PresetValue::F32(0.45) },
    SettingOverride { name: "ssro_samples", offset: 0x5b8, value: PresetValue::I32(1) },
    SettingOverride { name: "tree_quality", offset: 0x5c8, value: PresetValue::I32(0) },
    SettingOverride { name: "tree_tessellation_enabled", offset: 0x5cc, value: PresetValue::Bool(false) },
    SettingOverride { name: "imposter_quality", offset: 0x5d0, value: PresetValue::I32(0) },
    SettingOverride { name: "vehicle_hd_count", offset: 0x5dc, value: PresetValue::I32(0) },
    SettingOverride { name: "water_tess", offset: 0x60c, value: PresetValue::I32(0) },
    SettingOverride { name: "timecycle_quality", offset: 0x61c, value: PresetValue::I32(0) },
    SettingOverride { name: "tessellation", offset: 0x4d0, value: PresetValue::I32(0) },
    SettingOverride { name: "pom", offset: 0x584, value: PresetValue::I32(0) },
    SettingOverride { name: "grass_lod", offset: 0x518, value: PresetValue::F32(0.55) },
    SettingOverride { name: "detail_dist", offset: 0x524, value: PresetValue::F32(0.80) },
];

fn slices_for_preset(preset: GraphicsPreset) -> &'static [&'static [SettingOverride]] {
    match preset {
        GraphicsPreset::Inspect => &[],
        GraphicsPreset::Cap => &[CAP_PRESET_OVERRIDES],
        GraphicsPreset::Shadows => &[CAP_PRESET_OVERRIDES, SHADOW_PRESET_OVERRIDES],
        GraphicsPreset::Visual => &[CAP_PRESET_OVERRIDES, VISUAL_BALANCED_OVERRIDES],
        GraphicsPreset::Low => &[CAP_PRESET_OVERRIDES, SHADOW_PRESET_OVERRIDES, LIGHTING_LOW_OVERRIDES],
        GraphicsPreset::UltraLow => &[CAP_PRESET_OVERRIDES, SHADOW_PRESET_OVERRIDES, LIGHTING_LOW_OVERRIDES, ULTRALOW_EXTRA_OVERRIDES],
    }
}

/// Formats the current values in `block` for all tracked preset fields (for first-apply diagnostics).
pub fn describe_block_fields(block: &[u8]) -> String {
    let mut parts = Vec::new();
    for list in [CAP_PRESET_OVERRIDES, SHADOW_PRESET_OVERRIDES, LIGHTING_LOW_OVERRIDES] {
        for entry in list {
            let formatted = match entry.value {
                PresetValue::Bool(_) if entry.offset < block.len() => format!("{}", block[entry.offset]),
                PresetValue::I32(_) if entry.offset + 4 <= block.len() => {
                    format!("{}", i32::from_le_bytes(block[entry.offset..entry.offset + 4].try_into().unwrap()))
                }
                PresetValue::U32(_) if entry.offset + 4 <= block.len() => {
                    format!("{}", u32::from_le_bytes(block[entry.offset..entry.offset + 4].try_into().unwrap()))
                }
                PresetValue::F32(_) if entry.offset + 4 <= block.len() => {
                    format!("{:.2}", f32::from_le_bytes(block[entry.offset..entry.offset + 4].try_into().unwrap()))
                }
                _ => "oob".to_owned(),
            };
            parts.push(format!("{}={}", entry.name, formatted));
        }
    }
    parts.join(" ")
}

/// Writes all field overrides for `preset` into a `SETTINGS_BLOCK_LEN` byte settings buffer.
pub fn apply_preset_to_block(block: &mut [u8], preset: GraphicsPreset) -> usize {
    let mut count = 0;
    for list in slices_for_preset(preset) {
        for entry in *list {
            let width = match entry.value {
                PresetValue::Bool(_) => 1,
                PresetValue::I32(_) | PresetValue::U32(_) | PresetValue::F32(_) => 4,
            };
            if entry.offset + width > block.len() {
                continue;
            }
            match entry.value {
                PresetValue::Bool(v) => block[entry.offset] = u8::from(v),
                PresetValue::I32(v) => block[entry.offset..entry.offset + 4].copy_from_slice(&v.to_le_bytes()),
                PresetValue::U32(v) => block[entry.offset..entry.offset + 4].copy_from_slice(&v.to_le_bytes()),
                PresetValue::F32(v) => block[entry.offset..entry.offset + 4].copy_from_slice(&v.to_le_bytes()),
            }
            count += 1;
        }
    }
    count
}

/// Parses `WINMAC_OUTPUT_SIZE=<W>x<H>` (e.g. `1280x720`), ensuring positive 16px-aligned dims.
pub fn parse_output_size(raw: Option<&str>) -> Option<(u32, u32)> {
    let text = raw?.trim();
    let (w_str, h_str) = text.split_once(['x', 'X'])?;
    let w = w_str.trim().parse::<u32>().ok()?;
    let h = h_str.trim().parse::<u32>().ok()?;
    if w >= 640 && h >= 360 { Some((w, h)) } else { None }
}

/// Computes the 2 MiB-aligned UI memory pool size for two 4K legacy UI surfaces
/// plus two `w x h` RGBA8 64 KiB-tiled (`128x128` px/tile) UI targets.
pub fn ui_pool_bytes_for(width: u32, height: u32) -> u32 {
    let surface_64k = |(w, h): (u32, u32)| -> u64 {
        u64::from(w.div_ceil(128)) * u64::from(h.div_ceil(128)) * 65_536
    };
    let total = surface_64k((3840, 2160)) * 2 + surface_64k((width, height)) * 2;
    total.next_multiple_of(2 << 20) as u32
}

/// Writes an explicit output resolution `(width, height)` and legacy 4K UI flags into the title's `0x6F8`-byte settings block.
pub fn apply_output_size_to_block(block: &mut [u8], width: u32, height: u32) -> bool {
    if OUTPUT_HEIGHT_OFFSET + 4 > block.len() || LEGACY_UI_HEIGHT_OFFSET + 4 > block.len() {
        return false;
    }
    block[OUTPUT_WIDTH_OFFSET..OUTPUT_WIDTH_OFFSET + 4].copy_from_slice(&width.to_le_bytes());
    block[OUTPUT_HEIGHT_OFFSET..OUTPUT_HEIGHT_OFFSET + 4].copy_from_slice(&height.to_le_bytes());
    if (width, height) != (3840, 2160) {
        block[LEGACY_UI_FLAG_OFFSET] = 1;
        block[LEGACY_UI_WIDTH_OFFSET..LEGACY_UI_WIDTH_OFFSET + 4].copy_from_slice(&3840u32.to_le_bytes());
        block[LEGACY_UI_HEIGHT_OFFSET..LEGACY_UI_HEIGHT_OFFSET + 4].copy_from_slice(&2160u32.to_le_bytes());
    }
    true
}

/// Parses `WINMAC_RENDER_SCALE`, clamping valid scales into `[0.25, 1.0]`.
pub fn parse_render_scale(raw: Option<&str>) -> Option<f64> {
    let val = raw?.trim().parse::<f64>().ok()?;
    if !val.is_finite() || val <= 0.0 {
        return None;
    }
    Some(val.clamp(0.25, 1.0))
}

/// Computes internal render dimensions from output size and scale, aligned to [`RENDER_SIZE_GRID`].
pub fn scaled_render_size(out_width: i32, out_height: i32, scale: f64) -> (i32, i32) {
    let clamp_side = |output: i32| {
        if output <= 0 {
            return RENDER_SIZE_GRID;
        }
        let max_lines = (output / RENDER_SIZE_GRID).max(1);
        let lines = (f64::from(output) * scale / f64::from(RENDER_SIZE_GRID) + 0.5).floor() as i32;
        lines.clamp(1, max_lines) * RENDER_SIZE_GRID
    };
    (clamp_side(out_width), clamp_side(out_height))
}

/// The hooks. Each function's first instructions are compared before a detour is written, so they are
/// placed only where the executable matches them.
pub fn hooks() -> &'static Hooks {
    &HOOKS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_density_getters_can_be_detoured() {
        let p = hooks().population.expect("the density getters");
        assert!(p.crowd_active.rip_relative.is_empty());
        for f in [p.crowd, p.crowd_places, p.traffic, p.traffic_parked] {
            // vmovss xmm0, [rip+disp32].
            assert_eq!(f.entry[..4], [0xC5, 0xFA, 0x10, 0x05]);
            assert_eq!(f.rip_relative, [4]);
        }
        for f in [p.crowd_active, p.crowd, p.crowd_places, p.traffic, p.traffic_parked] {
            assert!(f.entry.len() >= 5, "a detour's jump needs five bytes");
            assert!(f.rip_relative.iter().all(|&at| at + 4 <= f.entry.len()));
        }
    }

    #[test]
    fn the_detail_scale_is_found_from_the_store() {
        let s = hooks().detail_scale.expect("the store");
        assert_eq!(s.displacement + 4, s.code.len(), "the store ends the code");
        // vmovups [rip+disp32], xmm0.
        assert_eq!(s.code[s.displacement - 4..s.displacement], [0xC5, 0xF8, 0x11, 0x05]);
        let at = s.global(s.code).expect("in the image");
        assert!(at > s.rva + s.code.len() && at % 4 == 0);
        assert_eq!(s.global(&s.code[..s.code.len() - 1]), None);
    }

    #[test]
    fn the_structure_memorys_hooks_can_be_detoured() {
        let hooks = hooks();
        let (alloc, free) = (hooks.bvh_alloc.expect("the structure memory's alloc"), hooks.bvh_free.expect("and free"));
        let settings = hooks.settings_apply.expect("settings apply hook");
        let render = hooks.render_size.expect("render size hook");
        assert!(hooks.bvh_arena.is_some());
        for f in [alloc, free, settings, render] {
            assert!(f.entry.len() >= 5, "a detour's jump needs five bytes");
            assert!(f.rip_relative.iter().all(|&at| at + 4 <= f.entry.len()));
        }
    }

    #[test]
    fn preset_writes_stay_in_bounds_and_set_30fps_cap() {
        let mut block = [0u8; SETTINGS_BLOCK_LEN];
        let low_count = CAP_PRESET_OVERRIDES.len() + SHADOW_PRESET_OVERRIDES.len() + LIGHTING_LOW_OVERRIDES.len();
        assert_eq!(apply_preset_to_block(&mut block, GraphicsPreset::Inspect), 0);
        assert_eq!(apply_preset_to_block(&mut block, GraphicsPreset::Cap), CAP_PRESET_OVERRIDES.len());
        let written_low = apply_preset_to_block(&mut block, GraphicsPreset::Low);
        assert_eq!(written_low, low_count);
        assert_eq!(u32::from_le_bytes(block[0x660..0x664].try_into().unwrap()), 30);
        assert_eq!(block[0x56C], 0);
        assert_eq!(i32::from_le_bytes(block[0x5b8..0x5bc].try_into().unwrap()), 1);
        let summary = describe_block_fields(&block);
        assert!(summary.contains("frame_rate=30") && summary.contains("ssro_samples=1"), "{summary}");
        assert!(apply_output_size_to_block(&mut block, 1280, 720));
        assert_eq!(u32::from_le_bytes(block[OUTPUT_WIDTH_OFFSET..OUTPUT_WIDTH_OFFSET + 4].try_into().unwrap()), 1280);
        assert_eq!(u32::from_le_bytes(block[OUTPUT_HEIGHT_OFFSET..OUTPUT_HEIGHT_OFFSET + 4].try_into().unwrap()), 720);
        assert_eq!(block[LEGACY_UI_FLAG_OFFSET], 1);
        assert_eq!(ui_pool_bytes_for(1280, 720), 0x0480_0000);
        assert_eq!(ui_pool_bytes_for(1664, 936), 0x04E0_0000);
        assert_eq!(ui_pool_bytes_for(1920, 1080), 0x0520_0000);
        assert_eq!(parse_output_size(Some("1280x720")), Some((1280, 720)));
        assert_eq!(parse_output_size(Some("320x180")), None);
        let written_ultra = apply_preset_to_block(&mut block, GraphicsPreset::UltraLow);
        assert_eq!(written_ultra, low_count + ULTRALOW_EXTRA_OVERRIDES.len());
        assert_eq!(f32::from_le_bytes(block[0x518..0x51c].try_into().unwrap()), 0.25);

        let mut visual_block = [0u8; SETTINGS_BLOCK_LEN];
        visual_block[0x4a0..0x4a4].copy_from_slice(&1i32.to_le_bytes()); // dir_shadows
        visual_block[0x4b4..0x4b8].copy_from_slice(&1i32.to_le_bytes()); // lighting_quality
        visual_block[0x500..0x504].copy_from_slice(&2i32.to_le_bytes()); // decal_quality
        visual_block[0x4c0..0x4c4].copy_from_slice(&1i32.to_le_bytes()); // particles
        assert_eq!(GraphicsPreset::parse(Some("visual")), Some(GraphicsPreset::Visual));
        assert_eq!(GraphicsPreset::parse(Some("balanced")), Some(GraphicsPreset::Visual));
        let written_visual = apply_preset_to_block(&mut visual_block, GraphicsPreset::Visual);
        assert_eq!(written_visual, CAP_PRESET_OVERRIDES.len() + VISUAL_BALANCED_OVERRIDES.len());
        assert_eq!(i32::from_le_bytes(visual_block[0x4a0..0x4a4].try_into().unwrap()), 0);
        assert_eq!(i32::from_le_bytes(visual_block[0x4b4..0x4b8].try_into().unwrap()), 1);
        assert_eq!(i32::from_le_bytes(visual_block[0x500..0x504].try_into().unwrap()), 2);
        assert_eq!(i32::from_le_bytes(visual_block[0x4c0..0x4c4].try_into().unwrap()), 1);
        assert_eq!(visual_block[0x591], 0); // rt_dynamic_shadows off
        assert_eq!(f32::from_le_bytes(visual_block[0x5b4..0x5b8].try_into().unwrap()), 0.45);
    }

    #[test]
    fn render_size_aligns_to_16px_grid_within_output() {
        assert_eq!(scaled_render_size(1920, 1080, 0.5), (960, 544));
        assert_eq!(scaled_render_size(1920, 1080, 0.42), (800, 448));
        assert_eq!(scaled_render_size(1920, 1080, 1.0), (1920, 1072));
        assert_eq!(parse_render_scale(Some("0.5")), Some(0.5));
        assert_eq!(parse_render_scale(Some("0.1")), Some(0.25));
        assert_eq!(parse_render_scale(Some("bad")), None);
    }
}
