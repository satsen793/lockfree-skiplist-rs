use rand::Rng;

pub const MAX_HEIGHT: usize = 32;
pub const LEVEL_PROBABILITY: f64 = 0.5;

/// Generate a random height for a new node probabilistically
pub fn random_height(rng: &mut impl Rng) -> usize {
    let mut height = 1;
    while height < MAX_HEIGHT && rng.gen::<f64>() < LEVEL_PROBABILITY {
        height += 1;
    }
    height
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_random_height_bounds() {
        let mut rng = rand::thread_rng();
        for _ in 0..1000 {
            let h = random_height(&mut rng);
            assert!(h >= 1);
            assert!(h <= MAX_HEIGHT);
        }
    }

    #[test]
    fn test_height_distribution() {
        let mut rng = rand::thread_rng();
        let mut counts = vec![0usize; MAX_HEIGHT + 1];
        
        for _ in 0..100000 {
            let h = random_height(&mut rng);
            counts[h] += 1;
        }

        // Height 1 should be ~50% of all nodes
        let ratio = counts[1] as f64 / 100000.0;
        assert!(ratio > 0.48 && ratio < 0.52, "Height 1 ratio: {}", ratio);
    }
}
