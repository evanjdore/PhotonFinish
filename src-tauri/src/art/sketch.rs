//! Turning a photograph into a pencil-style line drawing with a small neural network.
//!
//! The network is the generator from "Learning to generate line drawings that convey
//! geometry and semantics" (Chan, Durand & Isola, CVPR 2022; code MIT-licensed at
//! github.com/carolineec/informative-drawings). It is small enough to run here directly:
//! a 7x7 convolution, two that halve the size, three residual blocks, two that double
//! the size back, and a final 7x7 convolution, with instance normalisation and ReLU
//! between. Its weights are read from a `.safetensors` file made by
//! `tools/convert_sketch_weights.py`.

use super::picture::Picture;
use image::{DynamicImage, RgbImage};
use std::collections::HashMap;

/// Length of the shorter side the network is shown, pixels. The network was trained
/// near this scale; much larger and its lines turn thin and fussy.
const SHORT_SIDE: f64 = 512.0;

/// A copy of a picture in colour at the size the network works at, with see-through
/// areas shown as white paper. Both sides are multiples of 4, as the network needs.
pub fn colours(image: &DynamicImage) -> RgbImage {
    colours_at(image, SHORT_SIDE)
}

/// As [`colours`], at a chosen length for the shorter side. Shown a smaller picture the
/// network draws fewer, bolder lines; shown a larger one it draws more, finer ones.
pub fn colours_at(image: &DynamicImage, short_side: f64) -> RgbImage {
    let scale = short_side / image.width().min(image.height()).max(1) as f64;
    let side = |length: u32| (((length as f64 * scale / 4.0).round() as u32) * 4).max(8);
    let small = image
        .resize_exact(side(image.width()), side(image.height()), image::imageops::FilterType::CatmullRom)
        .to_rgba8();
    RgbImage::from_fn(small.width(), small.height(), |x, y| {
        let [r, g, b, a] = small.get_pixel(x, y).0.map(|c| c as f32 / 255.0);
        image::Rgb([r, g, b].map(|c| ((c * a + (1.0 - a)) * 255.0).round() as u8))
    })
}

/// Residual blocks in the published models.
const BLOCKS: usize = 3;
/// Most working memory one convolution may take for its unrolled patches, in values.
const PATCH_BUDGET: usize = 8 << 20;

/// An image or stack of feature maps: `channels` planes of `height` x `width`.
#[derive(Clone, Debug, PartialEq)]
struct Planes {
    channels: usize,
    height: usize,
    width: usize,
    data: Vec<f32>,
}

impl Planes {
    fn new(channels: usize, height: usize, width: usize) -> Planes {
        Planes {
            channels,
            height,
            width,
            data: vec![0.0; channels * height * width],
        }
    }
}

/// One convolution's learned numbers.
#[derive(Clone, Debug)]
struct Layer {
    /// For an ordinary convolution `[out, in, k, k]`; for an upsampling one `[in, out, k, k]`.
    shape: [usize; 4],
    weight: Vec<f32>,
    bias: Vec<f32>,
}

/// The drawing network with its weights loaded.
pub struct Network {
    first: Layer,
    down: [Layer; 2],
    blocks: Vec<[Layer; 2]>,
    up: [Layer; 2],
    last: Layer,
}

impl Network {
    /// Read the weights from the bytes of a `.safetensors` file.
    pub fn from_safetensors(bytes: &[u8]) -> Result<Network, String> {
        let tensors = read_safetensors(bytes)?;
        let layer = |name: &str| -> Result<Layer, String> {
            let (shape, weight) = tensors.get(&format!("{name}.weight")).ok_or(format!("missing {name}.weight"))?;
            let (_, bias) = tensors.get(&format!("{name}.bias")).ok_or(format!("missing {name}.bias"))?;
            let shape: [usize; 4] = shape.as_slice().try_into().map_err(|_| format!("{name} has the wrong shape"))?;
            Ok(Layer {
                shape,
                weight: weight.clone(),
                bias: bias.clone(),
            })
        };
        let mut blocks = Vec::new();
        for i in 0..BLOCKS {
            blocks.push([layer(&format!("model2.{i}.conv_block.1"))?, layer(&format!("model2.{i}.conv_block.5"))?]);
        }
        Ok(Network {
            first: layer("model0.1")?,
            down: [layer("model1.0")?, layer("model1.3")?],
            blocks,
            up: [layer("model3.0")?, layer("model3.3")?],
            last: layer("model4.1")?,
        })
    }

    /// Draw a picture prepared by [`colours`], as a pencil drawing of the same size.
    pub fn sketch(&self, colours: &RgbImage) -> Picture {
        let rgb: Vec<f32> = colours.as_raw().iter().map(|&c| c as f32 / 255.0).collect();
        Picture {
            width: colours.width(),
            height: colours.height(),
            luma: self.draw(colours.width() as usize, colours.height() as usize, &rgb),
        }
    }

    /// Draw a picture. `rgb` holds `height` x `width` pixels as red, green, blue values
    /// from 0 to 1; both sides must be multiples of 4. Returns one brightness per pixel:
    /// 1 is blank paper and 0 is a full pencil line.
    pub fn draw(&self, width: usize, height: usize, rgb: &[f32]) -> Vec<f32> {
        assert!(width % 4 == 0 && height % 4 == 0 && rgb.len() == width * height * 3);
        let mut x = Planes::new(3, height, width);
        for (i, pixel) in rgb.as_chunks::<3>().0.iter().enumerate() {
            for (c, &value) in pixel.iter().enumerate() {
                x.data[c * width * height + i] = value;
            }
        }

        let mut x = relu(instance_norm(convolve(&reflect_pad(&x, 3), &self.first, 1, 0)));
        for layer in &self.down {
            x = relu(instance_norm(convolve(&x, layer, 2, 1)));
        }
        for [a, b] in &self.blocks {
            let inner = relu(instance_norm(convolve(&reflect_pad(&x, 1), a, 1, 0)));
            let inner = instance_norm(convolve(&reflect_pad(&inner, 1), b, 1, 0));
            x.data.iter_mut().zip(&inner.data).for_each(|(x, y)| *x += y);
        }
        for layer in &self.up {
            x = relu(instance_norm(upsample(&x, layer)));
        }
        let mut out = convolve(&reflect_pad(&x, 3), &self.last, 1, 0);
        out.data.iter_mut().for_each(|v| *v = 1.0 / (1.0 + (-*v).exp()));
        out.data
    }
}

/// A named block of numbers from the weights file: its shape and its values.
type Tensor = (Vec<usize>, Vec<f32>);

/// Read every 32-bit float tensor from a safetensors file: an 8-byte length, a JSON
/// index of names, shapes and byte ranges, then the raw numbers.
fn read_safetensors(bytes: &[u8]) -> Result<HashMap<String, Tensor>, String> {
    const BAD: &str = "the drawing model's file is damaged";
    let length = bytes.get(..8).ok_or(BAD)?;
    let length = u64::from_le_bytes(length.try_into().unwrap()) as usize;
    let index = bytes.get(8..8usize.checked_add(length).ok_or(BAD)?).ok_or(BAD)?;
    let body = &bytes[8 + length..];
    let index: serde_json::Value = serde_json::from_slice(index).map_err(|_| BAD)?;
    let mut tensors = HashMap::new();
    for (name, entry) in index.as_object().ok_or(BAD)? {
        if name == "__metadata__" {
            continue;
        }
        if entry["dtype"] != "F32" {
            return Err(BAD.into());
        }
        let numbers = |value: &serde_json::Value| -> Option<Vec<usize>> {
            value.as_array()?.iter().map(|n| n.as_u64().map(|n| n as usize)).collect()
        };
        let shape = numbers(&entry["shape"]).ok_or(BAD)?;
        let range = numbers(&entry["data_offsets"]).ok_or(BAD)?;
        let [from, to] = range[..] else { return Err(BAD.into()) };
        let raw = body.get(from..to).ok_or(BAD)?;
        if raw.len() != shape.iter().product::<usize>() * 4 {
            return Err(BAD.into());
        }
        let values = raw.as_chunks::<4>().0.iter().map(|&b| f32::from_le_bytes(b)).collect();
        tensors.insert(name.clone(), (shape, values));
    }
    Ok(tensors)
}

/// Grow each plane by `by` pixels on every side, mirroring the picture at its edges
/// (without repeating the edge pixel itself).
fn reflect_pad(x: &Planes, by: usize) -> Planes {
    let mut out = Planes::new(x.channels, x.height + 2 * by, x.width + 2 * by);
    let mirror = |i: usize, size: usize| -> usize {
        let i = i as isize - by as isize;
        let last = size as isize - 1;
        (if i < 0 { -i } else if i > last { 2 * last - i } else { i }) as usize
    };
    for c in 0..x.channels {
        for y in 0..out.height {
            let sy = mirror(y, x.height);
            for px in 0..out.width {
                let sx = mirror(px, x.width);
                out.data[(c * out.height + y) * out.width + px] = x.data[(c * x.height + sy) * x.width + sx];
            }
        }
    }
    out
}

/// An ordinary convolution with a square kernel, with `pad` zeros around the input.
///
/// Each output pixel is a weighted sum of the patch of input under the kernel. The
/// patches are unrolled into the columns of a matrix ("im2col") so that the whole layer
/// becomes one matrix multiplication, done a band of rows at a time to bound memory.
fn convolve(x: &Planes, layer: &Layer, stride: usize, pad: usize) -> Planes {
    let [outputs, inputs, k, _] = layer.shape;
    assert_eq!(inputs, x.channels);
    let out_h = (x.height + 2 * pad - k) / stride + 1;
    let out_w = (x.width + 2 * pad - k) / stride + 1;
    let mut out = Planes::new(outputs, out_h, out_w);
    let patch = inputs * k * k;
    let band = (PATCH_BUDGET / (patch * out_w)).clamp(1, out_h);
    let mut columns = vec![0.0f32; patch * band * out_w];
    let mut product = vec![0.0f32; outputs * band * out_w];

    for top in (0..out_h).step_by(band) {
        let rows = band.min(out_h - top);
        let n = rows * out_w;
        for c in 0..inputs {
            for ky in 0..k {
                for kx in 0..k {
                    let row_of_matrix = (c * k + ky) * k + kx;
                    let target = &mut columns[row_of_matrix * n..(row_of_matrix + 1) * n];
                    for r in 0..rows {
                        let sy = ((top + r) * stride + ky) as isize - pad as isize;
                        let line = &mut target[r * out_w..(r + 1) * out_w];
                        if sy < 0 || sy >= x.height as isize {
                            line.fill(0.0);
                            continue;
                        }
                        let source = &x.data[(c * x.height + sy as usize) * x.width..][..x.width];
                        for (ox, value) in line.iter_mut().enumerate() {
                            let sx = (ox * stride + kx) as isize - pad as isize;
                            *value = if sx < 0 || sx >= x.width as isize { 0.0 } else { source[sx as usize] };
                        }
                    }
                }
            }
        }
        // product (outputs x n) = weight (outputs x patch) . columns (patch x n)
        unsafe {
            matrixmultiply::sgemm(
                outputs,
                patch,
                n,
                1.0,
                layer.weight.as_ptr(),
                patch as isize,
                1,
                columns.as_ptr(),
                n as isize,
                1,
                0.0,
                product.as_mut_ptr(),
                n as isize,
                1,
            );
        }
        for o in 0..outputs {
            let target = &mut out.data[(o * out_h + top) * out_w..][..n];
            for (value, &sum) in target.iter_mut().zip(&product[o * n..(o + 1) * n]) {
                *value = sum + layer.bias[o];
            }
        }
    }
    out
}

/// A convolution that doubles the size (PyTorch's `ConvTranspose2d` with a 3x3 kernel,
/// stride 2, padding 1 and output padding 1). Every input pixel adds a weighted copy of
/// the kernel into the output, centred on the pixel's doubled position.
fn upsample(x: &Planes, layer: &Layer) -> Planes {
    let [inputs, outputs, k, _] = layer.shape;
    assert_eq!((inputs, k), (x.channels, 3));
    let (out_h, out_w) = (x.height * 2, x.width * 2);
    let n = x.height * x.width;
    let spread = outputs * k * k;
    // stamps (spread x n) = weight^T (spread x inputs) . x (inputs x n)
    let mut stamps = vec![0.0f32; spread * n];
    unsafe {
        matrixmultiply::sgemm(
            spread,
            inputs,
            n,
            1.0,
            layer.weight.as_ptr(),
            1,
            spread as isize,
            x.data.as_ptr(),
            n as isize,
            1,
            0.0,
            stamps.as_mut_ptr(),
            n as isize,
            1,
        );
    }
    let mut out = Planes::new(outputs, out_h, out_w);
    for o in 0..outputs {
        out.data[o * out_h * out_w..(o + 1) * out_h * out_w].fill(layer.bias[o]);
        for ky in 0..k {
            for kx in 0..k {
                let stamp = &stamps[((o * k + ky) * k + kx) * n..][..n];
                for y in 0..x.height {
                    let ty = (y * 2 + ky) as isize - 1;
                    if ty < 0 || ty >= out_h as isize {
                        continue;
                    }
                    for px in 0..x.width {
                        let tx = (px * 2 + kx) as isize - 1;
                        if tx >= 0 && tx < out_w as isize {
                            out.data[(o * out_h + ty as usize) * out_w + tx as usize] += stamp[y * x.width + px];
                        }
                    }
                }
            }
        }
    }
    out
}

/// Shift and scale each plane to have zero mean and unit spread.
fn instance_norm(mut x: Planes) -> Planes {
    let n = x.height * x.width;
    for plane in x.data.chunks_exact_mut(n) {
        let mean = plane.iter().map(|&v| v as f64).sum::<f64>() / n as f64;
        let variance = plane.iter().map(|&v| (v as f64 - mean).powi(2)).sum::<f64>() / n as f64;
        let scale = 1.0 / (variance + 1e-5).sqrt();
        plane.iter_mut().for_each(|v| *v = ((*v as f64 - mean) * scale) as f32);
    }
    x
}

fn relu(mut x: Planes) -> Planes {
    x.data.iter_mut().for_each(|v| *v = v.max(0.0));
    x
}

#[cfg(test)]
mod tests {
    use super::*;

    fn planes(channels: usize, height: usize, width: usize, data: &[f32]) -> Planes {
        Planes {
            channels,
            height,
            width,
            data: data.to_vec(),
        }
    }

    #[test]
    fn reflection_mirrors_without_repeating_the_edge() {
        let padded = reflect_pad(&planes(1, 3, 4, &[1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0, 11.0, 12.0]), 1);
        assert_eq!(&padded.data[..6], [6.0, 5.0, 6.0, 7.0, 8.0, 7.0]);
        assert_eq!(&padded.data[6..12], [2.0, 1.0, 2.0, 3.0, 4.0, 3.0]);
    }

    #[test]
    fn convolution_sums_the_patch_under_the_kernel() {
        // A 3x3 kernel of ones over a 3x3 picture with one zero of padding: each output
        // is the sum of the pixel and its neighbours, plus the bias.
        let layer = Layer {
            shape: [1, 1, 3, 3],
            weight: vec![1.0; 9],
            bias: vec![0.5],
        };
        let out = convolve(&planes(1, 3, 3, &[1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0]), &layer, 1, 1);
        assert_eq!(out.data, [12.5, 21.5, 16.5, 27.5, 45.5, 33.5, 24.5, 39.5, 28.5]);
        // With stride 2 only every other position is kept.
        let out = convolve(&planes(1, 4, 4, &[1.0; 16]), &layer, 2, 1);
        assert_eq!((out.height, out.width), (2, 2));
        assert_eq!(out.data, [4.5, 6.5, 6.5, 9.5]);
    }

    #[test]
    fn convolution_mixes_channels() {
        // Two outputs from two inputs with a 1x1 kernel: a plain matrix product.
        let layer = Layer {
            shape: [2, 2, 1, 1],
            weight: vec![1.0, 2.0, 3.0, 4.0],
            bias: vec![0.0, 10.0],
        };
        let out = convolve(&planes(2, 1, 2, &[1.0, 2.0, 5.0, 6.0]), &layer, 1, 0);
        assert_eq!(out.data, [11.0, 14.0, 33.0, 40.0]);
    }

    #[test]
    fn upsampling_doubles_the_size() {
        // A kernel that is 1 only at its centre copies each pixel to its doubled spot.
        let mut weight = vec![0.0; 9];
        weight[4] = 1.0;
        let layer = Layer {
            shape: [1, 1, 3, 3],
            weight,
            bias: vec![0.0],
        };
        let out = upsample(&planes(1, 2, 2, &[1.0, 2.0, 3.0, 4.0]), &layer);
        assert_eq!((out.height, out.width), (4, 4));
        #[rustfmt::skip]
        assert_eq!(out.data, [
            1.0, 0.0, 2.0, 0.0,
            0.0, 0.0, 0.0, 0.0,
            3.0, 0.0, 4.0, 0.0,
            0.0, 0.0, 0.0, 0.0,
        ]);
    }

    #[test]
    fn instance_norm_centres_and_scales_each_plane() {
        let out = instance_norm(planes(2, 1, 2, &[1.0, 3.0, 10.0, 10.0]));
        assert!((out.data[0] + 1.0).abs() < 1e-4 && (out.data[1] - 1.0).abs() < 1e-4);
        assert_eq!(&out.data[2..], [0.0, 0.0]);
    }

    #[test]
    fn colours_are_sized_for_the_network_and_flattened_onto_white() {
        let clear = image::RgbaImage::from_pixel(300, 200, image::Rgba([0, 0, 0, 0]));
        let small = colours(&DynamicImage::ImageRgba8(clear));
        assert_eq!((small.width(), small.height()), (768, 512));
        assert_eq!(small.get_pixel(10, 10).0, [255, 255, 255]);
    }

    /// Uses the real weights, so it is skipped where they have been left out.
    #[test]
    fn the_real_model_draws_dark_lines_on_white_paper() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/resources/sketch.safetensors");
        let Ok(bytes) = std::fs::read(path) else { return };
        let network = Network::from_safetensors(&bytes).unwrap();
        // A dark disc on a light background.
        let photo = image::RgbImage::from_fn(96, 96, |x, y| {
            let inside = (x as f32 - 48.0).hypot(y as f32 - 48.0) < 28.0;
            image::Rgb(if inside { [40, 60, 90] } else { [230, 225, 215] })
        });
        let drawing = network.sketch(&photo);
        let at = |x: usize, y: usize| drawing.luma[y * 96 + x];
        // Blank paper away from the disc and in its middle; a line on its rim.
        assert!(at(5, 5) > 0.9 && at(48, 48) > 0.7, "{} {}", at(5, 5), at(48, 48));
        let rim = (18..24).map(|x| at(x, 48)).fold(1.0f32, f32::min);
        // (A flat synthetic disc gets a fainter line than a real photograph does.)
        assert!(rim < 0.6, "no line on the rim: {rim}");
    }

    #[test]
    fn a_damaged_weights_file_is_refused() {
        assert!(Network::from_safetensors(b"nonsense").is_err());
        assert!(Network::from_safetensors(&[]).is_err());
        let mut huge = u64::MAX.to_le_bytes().to_vec();
        huge.extend_from_slice(b"{}");
        assert!(Network::from_safetensors(&huge).is_err());
    }
}
