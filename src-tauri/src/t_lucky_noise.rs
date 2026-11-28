//! Suppress fine chroma noise when Balanced stretches an extremely dark source.
use super::enhance_interleaved_buffer_preset;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chroma_cleanup_keeps_alpha_and_luminance() {
        let mut pixels = Vec::new();
        for y in 0..32 {
            for x in 0..32 {
                let level = 6 + (x / 4) * 2;
                let red = if x % 3 == 0 && y % 3 == 0 { level + 8 } else { level };
                pixels.extend([red, level, level, 173u8]);
            }
        }
        let mut old = pixels.clone();
        enhance_interleaved_buffer_preset(&mut old,4,1);
        balanced(&mut pixels,32,32,4);
        assert_ne!(old,pixels);
        for (before, after) in old.chunks_exact(4).zip(pixels.chunks_exact(4)) {
            assert_eq!(after[3],173);
            if after[..3].iter().all(|&c| c!=0 && c!=255) {
                assert!((luminance(before)-luminance(after)).abs()<=1000);
            }
        }
    }
}

fn luminance(p: &[u8]) -> i32 {
    299 * i32::from(p[0]) + 587 * i32::from(p[1]) + 114 * i32::from(p[2])
}

pub(super) fn balanced(pixels: &mut [u8], width: usize, height: usize, channels: usize) {
    let count = width * height;
    if count == 0 {
        return;
    }
    let mut highlights = 0usize;
    let mut midtones = 0usize;
    for p in pixels.chunks_exact(channels) {
        let y = luminance(p);
        highlights += usize::from(y >= 63_500);
        midtones += usize::from(y >= 31_500);
        if highlights * 20 >= count || midtones * 2 >= count {
            enhance_interleaved_buffer_preset(pixels, channels, 1);
            return;
        }
    }
    enhance_interleaved_buffer_preset(pixels, channels, 1);
    if width < 3 || height < 3 {
        return;
    }
    // Keep the source neighbourhood intact while overwriting output in place.
    let pitch = width * channels;
    let mut rows = [
        pixels[..pitch].to_vec(),
        pixels[..pitch].to_vec(),
        pixels[pitch..2 * pitch].to_vec(),
    ];
    for y in 0..height {
        for x in 0..width {
            let mut chroma = [[0i32; 9]; 3];
            let positions = [x.saturating_sub(1), x, (x + 1).min(width - 1)];
            let center = &rows[1][x * channels..][..channels];
            let mut same_alpha = true;
            for (j, row) in rows.iter().enumerate() {
                for (i, &column) in positions.iter().enumerate() {
                    let p = &row[column * channels..][..channels];
                    if channels == 4 && p[3] != center[3] {
                        same_alpha = false;
                    }
                    let light = luminance(p);
                    for c in 0..3 {
                        chroma[c][3 * j + i] = 1000 * i32::from(p[c]) - light;
                    }
                }
            }
            if !same_alpha {
                continue;
            }
            let med = chroma.map(|mut values| *values.select_nth_unstable(4).1);
            let bias = (299 * med[0] + 587 * med[1] + 114 * med[2]) / 1000;
            let light = luminance(center);
            let offset = y * pitch + x * channels;
            for c in 0..3 {
                pixels[offset + c] = ((light + med[c] - bias + 500) / 1000).clamp(0, 255) as u8;
            }
        }
        rows.rotate_left(1);
        if y + 2 < height {
            rows[2].copy_from_slice(&pixels[(y + 2) * pitch..(y + 3) * pitch]);
        } else {
            let (src, dst) = rows.split_at_mut(2);
            dst[0].copy_from_slice(&src[1]);
        }
    }
}
