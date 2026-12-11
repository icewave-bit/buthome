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

pub fn signal(bars: u8) -> Glyph {
    glyph(bars.min(4) as usize)
}

pub fn sms() -> Glyph {
    glyph(5)
}

pub fn sound_normal() -> Glyph {
    glyph(6)
}

pub fn sound_vibrate() -> Glyph {
    glyph(7)
}

pub fn sound_silent() -> Glyph {
    glyph(8)
}

pub fn battery(stage: crate::status::BatteryStage) -> Glyph {
    use crate::status::BatteryStage;
    let index = match stage {
        BatteryStage::Low => 9,
        BatteryStage::Mid => 10,
        BatteryStage::High => 11,
    };
    glyph(index)
}

pub fn charging() -> Glyph {
    glyph(12)
}
