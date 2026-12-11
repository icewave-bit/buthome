use crate::dock::{dock_top, Slot};
use ndk::hardware_buffer_format::HardwareBufferFormat;
use ndk::native_window::NativeWindow;

use crate::menu::{row_height, AppIcon, Menu};
use crate::status::{BatteryStage, Network, Sound};

const M: &[u8] = &[
    0b10001, 0b11011, 0b10101, 0b10001, 0b10001, 0b10001, 0b10001,
];
const U: &[u8] = &[
    0b00000, 0b00000, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110,
];
const O: &[u8] = &[
    0b00000, 0b00000, 0b01110, 0b10001, 0b10001, 0b10001, 0b01110,
];
const N: &[u8] = &[
    0b00000, 0b00000, 0b10110, 0b11001, 0b10001, 0b10001, 0b10001,
];
const E: &[u8] = &[
    0b00000, 0b00000, 0b01110, 0b10001, 0b11111, 0b10000, 0b01110,
];
const C: &[u8] = &[
    0b01110, 0b10001, 0b10000, 0b10000, 0b10000, 0b10001, 0b01110,
];
const T: &[u8] = &[
    0b00100, 0b00100, 0b01110, 0b00100, 0b00100, 0b00100, 0b00011,
];
const A: &[u8] = &[
    0b00000, 0b00000, 0b01110, 0b00001, 0b01111, 0b10001, 0b01111,
];
const S: &[u8] = &[
    0b00000, 0b00000, 0b01111, 0b10000, 0b01110, 0b00001, 0b11110,
];

struct Frame<'a> {
    pixels: &'a mut [u32],
    width: usize,
    height: usize,
    stride: usize,
    clip_bottom: i32,
}

pub struct Chrome<'a> {
    pub signal: u8,
    pub unread: bool,
    pub sound: Sound,
    pub battery: BatteryStage,
    pub charging: bool,
    pub network: Option<Network>,
    pub service: Option<&'a AppIcon>,
    pub date: Option<&'a AppIcon>,
    pub time: Option<&'a AppIcon>,
}

pub struct PowerChoice<'a> {
    pub cursor: usize,
    pub restart: &'a AppIcon,
    pub shutdown: &'a AppIcon,
}

pub fn draw(
    window: &NativeWindow,
    focus: Slot,
    menu: Option<&Menu>,
    chrome: Option<&Chrome<'_>>,
    menu_label: Option<&AppIcon>,
    contacts_label: Option<&AppIcon>,
    power: Option<PowerChoice<'_>>,
) {
    let Some(mut guard) = lock(window) else {
        return;
    };
    let width = guard.width();
    let height = guard.height();
    let stride = guard.stride();
    if width == 0 || height == 0 || stride < width {
        return;
    }
    let format = guard.format();
    if format != HardwareBufferFormat::R8G8B8A8_UNORM
        && format != HardwareBufferFormat::R8G8B8X8_UNORM
    {
        eprintln!("and_home: unexpected buffer format {format:?}");
        return;
    }
    let len = stride * height;
    let pixels = unsafe { std::slice::from_raw_parts_mut(guard.bits() as *mut u32, len) };
    let mut frame = Frame {
        pixels,
        width,
        height,
        stride,
        clip_bottom: height as i32,
    };
    let menu_open = menu.is_some();
    frame.clear(0);
    if let Some(chrome) = chrome {
        frame.paint_chrome(chrome);
    }
    if let Some(menu) = menu {
        frame.clip_bottom = dock_top(height as i32);
        frame.paint_menu(menu);
        frame.clip_bottom = height as i32;
    }
    if let Some(power) = power {
        frame.clip_bottom = height as i32;
        frame.paint_power(power);
    }
    frame.paint_dock(focus, menu_label, contacts_label, menu_open);
}

fn lock(
    window: &NativeWindow,
) -> Option<ndk::native_window::NativeWindowBufferLockGuard<'_>> {
    if let Err(err) = window.set_buffers_geometry(
        0,
        0,
        Some(HardwareBufferFormat::R8G8B8A8_UNORM),
    ) {
        eprintln!("and_home: set buffer format: {err}");
    }
    match window.lock(None) {
        Ok(guard) => Some(guard),
        Err(err) => {
            eprintln!("and_home: lock window: {err}");
            None
        }
    }
}

impl Frame<'_> {
    fn clear(&mut self, color: u32) {
        for y in 0..self.height {
            let start = y * self.stride;
            self.pixels[start..start + self.width].fill(color);
        }
    }

    fn paint_chrome(&mut self, chrome: &Chrome<'_>) {
        let w = self.width as i32;
        let white = rgba(255, 255, 255, 255);
        let signal = crate::icons::signal(chrome.signal);
        self.blit_glyph(&signal, 2, 1, white);
        if let Some(kind) = chrome.network {
            let network = crate::icons::network(kind);
            let y = 1 + (signal.height - network.height) / 2;
            self.blit_glyph(&network, 2 + signal.width + 2, y, white);
        }
        let service_bottom = self.paint_service(chrome, white);
        self.paint_directions(service_bottom, white);
        let battery = crate::icons::battery(chrome.battery);
        let sound = match chrome.sound {
            Sound::Normal => crate::icons::sound_normal(),
            Sound::Vibrate => crate::icons::sound_vibrate(),
            Sound::Silent => crate::icons::sound_silent(),
        };
        let mut right = w - 2;
        if chrome.charging {
            let bolt = crate::icons::charging();
            right -= bolt.width;
            self.blit_glyph(&bolt, right, 1, white);
            right -= 1;
        }
        right -= battery.width;
        self.blit_glyph(&battery, right, 1, white);
        right -= 2 + sound.width;
        self.blit_glyph(&sound, right, 1, white);
        if chrome.unread {
            let message = crate::icons::sms();
            self.blit_glyph(&message, right - 2 - message.width, 1, white);
        }
        let shelf_bottom = 52;
        if let Some(date) = chrome.date {
            self.blit_mask(date, 4, shelf_bottom - date.height, white);
        }
        if let Some(time) = chrome.time {
            self.blit_mask(
                time,
                w - 4 - time.width,
                shelf_bottom - time.height,
                white,
            );
        }
    }

    fn paint_service(&mut self, chrome: &Chrome<'_>, color: u32) -> i32 {
        let h = self.height as i32;
        let shelf = 52;
        let above_buttons = h - 48;
        let Some(service) = chrome.service else {
            return (shelf + above_buttons) / 2;
        };
        let w = self.width as i32;
        let y = (shelf + above_buttons - service.height) / 2;
        self.blit_mask(service, (w - service.width) / 2, y, color);
        y + service.height
    }

    fn paint_directions(&mut self, below: i32, color: u32) {
        let recent = crate::icons::recent();
        let camera = crate::icons::camera();
        let alarm = crate::icons::alarm();
        let radio = crate::icons::radio();
        let play = crate::icons::play();
        let w = self.width as i32;
        let cx = w / 2;
        let above_buttons = self.height as i32 - 48;
        let icon = recent.height.max(camera.height).max(play.height);
        let gap = 2;
        let block = icon + gap + play.height + gap + icon + gap + icon + gap + play.height;
        let mut top = below + 10;
        if top + block > above_buttons - 4 {
            top = above_buttons - 4 - block;
        }
        // Along each arrow: the arrow, then the icon.
        self.blit_glyph(&recent, cx - recent.width / 2, top, color);
        self.blit_turned(
            &play,
            cx - play.width / 2,
            top + recent.height + gap,
            3,
            color,
        );
        let mid = top + icon + gap + play.height + gap;
        let side = 22;
        let left_arrow = cx - side - play.width;
        self.blit_glyph(&camera, left_arrow - gap - camera.width, mid, color);
        self.blit_turned(&play, left_arrow, mid + (icon - play.height) / 2, 2, color);
        self.blit_turned(&play, cx + side, mid + (icon - play.height) / 2, 0, color);
        self.blit_glyph(&alarm, cx + side + play.width + gap, mid, color);
        let low = mid + icon + gap;
        self.blit_turned(&play, cx - play.width / 2, low, 1, color);
        self.blit_glyph(&radio, cx - radio.width / 2, low + play.height + gap, color);
    }

    fn blit_turned(
        &mut self,
        glyph: &crate::icons::Glyph,
        x: i32,
        y: i32,
        turns: u8,
        color: u32,
    ) {
        let w = glyph.width;
        let h = glyph.height;
        for row in 0..h {
            for col in 0..w {
                let alpha = glyph.mask[(row * w + col) as usize];
                let (dx, dy) = match turns {
                    1 => (h - 1 - row, col),
                    2 => (w - 1 - col, h - 1 - row),
                    3 => (row, w - 1 - col),
                    _ => (col, row),
                };
                self.blend(x + dx, y + dy, color, alpha);
            }
        }
    }

    fn blit_glyph(&mut self, glyph: &crate::icons::Glyph, x: i32, y: i32, color: u32) {
        for row in 0..glyph.height {
            for col in 0..glyph.width {
                let alpha = glyph.mask[(row * glyph.width + col) as usize];
                self.blend(x + col, y + row, color, alpha);
            }
        }
    }

    fn paint_power(&mut self, power: PowerChoice<'_>) {
        let w = self.width as i32;
        let h = self.height as i32;
        self.fill(0, 0, w, h, rgba(0, 0, 0, 220));
        let labels = [power.restart, power.shutdown];
        let row_h = 32;
        let block = row_h * labels.len() as i32;
        let mut y = (h - block) / 2;
        for (index, label) in labels.iter().enumerate() {
            if index == power.cursor {
                self.fill(8, y + 2, w - 16, row_h - 4, rgba(255, 213, 79, 255));
            }
            let ink = if index == power.cursor {
                rgba(16, 32, 39, 255)
            } else {
                rgba(255, 255, 255, 255)
            };
            self.blit_mask(label, (w - label.width) / 2, y + (row_h - label.height) / 2, ink);
            y += row_h;
        }
    }

    fn paint_dock(
        &mut self,
        focus: Slot,
        left_label: Option<&AppIcon>,
        right_label: Option<&AppIcon>,
        menu_open: bool,
    ) {
        let w = self.width as i32;
        let h = self.height as i32;
        let focus = if menu_open { None } else { Some(focus) };
        self.button(Slot::Menu, left_label, focus, w, h, false);
        self.button(Slot::Contacts, right_label, focus, w, h, true);
    }

    fn paint_menu(&mut self, menu: &Menu) {
        let w = self.width as i32;
        let h = self.height as i32;
        let top = dock_top(h);
        self.clip_bottom = h;
        self.fill(0, 0, w, h, rgba(0, 0, 0, 220));
        self.clip_bottom = top;
        if menu.is_empty() {
            self.text("None", 8, 12, 2, rgba(255, 255, 255, 255));
            return;
        }
        let row_h = row_height();
        let scroll = menu.scroll();
        for (row, entry) in menu.entries().iter().enumerate() {
            let y = row as i32 * row_h - scroll;
            if y + row_h <= 0 {
                continue;
            }
            if y >= top {
                break;
            }
            let selected = menu.cursor() == Some(row);
            if selected {
                self.fill(2, y + 2, w - 4, row_h - 4, rgba(255, 213, 79, 255));
            }
            let ink = if selected {
                rgba(16, 32, 39, 255)
            } else {
                rgba(255, 255, 255, 255)
            };
            self.blit_mask(&entry.label, 8, y + 6, ink);
        }
    }

    fn blit_mask(&mut self, icon: &AppIcon, x: i32, y: i32, color: u32) {
        for row in 0..icon.height {
            for col in 0..icon.width {
                let alpha = icon.mask[(row * icon.width + col) as usize];
                self.blend(x + col, y + row, color, alpha);
            }
        }
    }

    fn blend(&mut self, x: i32, y: i32, color: u32, coverage: u8) {
        if coverage == 0 || x < 0 || y < 0 || x >= self.width as i32 || y >= self.clip_bottom {
            return;
        }
        let src = color.to_le_bytes();
        let cov = coverage as u32 * src[3] as u32 / 255;
        if cov == 0 {
            return;
        }
        let index = y as usize * self.stride + x as usize;
        let dst = self.pixels[index].to_le_bytes();
        let inv = 255 - cov;
        let mixed = [
            ((src[0] as u32 * cov + dst[0] as u32 * inv) / 255) as u8,
            ((src[1] as u32 * cov + dst[1] as u32 * inv) / 255) as u8,
            ((src[2] as u32 * cov + dst[2] as u32 * inv) / 255) as u8,
            255,
        ];
        self.pixels[index] = u32::from_le_bytes(mixed);
    }

    fn button(
        &mut self,
        slot: Slot,
        label: Option<&AppIcon>,
        focus: Option<Slot>,
        screen_w: i32,
        screen_h: i32,
        align_right: bool,
    ) {
        let Some(label) = label else {
            return;
        };
        let text_y = screen_h - label.height - 5;
        let text_x = if align_right {
            screen_w - label.width - 5
        } else {
            5
        };
        let _ = (focus, slot);
        self.blit_mask(label, text_x, text_y, rgba(255, 255, 255, 255));
    }

    fn text(&mut self, text: &str, x: i32, y: i32, scale: i32, color: u32) {
        let mut cursor = x;
        for ch in text.chars() {
            if let Some(glyph) = glyph(ch) {
                self.glyph(glyph, cursor, y, scale, color);
            }
            cursor += 6 * scale;
        }
    }

    fn glyph(&mut self, rows: &[u8], x: i32, y: i32, scale: i32, color: u32) {
        for (row, bits) in rows.iter().enumerate() {
            for col in 0..5 {
                if bits & (1 << (4 - col)) != 0 {
                    self.fill(
                        x + col * scale,
                        y + row as i32 * scale,
                        scale,
                        scale,
                        color,
                    );
                }
            }
        }
    }

    fn fill(&mut self, x: i32, y: i32, w: i32, h: i32, color: u32) {
        if w <= 0 || h <= 0 {
            return;
        }
        let x0 = x.max(0) as usize;
        let y0 = y.max(0) as usize;
        let x1 = (x + w).clamp(0, self.width as i32) as usize;
        let y1 = (y + h).clamp(0, self.clip_bottom.min(self.height as i32)) as usize;
        for row in y0..y1 {
            let start = row * self.stride + x0;
            let end = row * self.stride + x1;
            self.pixels[start..end].fill(color);
        }
    }
}

fn glyph(ch: char) -> Option<&'static [u8]> {
    Some(match ch {
        'M' => M,
        'u' => U,
        'o' | 'O' => O,
        'N' | 'n' => N,
        'e' => E,
        'C' | 'c' => C,
        't' => T,
        'a' => A,
        's' => S,
        ' ' => return None,
        _ => return None,
    })
}

fn text_width(text: &str, scale: i32) -> i32 {
    text.chars().count() as i32 * 6 * scale
}

fn rgba(r: u8, g: u8, b: u8, a: u8) -> u32 {
    u32::from_le_bytes([r, g, b, a])
}
