//! Minimal Rust consumer of TextDetect (the safe `textdetect` crate).
//!
//! Run from this directory: `cargo run`

use textdetect::Detector;

fn main() {
    // One-shot detection.
    let candidates = textdetect::detect("Утро в маленьком портовом городе".as_bytes());
    println!("one-shot: {} ({} candidates)", candidates[0].encoding, candidates.len());

    // Streaming detection with an explicit end of input.
    let mut d = Detector::new();
    for chunk in ["Утро ", "в маленьком ", "портовом городе"] {
        d.handle_data(chunk.as_bytes());
    }
    d.data_end();
    println!("streaming: {} lang={:?} confidence={:.3}",
             d.encoding(0), d.language(0), d.confidence(0));

    // Candidate ranking with language weighting.
    d.weigh_language("ru", 0.1);
    println!("down-weighting ru → top: {} lang={:?}", d.encoding(0), d.language(0));
}
