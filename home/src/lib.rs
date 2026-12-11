mod dock;
mod menu;
mod open;
mod paint;

use android_activity::input::InputEvent;
use android_activity::{AndroidApp, InputStatus, MainEvent, PollEvent};
use android_activity::input::{KeyAction, MotionAction};

use crate::dock::{dock_top, Command, Dock};
use crate::menu::{raster, Menu};

#[no_mangle]
fn android_main(app: AndroidApp) {
    open::show_wallpaper(&app);
    let mut dock = Dock::new();
    let mut menu: Option<Menu> = None;
    let mut drag: Option<Drag> = None;
    let menu_label = raster(&app, "Menu", 72, 16, 12.0);
    let contacts_label = raster(&app, "Contacts", 96, 16, 12.0);
    let select_label = raster(&app, "Select", 80, 16, 12.0);
    let back_label = raster(&app, "Back", 64, 16, 12.0);
    let mut alive = true;
    let mut dirty = true;

    while alive {
        app.poll_events(None, |event| match event {
            PollEvent::Main(main) => match main {
                MainEvent::Destroy => alive = false,
                MainEvent::InitWindow { .. }
                | MainEvent::RedrawNeeded { .. }
                | MainEvent::WindowResized { .. }
                | MainEvent::ContentRectChanged { .. }
                | MainEvent::GainedFocus => dirty = true,
                MainEvent::InputAvailable => {
                    if handle_input(&app, &mut dock, &mut menu, &mut drag) {
                        dirty = true;
                    }
                }
                _ => {}
            },
            PollEvent::Timeout => {}
            _ => {}
        });

        if dirty {
            if let Some(window) = app.native_window() {
                paint::draw(
                    &window,
                    dock.focus(),
                    menu.as_ref(),
                    if menu.is_some() {
                        select_label.as_ref()
                    } else {
                        menu_label.as_ref()
                    },
                    if menu.is_some() {
                        back_label.as_ref()
                    } else {
                        contacts_label.as_ref()
                    },
                );
            }
            dirty = false;
        }
    }
}

struct Drag {
    last_y: f32,
    total: f32,
}

fn handle_input(
    app: &AndroidApp,
    dock: &mut Dock,
    menu: &mut Option<Menu>,
    drag: &mut Option<Drag>,
) -> bool {
    let mut changed = false;
    let Ok(mut iter) = app.input_events_iter() else {
        return false;
    };
    loop {
        let more = iter.next(|event| match event {
            InputEvent::KeyEvent(key) => {
                if key.action() == KeyAction::Down {
                    let repeated = key.repeat_count() > 0;
                    if let Some(command) = dock.on_key(key.key_code(), menu.is_some()) {
                        if !repeated || command.repeats() {
                            apply(app, dock, menu, command);
                            changed = true;
                        }
                    } else if !repeated {
                        changed = true;
                    }
                }
                InputStatus::Handled
            }
            InputEvent::MotionEvent(motion) => {
                let pointer = motion.pointer_at_index(motion.pointer_index());
                let x = pointer.x();
                let y = pointer.y();
                match motion.action() {
                    MotionAction::Down => {
                        *drag = Some(Drag {
                            last_y: y,
                            total: 0.0,
                        });
                    }
                    MotionAction::Move => {
                        if let Some(open) = menu.as_mut() {
                            if let Some(drag) = drag.as_mut() {
                                let dy = (drag.last_y - y) as i32;
                                drag.total += dy as f32;
                                drag.last_y = y;
                                if let Some(window) = app.native_window() {
                                    open.scroll_by(dy, dock_top(window.height()));
                                    changed = true;
                                }
                            }
                        }
                    }
                    MotionAction::Up => {
                        let scrolled = drag.as_ref().is_some_and(|drag| drag.total.abs() >= 12.0);
                        *drag = None;
                        if !scrolled {
                            if let Some(window) = app.native_window() {
                                let width = window.width();
                                let height = window.height();
                                let ix = x as i32;
                                let iy = y as i32;
                                if iy < dock_top(height) {
                                    if let Some(open) = menu.as_mut() {
                                        if let Some(index) = open.row_index_at(iy, height) {
                                            open.launch_at(app, index);
                                            changed = true;
                                        }
                                    }
                                } else if let Some(command) =
                                    dock.on_tap(ix, iy, width, height, menu.is_some())
                                {
                                    apply(app, dock, menu, command);
                                    changed = true;
                                }
                            }
                        }
                    }
                    MotionAction::Cancel => *drag = None,
                    _ => {}
                }
                InputStatus::Handled
            }
            _ => InputStatus::Unhandled,
        });
        if !more {
            break;
        }
    }
    changed
}

fn apply(app: &AndroidApp, dock: &mut Dock, menu: &mut Option<Menu>, command: Command) {
    match command {
        Command::OpenMenu => {
            let width = app.native_window().map(|window| window.width() - 16).unwrap_or(224);
            if menu.is_some() {
                *menu = None;
            } else {
                *menu = Some(Menu::load(app, width));
            }
        }
        Command::CloseMenu => *menu = None,
        Command::MoveMenu(delta) => {
            if let Some(open) = menu.as_mut() {
                let view = app
                    .native_window()
                    .map(|window| dock_top(window.height()))
                    .unwrap_or(200);
                open.move_by(delta, view);
            }
        }
        Command::Launch => {
            if let Some(open) = menu.as_ref() {
                open.launch_selected(app);
            }
        }
        Command::OpenContacts => {
            *menu = None;
            dock_focus_contacts(dock);
            open::contacts(app);
        }
        Command::Dial => open::dial(app),
    }
}

fn dock_focus_contacts(dock: &mut Dock) {
    let _ = dock.on_key(android_activity::input::Keycode::DpadRight, false);
}
