//! Run the drawing network on raw numbers, to compare it against PyTorch.
//!
//!     cargo run --release --example sketch -- weights.safetensors W H input.f32 output.f32
//!
//! `input.f32` holds H x W x 3 little-endian floats; `output.f32` receives H x W.

use photon_finish_lib::art::sketch::Network;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let [_, weights, width, height, input, output] = args.as_slice() else {
        eprintln!("usage: sketch <weights> <width> <height> <input.f32> <output.f32>");
        std::process::exit(2);
    };
    let (width, height): (usize, usize) = (width.parse().unwrap(), height.parse().unwrap());
    let network = Network::from_safetensors(&std::fs::read(weights).unwrap()).unwrap();
    let rgb: Vec<f32> = std::fs::read(input)
        .unwrap()
        .as_chunks::<4>()
        .0
        .iter()
        .map(|&b| f32::from_le_bytes(b))
        .collect();
    let started = std::time::Instant::now();
    let drawing = network.draw(width, height, &rgb);
    println!("drew {width} x {height} in {:.2?}", started.elapsed());
    let bytes: Vec<u8> = drawing.iter().flat_map(|v| v.to_le_bytes()).collect();
    std::fs::write(output, bytes).unwrap();
}
