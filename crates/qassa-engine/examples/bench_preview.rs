//! How long preview frames and export take on this computer.
//! `cargo run --release -p qassa-engine --example bench_preview -- video.mp4`
use qassa_engine::Engine;
use qassa_timeline::Time;
use std::time::Instant;

fn main() {
    let path = std::env::args().nth(1).expect("a video file");
    let mut engine = Engine::default();
    engine.import(&[path]).unwrap();
    for (w, h) in [(304, 540), (608, 1080)] {
        let start = Instant::now();
        let n = 90;
        for i in 0..n {
            engine.render_frame(Time::from_seconds(i as f64 / 30.0), w, h).unwrap();
        }
        println!("preview {w}x{h}: {:.1} ms a frame (playing order)", start.elapsed().as_secs_f64() * 1000.0 / n as f64);
    }
    let out = std::env::temp_dir().join("qassa-bench.mp4");
    let start = Instant::now();
    let opts = qassa_engine::ExportOptions::default();
    qassa_engine::export(engine.timeline(), &out, opts, &mut |_| true).unwrap();
    let secs = engine.timeline().duration().as_seconds();
    println!("export: {:.2} s for {secs:.1} s of video ({:.1}x real time)", start.elapsed().as_secs_f64(), secs / start.elapsed().as_secs_f64());
}
