//! Small in-memory image helpers (no files, no codecs).

use super::types::{Image, Rect};

impl Image {
    /// A solid image, for tests and placeholders.
    pub fn filled(width: u32, height: u32, bgra: [u8; 4]) -> Image {
        let mut data = Vec::with_capacity(width as usize * height as usize * 4);
        for _ in 0..(width as usize * height as usize) {
            data.extend_from_slice(&bgra);
        }
        Image {
            width,
            height,
            bgra: data,
        }
    }

    fn px(&self, x: u32, y: u32) -> [u8; 4] {
        let i = (y as usize * self.width as usize + x as usize) * 4;
        [
            self.bgra[i],
            self.bgra[i + 1],
            self.bgra[i + 2],
            self.bgra[i + 3],
        ]
    }

    /// True when the buffer is the size it claims to be.
    pub fn is_valid(&self) -> bool {
        self.width > 0
            && self.height > 0
            && self.bgra.len() == self.width as usize * self.height as usize * 4
    }
}

/// A capture that came back blank: (nearly) one colour everywhere. PrintWindow
/// does this for some GPU-drawn windows, so the caller falls back to the screen.
pub fn is_blank(img: &Image) -> bool {
    if !img.is_valid() {
        return true;
    }
    let first = img.px(0, 0);
    let step = ((img.width as usize * img.height as usize) / 20_000).max(1);
    let total = img.width as usize * img.height as usize;
    let (mut same, mut seen) = (0usize, 0usize);
    let mut i = 0;
    while i < total {
        let p = &img.bgra[i * 4..i * 4 + 3];
        if p == &first[..3] {
            same += 1;
        }
        seen += 1;
        i += step;
    }
    same as f64 / seen as f64 > 0.995
}

/// Enlarges by a whole factor with bilinear filtering. Windows OCR reads small UI
/// captions (about 11 px tall) much better at 2x.
pub fn upscale(img: &Image, factor: u32) -> Image {
    if factor <= 1 || !img.is_valid() {
        return img.clone();
    }
    let (w, h) = (img.width, img.height);
    let (nw, nh) = (w * factor, h * factor);
    let mut out = vec![0u8; nw as usize * nh as usize * 4];
    let f = f64::from(factor);
    for y in 0..nh {
        let sy = ((f64::from(y) + 0.5) / f - 0.5).clamp(0.0, f64::from(h - 1));
        let y0 = sy.floor() as u32;
        let y1 = (y0 + 1).min(h - 1);
        let fy = sy - f64::from(y0);
        for x in 0..nw {
            let sx = ((f64::from(x) + 0.5) / f - 0.5).clamp(0.0, f64::from(w - 1));
            let x0 = sx.floor() as u32;
            let x1 = (x0 + 1).min(w - 1);
            let fx = sx - f64::from(x0);
            let (a, b, c, d) = (
                img.px(x0, y0),
                img.px(x1, y0),
                img.px(x0, y1),
                img.px(x1, y1),
            );
            let o = (y as usize * nw as usize + x as usize) * 4;
            for ch in 0..4 {
                let top = f64::from(a[ch]) * (1.0 - fx) + f64::from(b[ch]) * fx;
                let bottom = f64::from(c[ch]) * (1.0 - fx) + f64::from(d[ch]) * fx;
                out[o + ch] = (top * (1.0 - fy) + bottom * fy).round() as u8;
            }
        }
    }
    Image {
        width: nw,
        height: nh,
        bgra: out,
    }
}

/// Paints screen rectangles solid grey in a window image whose top-left corner is
/// at `origin` on screen. Used to hide password fields before the image goes
/// anywhere.
pub fn mask(img: &mut Image, origin: (i32, i32), rects: &[Rect]) {
    if !img.is_valid() {
        return;
    }
    let bounds = Rect::new(0, 0, img.width as i32, img.height as i32);
    for r in rects {
        let local = Rect::new(
            r.left - origin.0,
            r.top - origin.1,
            r.right - origin.0,
            r.bottom - origin.1,
        )
        .intersection(&bounds);
        for y in local.top..local.bottom {
            for x in local.left..local.right {
                let i = (y as usize * img.width as usize + x as usize) * 4;
                img.bgra[i..i + 4].copy_from_slice(&[128, 128, 128, 255]);
            }
        }
    }
}

/// The OCR upscale factor: 2x unless that would pass the engine's size limit.
pub fn ocr_scale(width: u32, height: u32, max_dimension: u32) -> u32 {
    if width.max(height) * 2 <= max_dimension {
        2
    } else {
        1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blank_detection() {
        assert!(is_blank(&Image::filled(100, 50, [0, 0, 0, 255])));
        let mut img = Image::filled(100, 50, [255, 255, 255, 255]);
        assert!(is_blank(&img));
        for y in 10..30 {
            for x in 10..60 {
                let i = (y * 100 + x) * 4;
                img.bgra[i..i + 3].copy_from_slice(&[0, 0, 0]);
            }
        }
        assert!(!is_blank(&img));
        assert!(is_blank(&Image {
            width: 3,
            height: 3,
            bgra: vec![]
        }));
    }

    #[test]
    fn upscale_doubles_and_keeps_colours() {
        let mut img = Image::filled(2, 1, [0, 0, 0, 255]);
        img.bgra[4..8].copy_from_slice(&[200, 100, 50, 255]);
        let big = upscale(&img, 2);
        assert_eq!((big.width, big.height), (4, 2));
        assert!(big.is_valid());
        assert_eq!(big.px(0, 0), [0, 0, 0, 255]);
        assert_eq!(big.px(3, 1), [200, 100, 50, 255]);
        let mid = big.px(1, 0);
        assert!(mid[0] > 0 && mid[0] < 200);
    }

    #[test]
    fn mask_paints_only_inside_the_window() {
        let mut img = Image::filled(10, 10, [0, 0, 0, 255]);
        mask(&mut img, (100, 100), &[Rect::new(98, 98, 102, 102)]);
        assert_eq!(img.px(0, 0), [128, 128, 128, 255]);
        assert_eq!(img.px(1, 1), [128, 128, 128, 255]);
        assert_eq!(img.px(2, 2), [0, 0, 0, 255]);
    }

    #[test]
    fn ocr_scale_respects_engine_limit() {
        assert_eq!(ocr_scale(1920, 1080, 10_000), 2);
        assert_eq!(ocr_scale(3840, 2160, 4_000), 1);
    }
}
