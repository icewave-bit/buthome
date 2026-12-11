pub struct Glyph {
    pub mask: &'static [u8],
    pub width: i32,
    pub height: i32,
}

struct Pack {
    glyphs: Vec<(usize, usize, i32, i32)>,
    bytes: &'static [u8],
}

fn pack() -> &'static Pack {
    use std::sync::OnceLock;
    static PACK: OnceLock<Pack> = OnceLock::new();
    PACK.get_or_init(|| {
        let bytes = include_bytes!(concat!(env!("OUT_DIR"), "/icons.bin"));
        let mut glyphs = Vec::new();
        let mut cursor = 0;
        while cursor + 8 <= bytes.len() {
            let width = i32::from_le_bytes(bytes[cursor..cursor + 4].try_into().unwrap());
            let height = i32::from_le_bytes(bytes[cursor + 4..cursor + 8].try_into().unwrap());
            cursor += 8;
            let count = (width * height) as usize;
            glyphs.push((cursor, count, width, height));
            cursor += count;
        }
        Pack { glyphs, bytes }
    })
}

fn glyph(index: usize) -> Glyph {
    let pack = pack();
    let (start, count, width, height) = pack.glyphs[index];
    Glyph {
        mask: &pack.bytes[start..start + count],
        width,
        height,
    }
}

pub fn sms() -> Glyph {
    glyph(0)
}

pub fn sound_normal() -> Glyph {
    glyph(1)
}

pub fn sound_vibrate() -> Glyph {
    glyph(2)
}

pub fn sound_silent() -> Glyph {
    glyph(3)
}

pub fn battery(stage: crate::status::BatteryStage) -> Glyph {
    use crate::status::BatteryStage;
    let index = match stage {
        BatteryStage::Low => 4,
        BatteryStage::Mid => 5,
        BatteryStage::High => 6,
    };
    glyph(index)
}

pub fn charging() -> Glyph {
    glyph(7)
}

pub fn camera() -> Glyph {
    glyph(8)
}

pub fn alarm() -> Glyph {
    glyph(9)
}

pub fn radio() -> Glyph {
    glyph(10)
}

pub fn recent() -> Glyph {
    glyph(11)
}

pub fn play() -> Glyph {
    glyph(12)
}

pub fn signal(level: u8) -> Glyph {
    glyph(16 + level.min(5) as usize)
}

pub fn network(kind: crate::status::Network) -> Glyph {
    use crate::status::Network;
    let index = match kind {
        Network::G2 => 13,
        Network::G3 => 14,
        Network::G4 => 15,
    };
    glyph(index)
}
