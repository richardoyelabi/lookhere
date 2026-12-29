//! Temporary: compare speech models and settings. Arguments: model, then WAV files.
use std::time::Instant;
use whisper_rs::*;

fn main() {
    let set = |name: &str| std::env::var(name).is_ok_and(|value| value == "1");
    let args: Vec<String> = std::env::args().skip(1).collect();
    whisper_rs::install_logging_hooks();
    let mut options = WhisperContextParameters::default();
    options.flash_attn(set("FLASH"));
    let context = WhisperContext::new_with_params(&args[0], options).unwrap();
    for path in &args[1..] {
        let bytes = std::fs::read(path).unwrap();
        let sound: Vec<f32> = bytes[44..]
            .chunks_exact(2)
            .map(|pair| i16::from_le_bytes([pair[0], pair[1]]) as f32 / 32768.0)
            .collect();
        let mut state = context.create_state().unwrap();
        let strategy = if set("BEAM") {
            SamplingStrategy::BeamSearch { beam_size: 5, patience: -1.0 }
        } else {
            SamplingStrategy::Greedy { best_of: 1 }
        };
        let mut params = FullParams::new(strategy);
        params.set_language(Some("auto"));
        params.set_n_threads(4);
        params.set_print_progress(false);
        params.set_print_realtime(false);
        params.set_print_timestamps(false);
        params.set_no_context(!set("CONTEXT"));
        let start = Instant::now();
        state.full(params, &sound).unwrap();
        let seconds = start.elapsed().as_secs_f64();
        let text: String = state
            .as_iter()
            .filter(|segment| segment.no_speech_probability() < 0.6)
            .map(|segment| segment.to_str_lossy().unwrap().into_owned())
            .collect();
        println!("{}", serde_json::json!({"file": path, "seconds": seconds, "text": text}));
    }
}
