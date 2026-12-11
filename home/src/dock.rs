use android_activity::input::Keycode;

/// Bottom bar. Left is the app menu, right is contacts.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Slot {
    Menu,
    Contacts,
}

pub struct Dock {
    focus: Slot,
}

#[derive(Clone, Copy)]
pub enum Command {
    OpenMenu,
    CloseMenu,
    MoveMenu(i32),
    Launch,
    OpenContacts,
    CallLog,
}

impl Command {
    pub fn repeats(self) -> bool {
        matches!(self, Command::MoveMenu(_))
    }
}

pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Dock {
    pub fn new() -> Self {
        Self { focus: Slot::Menu }
    }

    pub fn focus(&self) -> Slot {
        self.focus
    }

    pub fn on_key(&mut self, code: Keycode, menu_open: bool) -> Option<Command> {
        if menu_open {
            return match code {
                Keycode::DpadUp => Some(Command::MoveMenu(-1)),
                Keycode::DpadDown => Some(Command::MoveMenu(1)),
                Keycode::DpadCenter | Keycode::Enter | Keycode::NumpadEnter => {
                    Some(Command::Launch)
                }
                Keycode::Menu | Keycode::SoftLeft => Some(Command::Launch),
                Keycode::Back | Keycode::SoftRight => Some(Command::CloseMenu),
                _ => None,
            };
        }
        match code {
            Keycode::DpadLeft => {
                self.focus = Slot::Menu;
                None
            }
            Keycode::DpadRight => {
                self.focus = Slot::Contacts;
                None
            }
            Keycode::DpadCenter | Keycode::Enter | Keycode::NumpadEnter => Some(self.activate()),
            Keycode::Menu | Keycode::SoftLeft => Some(Command::OpenMenu),
            Keycode::Call => Some(Command::CallLog),
            Keycode::Back | Keycode::SoftRight => Some(Command::OpenContacts),
            _ => None,
        }
    }

    pub fn on_tap(
        &mut self,
        x: i32,
        y: i32,
        screen_w: i32,
        screen_h: i32,
        menu_open: bool,
    ) -> Option<Command> {
        let slot = slot_at(x, y, screen_w, screen_h)?;
        self.focus = slot;
        Some(match (menu_open, slot) {
            (true, Slot::Menu) => Command::Launch,
            (true, Slot::Contacts) => Command::CloseMenu,
            (false, Slot::Menu) => Command::OpenMenu,
            (false, Slot::Contacts) => Command::OpenContacts,
        })
    }

    fn activate(&self) -> Command {
        match self.focus {
            Slot::Menu => Command::OpenMenu,
            Slot::Contacts => Command::OpenContacts,
        }
    }
}

pub fn dock_top(screen_h: i32) -> i32 {
    screen_h - dock_height(screen_h)
}

pub fn button_rect(slot: Slot, screen_w: i32, screen_h: i32) -> Rect {
    let top = dock_top(screen_h);
    let height = dock_height(screen_h);
    let width = screen_w / 2;
    let x = match slot {
        Slot::Menu => 0,
        Slot::Contacts => screen_w - width,
    };
    Rect {
        x,
        y: top,
        w: width,
        h: height,
    }
}

fn dock_height(_screen_h: i32) -> i32 {
    34
}

fn slot_at(x: i32, y: i32, screen_w: i32, screen_h: i32) -> Option<Slot> {
    for slot in [Slot::Menu, Slot::Contacts] {
        let rect = button_rect(slot, screen_w, screen_h);
        if x >= rect.x && x < rect.x + rect.w && y >= rect.y && y < rect.y + rect.h {
            return Some(slot);
        }
    }
    None
}
