mod clock;
mod dock;
mod icons;
mod menu;
mod open;
mod paint;
mod status;

use std::io::Read;
use std::os::fd::AsRawFd;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use android_activity::AndroidAppWaker;

use android_activity::input::InputEvent;
use android_activity::{AndroidApp, InputStatus, MainEvent, PollEvent};
use android_activity::input::{KeyAction, Keycode, MotionAction};

use crate::dock::{dock_top, Command, Dock};
use crate::menu::{raster, Menu};

static GO_HOME: AtomicBool = AtomicBool::new(false);
static LOCK_PLAIN: AtomicBool = AtomicBool::new(false);
static HOME_DISMISSED: AtomicBool = AtomicBool::new(false);
static WAKER: Mutex<Option<AndroidAppWaker>> = Mutex::new(None);
static RED_DOWN: Mutex<Option<Instant>> = Mutex::new(None);
static RED_UP: AtomicBool = AtomicBool::new(false);
static RED_EDGE: AtomicBool = AtomicBool::new(false);
static RED_GRABBED: AtomicBool = AtomicBool::new(false);

const POWER_KEY: u16 = 116;
const EVIOCGRAB: i32 = 0x40044590;

#[no_mangle]
pub extern "system" fn Java_dev_and_home_HomeActivity_onHome(
    _env: *mut jni::sys::JNIEnv,
    _class: jni::sys::jclass,
) {
    GO_HOME.store(true, Ordering::Relaxed);
    wake();
}

#[no_mangle]
pub extern "system" fn Java_dev_and_home_HomeActivity_onPlainHome(
    _env: *mut jni::sys::JNIEnv,
    _class: jni::sys::jclass,
) {
    LOCK_PLAIN.store(true, Ordering::Relaxed);
    wake();
}

#[no_mangle]
pub extern "system" fn Java_dev_and_home_HomeActivity_onRedKey(
    _env: *mut jni::sys::JNIEnv,
    _this: jni::sys::jobject,
    action: i32,
    event_ms: i64,
    down_ms: i64,
) {
    if RED_GRABBED.load(Ordering::Relaxed) {
        return;
    }
    if action == 0 && event_ms == down_ms {
        note_red_down();
    } else if action == 1 {
        note_red_up();
    }
}

#[no_mangle]
fn android_main(app: AndroidApp) {
    if let Ok(mut guard) = WAKER.lock() {
        *guard = Some(app.create_waker());
    }
    watch_power_key();
    open::show_wallpaper(&app);
    ask_permissions(&app);
    let mut dock = Dock::new();
    let mut menu: Option<Menu> = None;
    let mut drag: Option<Drag> = None;
    let mut power: Option<usize> = None;
    let mut endcall_long = false;
    let mut endcall_since: Option<Instant> = None;
    let mut wake_only = false;
    let restart_label = raster(&app, "Restart", 120, 20, 16.0);
    let shutdown_label = raster(&app, "Shut down", 140, 20, 16.0);
    let menu_label = raster(&app, "Menu", 72, 16, 18.0);
    let contacts_label = raster(&app, "Contacts", 96, 16, 18.0);
    let select_label = raster(&app, "Select", 80, 16, 18.0);
    let back_label = raster(&app, "Back", 64, 16, 18.0);
    let mut alive = true;
    let mut dirty = true;

    while alive {
        let red_held = RED_DOWN.lock().ok().and_then(|guard| *guard);
        let waiting_for_hold = (endcall_since.is_some() || red_held.is_some()) && power.is_none();
        let wait = if waiting_for_hold {
            Duration::from_millis(40)
        } else {
            Duration::from_secs(30)
        };
        app.poll_events(Some(wait), |event| match event {
            PollEvent::Main(main) => match main {
                MainEvent::Destroy => alive = false,
                MainEvent::LostFocus => endcall_since = None,
                MainEvent::InitWindow { .. }
                | MainEvent::RedrawNeeded { .. }
                | MainEvent::WindowResized { .. }
                | MainEvent::ContentRectChanged { .. }
                | MainEvent::GainedFocus => dirty = true,
                MainEvent::InputAvailable => {
                    if handle_input(
                        &app,
                        &mut dock,
                        &mut menu,
                        &mut drag,
                        &mut power,
                        &mut endcall_long,
                        &mut endcall_since,
                    ) {
                        dirty = true;
                    }
                }
                _ => {}
            },
            PollEvent::Timeout => {
                if !waiting_for_hold && menu.is_none() {
                    dirty = true;
                }
            }
            _ => {}
        });

        if RED_EDGE.swap(false, Ordering::Relaxed) && !open::screen_on(&app) {
            open::wake(&app);
            wake_only = true;
        }

        let released = RED_UP.swap(false, Ordering::Relaxed);
        if !released && !wake_only && power.is_none() {
            let since = endcall_since.or(red_held);
            if let Some(since) = since {
                if since.elapsed() >= Duration::from_millis(450) {
                    endcall_long = true;
                    menu = None;
                    power = Some(0);
                    dirty = true;
                }
            }
        }
        if released {
            if let Ok(mut guard) = RED_DOWN.lock() {
                *guard = None;
            }
            endcall_since = None;
            if wake_only {
                wake_only = false;
            } else if !endcall_long {
                menu = None;
                power = None;
                open::lock(&app);
            }
            endcall_long = false;
            dirty = true;
        }

        if LOCK_PLAIN.swap(false, Ordering::Relaxed) {
            let dismissed = HOME_DISMISSED.swap(false, Ordering::Relaxed);
            if !dismissed && menu.is_none() && power.is_none() {
                open::lock(&app);
            }
        }

        if GO_HOME.swap(false, Ordering::Relaxed) {
            menu = None;
            power = None;
            endcall_long = false;
            endcall_since = None;
            dirty = true;
        }

        if dirty {
            if let Some(window) = app.native_window() {
                let owned = home_chrome(&app, menu.is_none());
                let chrome = owned.as_ref().map(|owned| paint::Chrome {
                    signal: owned.status.signal_bars,
                    unread: owned.status.unread_sms,
                    sound: owned.status.sound,
                    battery: owned.status.battery,
                    charging: owned.status.charging,
                    network: owned.status.network,
                    service: owned.service.as_ref(),
                    date: owned.date.as_ref(),
                    time: owned.time.as_ref(),
                });
                paint::draw(
                    &window,
                    dock.focus(),
                    menu.as_ref(),
                    chrome.as_ref(),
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
                    match (power, restart_label.as_ref(), shutdown_label.as_ref()) {
                        (Some(cursor), Some(restart), Some(shutdown)) => {
                            Some(paint::PowerChoice {
                                cursor,
                                restart,
                                shutdown,
                            })
                        }
                        _ => None,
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
    power: &mut Option<usize>,
    endcall_long: &mut bool,
    endcall_since: &mut Option<Instant>,
) -> bool {
    let mut changed = false;
    let Ok(mut iter) = app.input_events_iter() else {
        return false;
    };
    loop {
        let more = iter.next(|event| match event {
            InputEvent::KeyEvent(key) => {
                match key.action() {
                    KeyAction::Down => {
                        if is_red(key.key_code()) && !RED_GRABBED.load(Ordering::Relaxed) {
                            if endcall_since.is_none() {
                                *endcall_since = Some(Instant::now());
                            }
                            note_red_down();
                        }
                        changed |= on_key_down(
                            app,
                            dock,
                            menu,
                            power,
                            endcall_long,
                            key.key_code(),
                            key.repeat_count() > 0,
                        );
                    }
                    KeyAction::Up if is_red(key.key_code()) && !RED_GRABBED.load(Ordering::Relaxed) => {
                        note_red_up();
                    }
                    KeyAction::Up if key.key_code() == Keycode::Home => {
                        *endcall_since = None;
                        if !*endcall_long {
                            *power = None;
                            *menu = None;
                            changed = true;
                        }
                        *endcall_long = false;
                    }
                    _ => {}
                }
                InputStatus::Handled
            }
            InputEvent::MotionEvent(motion) => {
                if power.is_some() {
                    if motion.action() == MotionAction::Up {
                        *power = None;
                        changed = true;
                    }
                    return InputStatus::Handled;
                }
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

fn on_key_down(
    app: &AndroidApp,
    dock: &mut Dock,
    menu: &mut Option<Menu>,
    power: &mut Option<usize>,
    endcall_long: &mut bool,
    code: Keycode,
    repeated: bool,
) -> bool {
    if code == Keycode::Home {
        HOME_DISMISSED.store(menu.is_some() || power.is_some(), Ordering::Relaxed);
        *power = None;
        *menu = None;
        return true;
    }
    if is_red(code) {
        if repeated && !*endcall_long {
            *endcall_long = true;
            *menu = None;
            *power = Some(0);
            return true;
        }
        return false;
    }
    if let Some(cursor) = power.as_mut() {
        if repeated && !matches!(code, Keycode::DpadUp | Keycode::DpadDown) {
            return false;
        }
        match code {
            Keycode::DpadUp => *cursor = 0,
            Keycode::DpadDown => *cursor = 1,
            Keycode::DpadCenter | Keycode::Enter | Keycode::NumpadEnter | Keycode::Call => {
                let choice = *cursor;
                *power = None;
                if choice == 0 {
                    open::reboot(app);
                } else {
                    open::shutdown(app);
                }
            }
            Keycode::Back | Keycode::SoftRight => *power = None,
            _ => return false,
        }
        return true;
    }
    if code == Keycode::Call && repeated {
        return false;
    }
    if menu.is_none() && !repeated {
        match code {
            Keycode::DpadUp => {
                open::recents(app);
                return true;
            }
            Keycode::DpadDown => {
                open::shortcut(app, "com.caf.fmradio", "com.caf.fmradio.FMRadio");
                return true;
            }
            Keycode::DpadLeft => {
                open::shortcut(
                    app,
                    "org.codeaurora.snapcam",
                    "com.android.camera.CameraActivity",
                );
                return true;
            }
            Keycode::DpadRight => {
                open::shortcut(app, "com.android.deskclock", "com.android.deskclock.DeskClock");
                return true;
            }
            _ => {}
        }
    }
    if let Some(number) = dial_key(code) {
        if !repeated {
            *menu = None;
            open::dial_number(app, number);
            return true;
        }
        return false;
    }
    if let Some(command) = dock.on_key(code, menu.is_some()) {
        if !repeated || command.repeats() {
            apply(app, dock, menu, command);
            return true;
        }
    }
    !repeated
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
        Command::CallLog => {
            *menu = None;
            open::call_log(app);
        }
    }
}

fn is_red(code: Keycode) -> bool {
    matches!(code, Keycode::Endcall | Keycode::Power)
}

fn dial_key(code: Keycode) -> Option<&'static str> {
    Some(match code {
        Keycode::Keycode0 => "0",
        Keycode::Keycode1 => "1",
        Keycode::Keycode2 => "2",
        Keycode::Keycode3 => "3",
        Keycode::Keycode4 => "4",
        Keycode::Keycode5 => "5",
        Keycode::Keycode6 => "6",
        Keycode::Keycode7 => "7",
        Keycode::Keycode8 => "8",
        Keycode::Keycode9 => "9",
        Keycode::Star => "*",
        Keycode::Pound => "#",
        _ => return None,
    })
}

fn note_red_down() {
    if let Ok(mut guard) = RED_DOWN.lock() {
        if guard.is_none() {
            *guard = Some(Instant::now());
            RED_EDGE.store(true, Ordering::Relaxed);
        }
    }
    wake();
}

fn note_red_up() {
    RED_UP.store(true, Ordering::Relaxed);
    wake();
}

fn wake() {
    if let Some(waker) = WAKER.lock().ok().and_then(|guard| guard.clone()) {
        waker.wake();
    }
}

fn watch_power_key() {
    std::thread::spawn(|| {
        let mut file = match std::fs::File::open("/dev/input/event0") {
            Ok(file) => file,
            Err(err) => {
                eprintln!("and_home: open power key: {err}");
                return;
            }
        };
        let grabbed = unsafe { ioctl(file.as_raw_fd(), EVIOCGRAB, 1) };
        if grabbed < 0 {
            eprintln!(
                "and_home: grab power key: {}",
                std::io::Error::last_os_error()
            );
            return;
        }
        RED_GRABBED.store(true, Ordering::Relaxed);
        eprintln!("and_home: power key grabbed");
        let mut buf = [0u8; 16];
        loop {
            if file.read_exact(&mut buf).is_err() {
                break;
            }
            let kind = u16::from_le_bytes([buf[8], buf[9]]);
            let code = u16::from_le_bytes([buf[10], buf[11]]);
            let value = i32::from_le_bytes([buf[12], buf[13], buf[14], buf[15]]);
            if kind == 1 && code == POWER_KEY {
                if value == 1 {
                    note_red_down();
                } else if value == 0 {
                    note_red_up();
                }
            }
        }
    });
}

unsafe extern "C" {
    fn ioctl(fd: i32, request: i32, arg: i32) -> i32;
}

fn dock_focus_contacts(dock: &mut Dock) {
    let _ = dock.on_key(android_activity::input::Keycode::DpadRight, false);
}

struct HomeChrome {
    status: status::Status,
    service: Option<menu::AppIcon>,
    date: Option<menu::AppIcon>,
    time: Option<menu::AppIcon>,
}

fn home_chrome(app: &AndroidApp, show: bool) -> Option<HomeChrome> {
    if !show {
        return None;
    }
    let status = status::read(app);
    let shelf = clock::read(app);
    Some(HomeChrome {
        service: label(app, &status.service, 16.0),
        date: label(app, &shelf.date, 14.0),
        time: label(app, &shelf.time, 22.0),
        status,
    })
}

fn label(app: &AndroidApp, text: &str, size: f32) -> Option<menu::AppIcon> {
    if text.is_empty() {
        None
    } else {
        raster(app, text, 1, 1, size)
    }
}

fn ask_permissions(app: &AndroidApp) {
    open::with_activity(app, |env, activity| {
        let names = [
            "android.permission.READ_PHONE_STATE",
            "android.permission.READ_SMS",
        ];
        let mut missing = Vec::new();
        for name in names {
            let java = env.new_string(name)?;
            let granted = env
                .call_method(
                    activity,
                    "checkSelfPermission",
                    "(Ljava/lang/String;)I",
                    &[jni::objects::JValue::Object(java.as_ref())],
                )?
                .i()?;
            if granted != 0 {
                missing.push(name);
            }
        }
        if missing.is_empty() {
            return Ok(());
        }
        let class = env.find_class("java/lang/String")?;
        let array = env.new_object_array(
            missing.len() as i32,
            &class,
            jni::objects::JObject::null(),
        )?;
        for (index, name) in missing.iter().enumerate() {
            let java = env.new_string(name)?;
            env.set_object_array_element(&array, index as i32, java)?;
        }
        env.call_method(
            activity,
            "requestPermissions",
            "([Ljava/lang/String;I)V",
            &[
                jni::objects::JValue::Object(&array),
                jni::objects::JValue::Int(1),
            ],
        )?;
        Ok(())
    });
}
