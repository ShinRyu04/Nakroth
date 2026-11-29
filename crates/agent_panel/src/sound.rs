use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::OnceLock;

type EmbeddedSoundLoader = Box<dyn Fn(&str) -> Option<Vec<u8>> + Send + Sync>;
static EMBEDDED_SOUND_LOADER: OnceLock<EmbeddedSoundLoader> = OnceLock::new();

/// Registers the host binary's embedded asset loader (e.g. `RustEmbed`) so mascot voices and
/// AI completion chimes always play cleanly on installed/portable builds with no loose `assets/` dir.
pub fn register_embedded_sound_loader(
    loader: impl Fn(&str) -> Option<Vec<u8>> + Send + Sync + 'static,
) {
    let _ = EMBEDDED_SOUND_LOADER.set(Box::new(loader));
}

pub fn load_embedded_sound(rel: &str) -> Option<Vec<u8>> {
    EMBEDDED_SOUND_LOADER.get().and_then(|f| f(rel))
}

/// 100% Official Hero Nakroth Voice Packs (Default AoV 21 lines + Dimension Breaker Yuki Kaji 27 JP lines).
/// ZERO cat sounds (`mew`/`nya`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum VoicePack {
    NakrothExecutioner,
    NakrothDimensionBreakerJp,
    Muted,
}

impl Default for VoicePack {
    fn default() -> Self {
        Self::NakrothExecutioner
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChimeEvent {
    SessionStart,
    TurnDone,
    WaitingApproval,
    SkillOrCompact,
    Slogan,
    ErrorAlert,
}

pub const DIMENSION_BREAKER_THEME_OGG: &str = "sounds/Nakroth_Dimension_Breaker_Theme.ogg";

/// All 21 official Default Nakroth (Arena of Valor) voice lines in `assets/sounds/`.
pub const NAKROTH_AOV_21_LINES: &[(&str, &str)] = &[
    ("Select 1", "sounds/NakrothSelect1.wav"),
    ("Select 2", "sounds/NakrothSelect2.wav"),
    ("Select 3", "sounds/NakrothSelect3.wav"),
    ("Normal 1", "sounds/NakrothNormal1.wav"),
    ("Normal 2", "sounds/NakrothNormal2.wav"),
    ("Normal 3", "sounds/NakrothNormal3.wav"),
    ("Normal 4", "sounds/NakrothNormal4.wav"),
    ("Normal 5", "sounds/NakrothNormal5.wav"),
    ("Slogan 1", "sounds/NakrothSlogan1.wav"),
    ("Slogan 2", "sounds/NakrothSlogan2.wav"),
    ("Slogan 3", "sounds/NakrothSlogan3.wav"),
    ("Attack", "sounds/NakrothAttack.wav"),
    ("Skill", "sounds/NakrothSkill.wav"),
    ("Kill 1", "sounds/NakrothKill1.wav"),
    ("Kill 2", "sounds/NakrothKill2.wav"),
    ("Buff", "sounds/NakrothBuff.wav"),
    ("Dark Slayer", "sounds/NakrothDarkSlayer.wav"),
    ("Taunt", "sounds/NakrothTaunt.wav"),
    ("Respawn", "sounds/NakrothRespawn.wav"),
    ("Death 1", "sounds/NakrothDeath1.wav"),
    ("Death 2", "sounds/NakrothDeath2.wav"),
];

/// All 27 official Dimension Breaker Nakroth Japanese voice lines (CV: Yuki Kaji) in `assets/sounds/`.
pub const YUKI_KAJI_27_LINES: &[(&str, &str)] = &[
    ("Yuki Kaji #01", "sounds/NakrothDB_YukiKaji_01.wav"),
    ("Yuki Kaji #02", "sounds/NakrothDB_YukiKaji_02.wav"),
    ("Yuki Kaji #03", "sounds/NakrothDB_YukiKaji_03.wav"),
    ("Yuki Kaji #04", "sounds/NakrothDB_YukiKaji_04.wav"),
    ("Yuki Kaji #05", "sounds/NakrothDB_YukiKaji_05.wav"),
    ("Yuki Kaji #06", "sounds/NakrothDB_YukiKaji_06.wav"),
    ("Yuki Kaji #07", "sounds/NakrothDB_YukiKaji_07.wav"),
    ("Yuki Kaji #08", "sounds/NakrothDB_YukiKaji_08.wav"),
    ("Yuki Kaji #09", "sounds/NakrothDB_YukiKaji_09.wav"),
    ("Yuki Kaji #10", "sounds/NakrothDB_YukiKaji_10.wav"),
    ("Yuki Kaji #11", "sounds/NakrothDB_YukiKaji_11.wav"),
    ("Yuki Kaji #12", "sounds/NakrothDB_YukiKaji_12.wav"),
    ("Yuki Kaji #13", "sounds/NakrothDB_YukiKaji_13.wav"),
    ("Yuki Kaji #14", "sounds/NakrothDB_YukiKaji_14.wav"),
    ("Yuki Kaji #15", "sounds/NakrothDB_YukiKaji_15.wav"),
    ("Yuki Kaji #16", "sounds/NakrothDB_YukiKaji_16.wav"),
    ("Yuki Kaji #17", "sounds/NakrothDB_YukiKaji_17.wav"),
    ("Yuki Kaji #18", "sounds/NakrothDB_YukiKaji_18.wav"),
    ("Yuki Kaji #19", "sounds/NakrothDB_YukiKaji_19.wav"),
    ("Yuki Kaji #20", "sounds/NakrothDB_YukiKaji_20.wav"),
    ("Yuki Kaji #21", "sounds/NakrothDB_YukiKaji_21.wav"),
    ("Yuki Kaji #22", "sounds/NakrothDB_YukiKaji_22.wav"),
    ("Yuki Kaji #23", "sounds/NakrothDB_YukiKaji_23.wav"),
    ("Yuki Kaji #24", "sounds/NakrothDB_YukiKaji_24.wav"),
    ("Yuki Kaji #25", "sounds/NakrothDB_YukiKaji_25.wav"),
    ("Yuki Kaji #26", "sounds/NakrothDB_YukiKaji_26.wav"),
    ("Yuki Kaji #27", "sounds/NakrothDB_YukiKaji_27.wav"),
];

pub fn sound_asset_for(pack: VoicePack, event: ChimeEvent) -> Option<&'static str> {
    match pack {
        VoicePack::Muted => None,
        VoicePack::NakrothExecutioner => Some(match event {
            ChimeEvent::SessionStart => "sounds/nakroth-start.wav",
            ChimeEvent::TurnDone => "sounds/nakroth-done.wav",
            ChimeEvent::WaitingApproval => "sounds/nakroth-waiting.wav",
            ChimeEvent::SkillOrCompact => "sounds/nakroth-skill.wav",
            ChimeEvent::Slogan => "sounds/nakroth-slogan.wav",
            ChimeEvent::ErrorAlert => "sounds/nakroth-error.wav",
        }),
        VoicePack::NakrothDimensionBreakerJp => Some(match event {
            ChimeEvent::SessionStart => "sounds/NakrothDB_YukiKaji_04.wav",
            ChimeEvent::TurnDone => "sounds/NakrothDB_YukiKaji_05.wav",
            ChimeEvent::WaitingApproval => "sounds/NakrothDB_YukiKaji_08.wav",
            ChimeEvent::SkillOrCompact => "sounds/NakrothDB_YukiKaji_09.wav",
            ChimeEvent::Slogan => "sounds/NakrothDB_YukiKaji_06.wav",
            ChimeEvent::ErrorAlert => "sounds/NakrothDB_YukiKaji_10.wav",
        }),
    }
}

/// Returns a full-length official voice line `(label, asset_rel_path, pos_1based, total)` for `Preview Voice`.
/// Cycles through ALL 21 official Nakroth Executioner (AoV EN) lines and ALL 27 official
/// Dimension Breaker (Yuki Kaji JP) lines — full unclipped character voices!
pub fn preview_voice_asset(
    pack: VoicePack,
    index: usize,
) -> Option<(&'static str, &'static str, usize, usize)> {
    match pack {
        VoicePack::Muted => None,
        VoicePack::NakrothExecutioner => {
            let total = NAKROTH_AOV_21_LINES.len();
            let slot = index % total;
            let (lbl, rel) = NAKROTH_AOV_21_LINES[slot];
            Some((lbl, rel, slot + 1, total))
        }
        VoicePack::NakrothDimensionBreakerJp => {
            let total = YUKI_KAJI_27_LINES.len();
            let slot = index % total;
            let (lbl, rel) = YUKI_KAJI_27_LINES[slot];
            Some((lbl, rel, slot + 1, total))
        }
    }
}

#[cfg(target_os = "windows")]
mod winmm {
    #[link(name = "winmm")]
    extern "system" {
        pub fn PlaySoundW(
            pszSound: *const u16,
            hmod: *mut core::ffi::c_void,
            fdwSound: u32,
        ) -> i32;
    }
}

/// Stops any currently playing WAV audio cleanly.
pub fn stop_wav() {
    #[cfg(target_os = "windows")]
    unsafe {
        winmm::PlaySoundW(std::ptr::null(), std::ptr::null_mut(), 0);
    }
}

/// Non-blocking full-length WAV playback directly from an owned byte buffer (`SND_MEMORY | SND_SYNC`)
/// on a dedicated thread. Keeps the buffer pinned until the full voice clip completes — works both
/// from disk files and from embedded `RustEmbed` assets on installed/portable builds!
pub fn play_wav_bytes_async(bytes: Vec<u8>) -> bool {
    if bytes.len() < 44 {
        return false;
    }
    #[cfg(target_os = "windows")]
    {
        std::thread::spawn(move || unsafe {
            const SND_SYNC: u32 = 0x0000;
            const SND_NODEFAULT: u32 = 0x0002;
            const SND_MEMORY: u32 = 0x0004;
            // Stop any active playback cleanly before starting the full voice clip
            winmm::PlaySoundW(std::ptr::null(), std::ptr::null_mut(), 0);
            let ptr = bytes.as_ptr() as *const u16;
            winmm::PlaySoundW(ptr, std::ptr::null_mut(), SND_MEMORY | SND_SYNC | SND_NODEFAULT);
            // Keep `bytes` alive until `SND_SYNC` finishes playing to the very last millisecond
            drop(bytes);
        });
        true
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = bytes;
        false
    }
}

/// Non-blocking full-length WAV playback from a disk path (loads bytes and plays via `SND_MEMORY`
/// so long/Unicode paths never fail and the file is never held locked on disk).
pub fn play_wav_async(wav_path: &Path) -> bool {
    let Ok(bytes) = std::fs::read(wav_path) else {
        return false;
    };
    play_wav_bytes_async(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_voice_cycles_all_21_executioner_and_27_dimension_breaker_lines() {
        assert!(preview_voice_asset(VoicePack::Muted, 0).is_none());
        for i in 0..21 {
            let (lbl, rel, pos, total) = preview_voice_asset(VoicePack::NakrothExecutioner, i).unwrap();
            assert!(!lbl.is_empty());
            assert!(rel.starts_with("sounds/") && rel.ends_with(".wav"));
            assert_eq!(pos, i + 1);
            assert_eq!(total, 21);
        }
        for i in 0..27 {
            let (lbl, rel, pos, total) = preview_voice_asset(VoicePack::NakrothDimensionBreakerJp, i).unwrap();
            assert!(lbl.contains("Yuki Kaji"));
            assert!(rel.starts_with("sounds/NakrothDB_YukiKaji_") && rel.ends_with(".wav"));
            assert_eq!(pos, i + 1);
            assert_eq!(total, 27);
        }
    }

    #[test]
    fn embedded_sound_loader_resolves_registered_assets() {
        register_embedded_sound_loader(|rel| {
            (rel == "sounds/NakrothSlogan1.wav").then(|| vec![0x52, 0x49, 0x46, 0x46])
        });
        assert_eq!(
            load_embedded_sound("sounds/NakrothSlogan1.wav"),
            Some(vec![0x52, 0x49, 0x46, 0x46])
        );
        assert_eq!(load_embedded_sound("sounds/nonexistent.wav"), None);
    }
}
