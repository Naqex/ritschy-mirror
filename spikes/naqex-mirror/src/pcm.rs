pub const SAMPLE_RATE: u32 = 48_000;
pub const CHANNELS: usize = 2;
pub const BLOCK_FRAMES: usize = 240;
pub const BLOCK_SAMPLES: usize = BLOCK_FRAMES * CHANNELS;

#[derive(Clone)]
pub struct PcmBlock {
    pub samples: [f32; BLOCK_SAMPLES],
    pub frames: usize,
}

impl Default for PcmBlock {
    fn default() -> Self {
        Self {
            samples: [0.0; BLOCK_SAMPLES],
            frames: 0,
        }
    }
}
