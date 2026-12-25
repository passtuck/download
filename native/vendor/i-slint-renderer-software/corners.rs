use crate::{PhysicalRegion, TargetPixel};
use core::sync::atomic::{AtomicU32, Ordering};

#[allow(missing_docs)]
pub static CORNER_RADIUS: AtomicU32 = AtomicU32::new(0);

#[allow(unsafe_code)]
pub(crate) fn round<P: TargetPixel>(buffer: &mut [P], stride: usize, region: &PhysicalRegion) {
    let radius = CORNER_RADIUS.load(Ordering::Relaxed) as usize;
    if radius == 0 || stride == 0 || core::mem::size_of::<P>() != 4 {
        return;
    }
    let rows = buffer.len() / stride;
    if stride < radius * 2 || rows < radius * 2 {
        return;
    }
    for y in 0..radius {
        for x in 0..radius {
            let far = |v: usize| radius as f32 - v as f32 - 0.5;
            let distance = (far(x) * far(x) + far(y) * far(y)).sqrt();
            let cover = ((radius as f32 - distance + 0.5).clamp(0., 1.) * 256.) as u32;
            if cover == 256 {
                continue;
            }
            for (px, py) in [(x, y), (stride - 1 - x, y), (x, rows - 1 - y), (stride - 1 - x, rows - 1 - y)] {
                let drawn = region.iter().any(|(at, size)| {
                    let (left, top) = (at.x as usize, at.y as usize);
                    (left..left + size.width as usize).contains(&px) && (top..top + size.height as usize).contains(&py)
                });
                if !drawn {
                    continue;
                }
                let pixel = &mut buffer[py * stride + px] as *mut P as *mut [u8; 4];
                unsafe { (*pixel).iter_mut().for_each(|c| *c = (*c as u32 * cover / 256) as u8) };
            }
        }
    }
}
