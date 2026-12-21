use crate::RgbaImage;

/// Removes a key colour: pixels within `tolerance` of it become transparent, with a soft edge of
/// `softness` beyond that. Distances are Euclidean in RGB, normalised to 0..=1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChromaKey {
    pub key: [u8; 3],
    pub tolerance: f32,
    pub softness: f32,
}

impl ChromaKey {
    #[must_use]
    pub fn green() -> Self {
        Self {
            key: [0, 255, 0],
            tolerance: 0.25,
            softness: 0.1,
        }
    }

    pub fn apply(&self, image: &mut RgbaImage) {
        for px in image.pixels_mut().as_chunks_mut::<4>().0 {
            let d = self.distance(*px);
            let keep = if d <= self.tolerance {
                0.0
            } else if self.softness > 0.0 && d < self.tolerance + self.softness {
                (d - self.tolerance) / self.softness
            } else {
                1.0
            };
            px[3] = (f32::from(px[3]) * keep).round() as u8;
        }
    }

    fn distance(&self, px: [u8; 4]) -> f32 {
        let sq: f32 = (0..3)
            .map(|i| (f32::from(px[i]) - f32::from(self.key[i])).powi(2))
            .sum();
        sq.sqrt() / (255.0 * 3f32.sqrt())
    }
}
