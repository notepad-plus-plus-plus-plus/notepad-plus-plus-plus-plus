//! Minimal Rust consumer of EncodeDetect (the safe `encode-detect` crate).
//!
//! Run from this directory: `cargo run`

use encode_detect::Detector;

fn main() {
    // One-shot detection.
    let candidates = encode_detect::detect("Утро в маленьком портовом городе".as_bytes());
    println!("one-shot: {} ({} candidates)", candidates[0].encoding, candidates.len());

    // Streaming detection with an explicit end of input.
    let mut d = Detector::new();
    for chunk in ["Утро ", "в маленьком ", "портовом городе"] {
        d.feed(chunk.as_bytes());
    }
    d.finish();
    println!("streaming: {} lang={:?} confidence={:.3}",
             d.best().unwrap().encoding,
             d.best().unwrap().language,
             d.best().unwrap().confidence);

    // Candidate ranking with language weighting.
    d.weigh_language("ru", 0.1);
    println!("down-weighting ru → top: {} lang={:?}",
             d.best().unwrap().encoding, d.best().unwrap().language);

    // Detection straight from an io::Read source (file, socket, ...):
    // reads to the end and returns the ranked candidates.
    let text = "Утро в маленьком портовом городе".as_bytes().to_vec();
    let candidates = encode_detect::detect_reader(std::io::Cursor::new(text)).unwrap();
    println!("from a reader: {} ({} candidates)", candidates[0].encoding, candidates.len());
}
