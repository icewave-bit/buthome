use android_activity::AndroidApp;
use jni::objects::{JObject, JString, JValue};
use jni::JavaVM;

pub fn with_activity<T>(
    app: &AndroidApp,
    body: impl FnOnce(&mut jni::JNIEnv, &JObject) -> jni::errors::Result<T>,
) -> Option<T> {
    let vm = match unsafe { JavaVM::from_raw(app.vm_as_ptr().cast()) } {
        Ok(vm) => vm,
        Err(err) => {
            eprintln!("and_home: java vm: {err}");
            return None;
        }
    };
    let mut env = match vm.attach_current_thread() {
        Ok(env) => env,
        Err(err) => {
            eprintln!("and_home: attach jni: {err}");
            return None;
        }
    };
    let raw = app.activity_as_ptr() as jni::sys::jobject;
    let activity = unsafe { JObject::from_raw(raw) };
    let result = body(&mut env, &activity);
    if let Err(err) = &result {
        eprintln!("and_home: {err}");
        if env.exception_check().unwrap_or(false) {
            let _ = env.exception_clear();
        }
    }
    let _ = activity.into_raw();
    result.ok()
}

pub fn dial(app: &AndroidApp) {
    with_activity(app, start_dialer);
}

pub fn contacts(app: &AndroidApp) {
    with_activity(app, start_contacts);
}

fn start_dialer(env: &mut jni::JNIEnv, activity: &JObject) -> jni::errors::Result<()> {
    let action = env.new_string("android.intent.action.DIAL")?;
    let intent = intent_with_action(env, &action)?;
    launch(env, activity, &intent)
}

fn start_contacts(env: &mut jni::JNIEnv, activity: &JObject) -> jni::errors::Result<()> {
    let action = env.new_string("android.intent.action.MAIN")?;
    let intent = intent_with_action(env, &action)?;
    let category = env.new_string("android.intent.category.APP_CONTACTS")?;
    env.call_method(
        &intent,
        "addCategory",
        "(Ljava/lang/String;)Landroid/content/Intent;",
        &[JValue::Object(category.as_ref())],
    )?;
    launch(env, activity, &intent)
}

fn intent_with_action<'a>(
    env: &mut jni::JNIEnv<'a>,
    action: &JString<'_>,
) -> jni::errors::Result<JObject<'a>> {
    env.new_object(
        "android/content/Intent",
        "(Ljava/lang/String;)V",
        &[JValue::Object(action.as_ref())],
    )
}

fn launch(env: &mut jni::JNIEnv, activity: &JObject, intent: &JObject) -> jni::errors::Result<()> {
    env.call_method(
        activity,
        "startActivity",
        "(Landroid/content/Intent;)V",
        &[JValue::Object(intent)],
    )?;
    Ok(())
}

pub fn show_wallpaper(app: &AndroidApp) {
    app.set_window_flags(
        android_activity::WindowManagerFlags::SHOW_WALLPAPER
            | android_activity::WindowManagerFlags::FULLSCREEN,
        android_activity::WindowManagerFlags::FORCE_NOT_FULLSCREEN,
    );

    let vm = match unsafe { JavaVM::from_raw(app.vm_as_ptr().cast()) } {
        Ok(vm) => vm,
        Err(err) => {
            eprintln!("and_home: java vm: {err}");
            return;
        }
    };
    let mut env = match vm.attach_current_thread() {
        Ok(env) => env,
        Err(err) => {
            eprintln!("and_home: attach jni: {err}");
            return;
        }
    };
    let raw = app.activity_as_ptr() as jni::sys::jobject;
    let activity = unsafe { JObject::from_raw(raw) };
    if let Err(err) = set_translucent(&mut env, &activity) {
        eprintln!("and_home: translucent window: {err}");
        if env.exception_check().unwrap_or(false) {
            let _ = env.exception_clear();
        }
    }
    let _ = activity.into_raw();
}

fn set_translucent(env: &mut jni::JNIEnv, activity: &JObject) -> jni::errors::Result<()> {
    let format_class = env.find_class("android/graphics/PixelFormat")?;
    let translucent = env.get_static_field(format_class, "TRANSLUCENT", "I")?;
    let window = env
        .call_method(activity, "getWindow", "()Landroid/view/Window;", &[])?
        .l()?;
    env.call_method(&window, "setFormat", "(I)V", &[translucent.borrow()])?;
    let decor = env
        .call_method(&window, "getDecorView", "()Landroid/view/View;", &[])?
        .l()?;
    // Hide the status bar and keep it hidden on Android 8.1.
    let fullscreen = 4 | 1024 | 256 | 4096;
    env.call_method(
        decor,
        "setSystemUiVisibility",
        "(I)V",
        &[JValue::Int(fullscreen)],
    )?;
    Ok(())
}
