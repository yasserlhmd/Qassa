//! Writes a 30-second piece in every mood: `cargo run --release -p sard-music --example demo -- <folder>`.
fn main() {
    let dir = std::env::args().nth(1).unwrap_or_else(|| ".".into());
    std::fs::create_dir_all(&dir).unwrap();
    for mood in sard_music::Mood::ALL {
        let name = format!("{dir}/{}.wav", format!("{mood:?}").to_lowercase());
        std::fs::write(&name, sard_music::wav(&sard_music::compose(mood, 30.0, 1, 48_000), 48_000)).unwrap();
        println!("{name}");
    }
}
