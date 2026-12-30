//! Estimates whether a model will run on this computer, and how fast.
//!
//! These are deliberately conservative approximations. Memory is weights + conversation
//! cache + working buffers, not just the file size. Speed is limited by how quickly the
//! active weights can be read from memory, so it is modelled as bandwidth / bytes per word.

use crate::catalog::{Model, Variant};
use crate::hardware::Hardware;
use crate::models::Installed;
use serde::Serialize;

const GB: f64 = 1024.0 * 1024.0 * 1024.0;
const KB: f64 = 1024.0;
/// Matches the engine's own default margin (`--fit-target`).
const GPU_RESERVE: f64 = GB;
const ROOMY_CONTEXT: u64 = 16_384;
const PREFERRED_CONTEXT: u64 = 8192;
const MINIMUM_CONTEXT: u64 = 4096;

// Effective memory bandwidth in bytes/s, below the figures on the box.
const CPU_BANDWIDTH: f64 = 35.0 * GB;
const INTEGRATED_BANDWIDTH: f64 = 50.0 * GB;
const DEDICATED_BANDWIDTH: f64 = 200.0 * GB;

#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "lowercase")]
pub enum Rating {
    No,
    Slow,
    Well,
    Great,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Fit {
    pub rating: Rating,
    /// Estimated bytes of memory in use while chatting.
    pub memory: u64,
    pub tokens_per_second: f64,
    pub context: u64,
    /// One plain sentence explaining the rating.
    pub reason: String,
    pub enough_disk: bool,
    /// It fits, but not next to everything that is open right now.
    pub close_apps: bool,
    /// Too big for the graphics card alone, so part of it runs on the processor.
    #[serde(skip)]
    pub split: bool,
}

/// Bytes needed at runtime for a given context length.
pub fn runtime_memory(size: u64, params: u64, context: u64) -> f64 {
    let billions = params as f64 / 1e9;
    let cache_per_token = ((60.0 * billions).min(100.0) + 6.0 * billions) * KB;
    let buffers = 0.3 * GB + 0.05 * size as f64;
    size as f64 + cache_per_token * context as f64 + buffers
}

/// Memory left for a model once Windows and everyday apps have their share.
fn ram_budget(hw: &Hardware) -> f64 {
    let total = hw.ram_total as f64;
    (total - (0.2 * total).max(3.0 * GB)).max(0.0)
}

/// Width and height of a picture: smaller without a graphics card, to keep the wait reasonable.
pub fn picture_side(hw: &Hardware) -> u32 {
    match hw.best_gpu() {
        Some(g) if !g.unified => 1024,
        Some(_) => 768,
        None => 512,
    }
}

/// Image models load in stages, so graphics cards smaller than the download still help a lot.
fn assess_images(hw: &Hardware, variant: &Variant) -> Fit {
    let memory = variant.size as f64 + 1.5 * GB;
    let (rating, reason) = match hw.best_gpu() {
        _ if memory > ram_budget(hw) => (
            Rating::No,
            format!(
                "Needs about {:.0} GB of memory, more than this PC can spare.",
                (memory / GB).ceil()
            ),
        ),
        Some(g) if !g.unified && g.vram as f64 >= 5.5 * GB => (
            Rating::Great,
            "Uses your graphics card, so pictures should take well under a minute.".into(),
        ),
        Some(_) => (
            Rating::Well,
            "Uses your graphics chip. Expect a minute or two for each picture.".into(),
        ),
        None => (
            Rating::Slow,
            "Without a graphics chip, each picture can take many minutes.".into(),
        ),
    };
    Fit {
        rating,
        memory: memory as u64,
        tokens_per_second: 0.0,
        context: 0,
        reason,
        enough_disk: hw.disk_free as f64 > variant.size as f64 + GB,
        close_apps: rating > Rating::No && memory > hw.ram_available as f64,
        split: false,
    }
}

/// Video models load in stages too, but every clip is hard work, so none of them is "great".
fn assess_videos(hw: &Hardware, variant: &Variant, clip: &crate::images::Clip) -> Fit {
    let memory = variant.size as f64 + 2.0 * GB;
    let (rating, reason) = match hw.best_gpu() {
        _ if memory > ram_budget(hw) => (
            Rating::No,
            format!(
                "Needs about {:.0} GB of memory, more than this PC can spare.",
                (memory / GB).ceil()
            ),
        ),
        Some(g) if !g.unified && g.vram as f64 >= clip.graphics * GB => (
            Rating::Well,
            "Uses your graphics card. Expect to wait minutes for each video.".into(),
        ),
        Some(g) if !g.unified => (
            Rating::Slow,
            "Bigger than your graphics card's memory, so each video can take a long time.".into(),
        ),
        Some(_) => (
            Rating::Slow,
            "Made for graphics cards. On a graphics chip, a video can take an hour or more.".into(),
        ),
        None => (
            Rating::Slow,
            "Made for graphics cards. Without one, a video can take hours.".into(),
        ),
    };
    Fit {
        rating,
        memory: memory as u64,
        tokens_per_second: 0.0,
        context: 0,
        reason,
        enough_disk: hw.disk_free as f64 > variant.size as f64 + GB,
        close_apps: rating > Rating::No && memory > hw.ram_available as f64,
        split: false,
    }
}

pub fn assess(hw: &Hardware, model: &Model, variant: &Variant) -> Fit {
    if let Some(clip) = crate::images::clip(&model.id) {
        return assess_videos(hw, variant, &clip);
    }
    if model
        .categories
        .iter()
        .any(|c| c == crate::images::CATEGORY)
    {
        return assess_images(hw, variant);
    }
    let ram = ram_budget(hw);
    let gpu = hw.best_gpu();
    let dedicated = gpu
        .filter(|g| !g.unified)
        .map_or(0.0, |g| (g.vram as f64 - GPU_RESERVE).max(0.0));
    let capacity = ram + dedicated;

    let longest = PREFERRED_CONTEXT.min(model.context.max(2048));
    let mut context = longest;
    let mut memory = runtime_memory(variant.size, model.params, context);
    if memory > capacity || (dedicated > 0.0 && memory > dedicated) {
        let shorter = MINIMUM_CONTEXT.min(longest);
        let reduced = runtime_memory(variant.size, model.params, shorter);
        // Only give up conversation length when doing so changes the outcome.
        if memory > capacity || reduced <= dedicated {
            context = shorter;
            memory = reduced;
        }
    }

    // How the model is divided between GPU and system memory.
    let (on_gpu, gpu_bandwidth) = match gpu {
        Some(g) if g.unified => {
            let limit = ((g.vram + g.shared) as f64 - GPU_RESERVE).max(0.0);
            ((limit / memory).min(1.0), INTEGRATED_BANDWIDTH)
        }
        Some(_) => ((dedicated / memory).min(1.0), DEDICATED_BANDWIDTH),
        None => (0.0, CPU_BANDWIDTH),
    };
    let mut cpu_bandwidth = CPU_BANDWIDTH;
    if !hw.avx2 {
        cpu_bandwidth *= 0.35;
    }
    if hw.cores < 4 {
        cpu_bandwidth *= 0.6;
    }
    let active = variant.size as f64 * model.active_ratio;
    let seconds = active * on_gpu / gpu_bandwidth + active * (1.0 - on_gpu) / cpu_bandwidth;
    // Fixed per-word cost keeps tiny models from getting absurd estimates.
    let tokens_per_second = 1.0 / (seconds + 0.004);

    // Windows and other apps would be squeezed, however fast the replies are.
    let in_ram = memory * if dedicated > 0.0 { 1.0 - on_gpu } else { 1.0 };
    let crowded = in_ram > 0.6 * hw.ram_total as f64;

    let rating = if memory > capacity || tokens_per_second < 1.5 {
        Rating::No
    } else if tokens_per_second >= 15.0 && !crowded {
        Rating::Great
    } else if tokens_per_second >= 7.0 {
        Rating::Well
    } else {
        Rating::Slow
    };

    let needs = format!("{:.0} GB", (memory / GB).ceil());
    let reason = match rating {
        Rating::No if memory > capacity => {
            format!("Needs about {needs} of memory, more than this PC can spare.")
        }
        Rating::No => "Would be too slow to be useful on this PC.".into(),
        Rating::Slow => "Fits on this PC, but expect to wait for replies.".into(),
        _ if crowded => "Uses most of this PC's memory while it runs.".into(),
        _ if on_gpu >= 1.0 => "Fits entirely on your graphics chip.".into(),
        _ if on_gpu > 0.0 => "Shared between your graphics card and system memory.".into(),
        _ => "Runs on your processor.".into(),
    };

    Fit {
        rating,
        memory: memory as u64,
        tokens_per_second,
        context,
        reason,
        enough_disk: hw.disk_free as f64 > variant.size as f64 + GB,
        close_apps: rating > Rating::No && in_ram > hw.ram_available as f64,
        split: dedicated > 0.0 && on_gpu < 1.0,
    }
}

/// Conversation length to load an installed model with, given today's hardware.
pub fn context_for(hw: &Hardware, model: &Installed) -> u64 {
    // Room for long chats and whole web pages, when it costs nothing else.
    if model.context >= ROOMY_CONTEXT {
        let dedicated = hw
            .best_gpu()
            .filter(|g| !g.unified)
            .map_or(0.0, |g| g.vram as f64 - GPU_RESERVE);
        let ram = (0.5 * hw.ram_total as f64).min(0.8 * hw.ram_available as f64);
        let room = if dedicated > 0.0 { dedicated } else { ram };
        if runtime_memory(model.size, model.params, ROOMY_CONTEXT) <= room {
            return ROOMY_CONTEXT;
        }
    }
    let variant = Variant {
        size: model.size,
        ..Default::default()
    };
    let model = Model {
        params: model.params,
        active_ratio: 1.0,
        context: model.context,
        ..Default::default()
    };
    assess(hw, &model, &variant).context
}

/// More room than usual if that lets a model read the files of a chat in full, and memory allows.
/// `loaded` says whether the model is in memory already, so its own share counts as free.
pub fn context_with_files(hw: &Hardware, model: &Installed, files: usize, loaded: bool) -> u64 {
    let usual = context_for(hw, model);
    let need = files as f64 / crate::files::SHARE + crate::files::RESERVED as f64;
    if need <= usual as f64 {
        return usual;
    }
    let dedicated = hw
        .best_gpu()
        .filter(|g| !g.unified)
        .map_or(0.0, |g| g.vram as f64 - GPU_RESERVE);
    let own = if loaded { model.size as f64 } else { 0.0 };
    let ram = (0.5 * hw.ram_total as f64).min(0.8 * (hw.ram_available as f64 + own));
    // Reading more than this takes minutes without a graphics card. Matching parts are quicker.
    let (room, longest) = if dedicated > 0.0 {
        (dedicated, 65_536)
    } else {
        (ram, 32_768)
    };
    [16_384, 24_576, 32_768, 49_152, 65_536]
        .into_iter()
        .filter(|size| *size > usual && *size <= longest.min(model.context))
        .find(|size| {
            *size as f64 >= need && runtime_memory(model.size, model.params, *size) <= room
        })
        .unwrap_or(usual)
}

/// Picks the version of a model that suits this computer: the best rating first, then
/// staying on the graphics card, then quality. Above Q6 the gains are imperceptible, so only tiny models go higher.
pub fn best_variant<'a>(hw: &Hardware, model: &'a Model) -> Option<(&'a Variant, Fit)> {
    let ceiling = if model.params < 2_000_000_000 { 80 } else { 60 };
    let choices: Vec<_> = model
        .variants
        .iter()
        .map(|v| (v, assess(hw, model, v)))
        .collect();
    let runnable = |min: u8| {
        choices
            .iter()
            .filter(|(v, f)| f.rating > Rating::No && v.quality >= min)
            .max_by_key(|(v, f)| {
                (
                    v.quality <= ceiling,
                    f.rating,
                    !f.split,
                    v.quality,
                    u64::MAX - v.size,
                )
            })
    };
    // Below Q4 answers get noticeably worse, so only go there when nothing else runs.
    runnable(40)
        .or_else(|| runnable(0))
        .or_else(|| choices.iter().min_by_key(|(v, _)| v.size))
        .cloned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hardware::Gpu;

    const GIB: u64 = 1 << 30;

    fn pc(ram: u64, gpu: Option<(u64, bool)>) -> Hardware {
        Hardware {
            cores: 8,
            avx2: true,
            ram_total: ram * GIB,
            ram_available: ram * GIB / 2,
            disk_free: 500 * GIB,
            gpus: gpu
                .map(|(vram, unified)| Gpu {
                    vram: vram * GIB,
                    shared: ram * GIB / 2,
                    unified,
                    accelerated: true,
                    ..Default::default()
                })
                .into_iter()
                .collect(),
            ..Default::default()
        }
    }

    /// A model with typical file sizes for each quantization.
    fn model(billions: f64, active: f64) -> Model {
        let variant = |quant: &str, quality, bits: f64| Variant {
            quant: quant.into(),
            quality,
            size: (billions * 1e9 * bits / 8.0) as u64,
            files: vec![],
        };
        Model {
            params: (billions * 1e9) as u64,
            active_ratio: active,
            context: 131_072,
            variants: vec![
                variant("Q3_K_M", 32, 3.9),
                variant("Q4_K_M", 44, 4.9),
                variant("Q6_K", 60, 6.6),
                variant("Q8_0", 80, 8.5),
            ],
            ..Default::default()
        }
    }

    fn pick(hw: &Hardware, m: &Model) -> (String, Rating) {
        let (v, f) = best_variant(hw, m).unwrap();
        (v.quant.clone(), f.rating)
    }

    #[test]
    fn memory_exceeds_file_size_and_grows_with_context() {
        let size = 5 * GIB;
        let short = runtime_memory(size, 8_000_000_000, 4096);
        let long = runtime_memory(size, 8_000_000_000, 32_768);
        assert!(short > size as f64 * 1.1);
        assert!(long > short + 3.0 * GB);
    }

    #[test]
    fn small_model_runs_great_almost_anywhere() {
        assert_eq!(pick(&pc(8, None), &model(1.7, 1.0)).1, Rating::Great);
    }

    #[test]
    fn huge_model_is_not_compatible_with_a_laptop() {
        assert_eq!(pick(&pc(16, None), &model(120.0, 0.05)).1, Rating::No);
    }

    #[test]
    fn eight_gb_laptop_does_not_get_a_14b_model() {
        assert_eq!(pick(&pc(8, None), &model(14.0, 1.0)).1, Rating::No);
    }

    #[test]
    fn dedicated_gpu_beats_cpu() {
        let m = model(8.0, 1.0);
        let cpu = assess(&pc(32, None), &m, &m.variants[1]);
        let gpu = assess(&pc(32, Some((12, false))), &m, &m.variants[1]);
        assert!(gpu.tokens_per_second > cpu.tokens_per_second * 2.0);
        assert_eq!(gpu.rating, Rating::Great);
    }

    #[test]
    fn integrated_graphics_do_not_add_memory() {
        let m = model(30.0, 0.1);
        assert_eq!(
            assess(&pc(16, Some((0, true))), &m, &m.variants[1]).rating,
            Rating::No
        );
    }

    #[test]
    fn weaker_gpu_gets_a_smaller_quantization() {
        let m = model(8.0, 1.0);
        assert_eq!(pick(&pc(16, Some((8, false))), &m).0, "Q4_K_M");
        assert_eq!(pick(&pc(32, Some((16, false))), &m).0, "Q6_K");
    }

    #[test]
    fn low_quality_versions_are_a_last_resort() {
        let m = model(8.0, 1.0);
        assert_ne!(pick(&pc(16, None), &m).0, "Q3_K_M");
        // Only the Q3 file fits in what an 8 GB machine can spare.
        let tight = model(7.7, 1.0);
        assert_eq!(pick(&pc(8, None), &tight).0, "Q3_K_M");
    }

    #[test]
    fn mixture_of_experts_is_faster_than_dense() {
        let hw = pc(32, None);
        let (dense, moe) = (model(30.0, 1.0), model(30.0, 0.15));
        assert!(
            assess(&hw, &moe, &moe.variants[1]).tokens_per_second
                > 3.0 * assess(&hw, &dense, &dense.variants[1]).tokens_per_second
        );
    }

    #[test]
    fn models_that_crowd_out_other_apps_are_not_rated_great() {
        let hw = pc(32, Some((0, true)));
        let m = model(35.0, 0.12);
        let fit = assess(&hw, &m, &m.variants[1]);
        assert!(fit.tokens_per_second > 15.0);
        assert_eq!(fit.rating, Rating::Well);
        assert!(fit.close_apps);
    }

    #[test]
    fn video_models_need_a_graphics_card_to_run_well() {
        let models = crate::images::models();
        let rate = |hw: &Hardware, id: &str| {
            let model = models.iter().find(|m| m.id == id).unwrap();
            best_variant(hw, model).unwrap().1.rating
        };
        let (fast, large) = (
            "FastVideo/FastWan2.2-TI2V-5B-FullAttn-Diffusers",
            "Lightricks/LTX-2.3",
        );
        assert_eq!(rate(&pc(16, Some((8, false))), fast), Rating::Well);
        assert_eq!(rate(&pc(16, Some((0, true))), fast), Rating::Slow);
        assert_eq!(rate(&pc(8, None), fast), Rating::No);
        assert_eq!(rate(&pc(16, Some((8, false))), large), Rating::No);
        assert_eq!(rate(&pc(64, Some((24, false))), large), Rating::Well);
    }

    #[test]
    fn full_disk_is_flagged() {
        let mut hw = pc(32, None);
        hw.disk_free = GIB;
        let m = model(4.0, 1.0);
        assert!(!assess(&hw, &m, &m.variants[0]).enough_disk);
    }
}
