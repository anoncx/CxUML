use slint::{Image, Rgba8Pixel, SharedPixelBuffer};

pub fn tile(step: u32, dark: bool) -> Image {
    let step = step.max(4);
    let mut buf = SharedPixelBuffer::<Rgba8Pixel>::new(step, step);
    let px = buf.make_mut_slice();
    let tone = if dark { 255 } else { 0 };
    for (x, y, a) in [(0, 0, 70u8), (1, 0, 34), (0, 1, 34), (1, 1, 18)] {
        px[(y * step + x) as usize] = Rgba8Pixel { r: tone, g: tone, b: tone, a: if dark { a / 2 } else { a } };
    }
    Image::from_rgba8(buf)
}
