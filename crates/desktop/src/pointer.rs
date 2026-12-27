//! The pointer's shape, position and highlights. Desktops send it beside the picture.

use lookhere::take::Highlight;

/// Blue, green, red, alpha, with color already multiplied by alpha.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shape {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<u8>,
    /// The point inside the shape that does the pointing.
    pub tip: (i32, i32),
}

#[derive(Clone, Debug, Default)]
pub struct Pointer {
    /// In picture pixels. `None` while it is on another screen, or hidden.
    pub at: Option<(i32, i32)>,
    pub shape: Shape,
}

impl Pointer {
    /// Draw onto a picture of four bytes a pixel, in blue, green, red order.
    pub fn draw(&self, picture: &mut [u8], width: usize, height: usize) {
        let Some(at) = self.at else { return };
        let (left, top) = (at.0 - self.shape.tip.0, at.1 - self.shape.tip.1);
        for y in 0..self.shape.height {
            for x in 0..self.shape.width {
                let (to_x, to_y) = (left + x as i32, top + y as i32);
                if to_x < 0 || to_y < 0 || to_x as usize >= width || to_y as usize >= height {
                    continue;
                }
                let from = &self.shape.pixels[4 * (y * self.shape.width + x)..][..4];
                let to = &mut picture[4 * (to_y as usize * width + to_x as usize)..][..3];
                for (to, from_color) in to.iter_mut().zip(from) {
                    let behind = u32::from(*to) * (255 - u32::from(from[3])) / 255;
                    *to = (behind + u32::from(*from_color)).min(255) as u8;
                }
            }
        }
    }
}

/// Follows the pointer while the highlight shortcut is held.
#[derive(Debug, Default)]
pub struct Highlighter {
    done: Vec<Highlight>,
    held: Option<Highlight>,
}

impl Highlighter {
    /// Some desktops repeat the press while keys are held, so only the first counts.
    pub fn press(&mut self, at_ms: u64) {
        self.held.get_or_insert(Highlight { from_ms: at_ms, to_ms: at_ms, path: Vec::new() });
    }

    pub fn release(&mut self, at_ms: u64) {
        if let Some(mut held) = self.held.take() {
            held.to_ms = at_ms;
            self.done.push(held);
        }
    }

    pub fn follow(&mut self, at: Option<(i32, i32)>) {
        if let (Some(held), Some((x, y))) = (&mut self.held, at) {
            let at = (x as f32, y as f32);
            if held.path.last() != Some(&at) {
                held.path.push(at);
            }
        }
    }

    pub fn finish(mut self, at_ms: u64) -> Vec<Highlight> {
        self.release(at_ms);
        self.done
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pointer_blends_and_is_cut_off_at_the_edges() {
        let shape = Shape {
            width: 2,
            height: 1,
            pixels: vec![100, 0, 0, 128, 0, 0, 255, 255],
            tip: (1, 0),
        };
        let mut picture = vec![200; 2 * 2 * 4];
        Pointer { at: Some((0, 1)), shape: shape.clone() }.draw(&mut picture, 2, 2);
        // Only the tip is on the picture.
        assert_eq!(picture[8..12], [0, 0, 255, 200]);
        assert_eq!(picture[..8], [200; 8]);
        Pointer { at: Some((1, 0)), shape }.draw(&mut picture, 2, 2);
        assert_eq!(picture[..3], [199, 99, 99]);
    }

    #[test]
    fn a_repeated_press_is_one_highlight() {
        let mut highlighter = Highlighter::default();
        highlighter.follow(Some((1, 1)));
        highlighter.press(1000);
        highlighter.follow(Some((10, 20)));
        highlighter.press(1033);
        highlighter.follow(Some((10, 20)));
        highlighter.follow(None);
        highlighter.follow(Some((30, 20)));
        highlighter.release(2000);
        highlighter.release(2001);
        highlighter.press(5000);
        let found = highlighter.finish(6000);
        assert_eq!(found.len(), 2);
        assert_eq!((found[0].from_ms, found[0].to_ms), (1000, 2000));
        assert_eq!(found[0].path, [(10.0, 20.0), (30.0, 20.0)]);
        assert_eq!((found[1].from_ms, found[1].to_ms), (5000, 6000));
    }
}
