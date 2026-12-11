use android_activity::AndroidApp;
use jni::objects::{JObject, JString, JValue};
use jni::sys::jint;

use crate::dock::dock_top;
use crate::open::with_activity;

const ROW_H: i32 = 28;

pub struct AppIcon {
    pub mask: Vec<u8>,
    pub width: i32,
    pub height: i32,
}

pub struct AppEntry {
    name: String,
    package: String,
    class_name: String,
    pub label: AppIcon,
}

pub struct Menu {
    apps: Vec<AppEntry>,
    cursor: Option<usize>,
    scroll: i32,
}

impl Menu {
    pub fn load(app: &AndroidApp, text_width: i32) -> Self {
        let apps = with_activity(app, |env, activity| load_apps(env, activity, text_width))
            .unwrap_or_default();
        Self {
            apps,
            cursor: Some(0),
            scroll: 0,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.apps.is_empty()
    }

    pub fn cursor(&self) -> Option<usize> {
        self.cursor
    }

    pub fn scroll(&self) -> i32 {
        self.scroll
    }

    pub fn scroll_by(&mut self, dy: i32, view_h: i32) {
        self.cursor = None;
        let max = (self.apps.len() as i32 * ROW_H - view_h).max(0);
        self.scroll = (self.scroll + dy).clamp(0, max);
    }

    pub fn move_by(&mut self, delta: i32, view_h: i32) {
        let len = self.apps.len();
        if len == 0 {
            return;
        }
        let current = self.cursor.unwrap_or(0) as i32;
        let next = (current + delta).clamp(0, len as i32 - 1) as usize;
        self.cursor = Some(next);
        let row_top = next as i32 * ROW_H;
        let row_bottom = row_top + ROW_H;
        if row_top < self.scroll {
            self.scroll = row_top;
        } else if row_bottom > self.scroll + view_h {
            self.scroll = row_bottom - view_h;
        }
    }

    pub fn launch_selected(&self, app: &AndroidApp) {
        let index = self
            .cursor
            .unwrap_or((self.scroll / ROW_H).max(0) as usize);
        self.launch_at(app, index);
    }

    pub fn launch_at(&self, app: &AndroidApp, index: usize) {
        let Some(entry) = self.apps.get(index) else {
            return;
        };
        let package = entry.package.clone();
        let class_name = entry.class_name.clone();
        with_activity(app, |env, activity| {
            launch_component(env, activity, &package, &class_name)
        });
    }

    pub fn entries(&self) -> &[AppEntry] {
        &self.apps
    }

    pub fn row_index_at(&self, y: i32, screen_h: i32) -> Option<usize> {
        if y < 0 || y >= dock_top(screen_h) || self.apps.is_empty() {
            return None;
        }
        let index = ((self.scroll + y) / ROW_H) as usize;
        if index < self.apps.len() {
            Some(index)
        } else {
            None
        }
    }
}

pub fn row_height() -> i32 {
    ROW_H
}

pub fn raster(app: &AndroidApp, text: &str, width: i32, height: i32, text_size: f32) -> Option<AppIcon> {
    with_activity(app, |env, _activity| {
        raster_label(env, text, width, height, text_size)
    })
}

fn load_apps(
    env: &mut jni::JNIEnv,
    activity: &JObject,
    text_width: i32,
) -> jni::errors::Result<Vec<AppEntry>> {
    let main = env.new_string("android.intent.action.MAIN")?;
    let intent = env.new_object(
        "android/content/Intent",
        "(Ljava/lang/String;)V",
        &[JValue::Object(main.as_ref())],
    )?;
    let category = env.new_string("android.intent.category.LAUNCHER")?;
    env.call_method(
        &intent,
        "addCategory",
        "(Ljava/lang/String;)Landroid/content/Intent;",
        &[JValue::Object(category.as_ref())],
    )?;
    let pm = env
        .call_method(
            activity,
            "getPackageManager",
            "()Landroid/content/pm/PackageManager;",
            &[],
        )?
        .l()?;
    let list = env
        .call_method(
            &pm,
            "queryIntentActivities",
            "(Landroid/content/Intent;I)Ljava/util/List;",
            &[JValue::Object(&intent), JValue::Int(0)],
        )?
        .l()?;
    let size = env.call_method(&list, "size", "()I", &[])?.i()?;
    let mut apps = Vec::with_capacity(size as usize);
    for index in 0..size {
        if let Some(entry) = read_entry(env, &list, &pm, index, text_width)? {
            if entry.package != "dev.and.home" {
                apps.push(entry);
            }
        }
        if env.exception_check()? {
            env.exception_clear()?;
        }
    }
    apps.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    Ok(apps)
}

fn read_entry(
    env: &mut jni::JNIEnv,
    list: &JObject,
    pm: &JObject,
    index: jint,
    text_width: i32,
) -> jni::errors::Result<Option<AppEntry>> {
    let info = env
        .call_method(list, "get", "(I)Ljava/lang/Object;", &[JValue::Int(index)])?
        .l()?;
    let label_seq = env
        .call_method(
            &info,
            "loadLabel",
            "(Landroid/content/pm/PackageManager;)Ljava/lang/CharSequence;",
            &[JValue::Object(pm)],
        )?
        .l()?;
    let label = java_text(env, &label_seq)?;
    let activity_info = env
        .get_field(&info, "activityInfo", "Landroid/content/pm/ActivityInfo;")?
        .l()?;
    let package_obj = env
        .get_field(&activity_info, "packageName", "Ljava/lang/String;")?
        .l()?;
    let package = java_text(env, &package_obj)?;
    let class_obj = env
        .get_field(&activity_info, "name", "Ljava/lang/String;")?
        .l()?;
    let class_name = java_text(env, &class_obj)?;
    let icon = raster_label(env, &label, text_width.max(8), 16, 13.0)?;
    Ok(Some(AppEntry {
        name: label,
        package,
        class_name,
        label: icon,
    }))
}

fn java_text(env: &mut jni::JNIEnv, value: &JObject) -> jni::errors::Result<String> {
    let string = env
        .call_method(value, "toString", "()Ljava/lang/String;", &[])?
        .l()?;
    let java = unsafe { JString::from_raw(string.into_raw()) };
    let text = env.get_string(&java)?.to_string_lossy().into_owned();
    let _ = java.into_raw();
    Ok(text)
}

fn raster_label(
    env: &mut jni::JNIEnv,
    text: &str,
    _width: i32,
    _height: i32,
    text_size: f32,
) -> jni::errors::Result<AppIcon> {
    let paint = env.new_object("android/graphics/Paint", "(I)V", &[JValue::Int(193)])?;
    env.call_method(&paint, "setAntiAlias", "(Z)V", &[JValue::Bool(1)])?;
    env.call_method(&paint, "setSubpixelText", "(Z)V", &[JValue::Bool(1)])?;
    env.call_method(&paint, "setColor", "(I)V", &[JValue::Int(-1)])?;
    env.call_method(&paint, "setTextSize", "(F)V", &[JValue::Float(text_size)])?;
    let java_text = env.new_string(text)?;
    let text_len = env.call_method(&java_text, "length", "()I", &[])?.i()?;
    let bounds = env.new_object("android/graphics/Rect", "()V", &[])?;
    env.call_method(
        &paint,
        "getTextBounds",
        "(Ljava/lang/String;IILandroid/graphics/Rect;)V",
        &[
            JValue::Object(java_text.as_ref()),
            JValue::Int(0),
            JValue::Int(text_len),
            JValue::Object(&bounds),
        ],
    )?;
    let left = env.get_field(&bounds, "left", "I")?.i()?;
    let top = env.get_field(&bounds, "top", "I")?.i()?;
    let right = env.get_field(&bounds, "right", "I")?.i()?;
    let bottom = env.get_field(&bounds, "bottom", "I")?.i()?;
    let pad = 1;
    let width = (right - left + pad * 2).max(1);
    let height = (bottom - top + pad * 2).max(1);
    let config_class = env.find_class("android/graphics/Bitmap$Config")?;
    let argb = env.get_static_field(config_class, "ARGB_8888", "Landroid/graphics/Bitmap$Config;")?;
    let bitmap = env
        .call_static_method(
            "android/graphics/Bitmap",
            "createBitmap",
            "(IILandroid/graphics/Bitmap$Config;)Landroid/graphics/Bitmap;",
            &[JValue::Int(width), JValue::Int(height), argb.borrow()],
        )?
        .l()?;
    let canvas = env.new_object(
        "android/graphics/Canvas",
        "(Landroid/graphics/Bitmap;)V",
        &[JValue::Object(&bitmap)],
    )?;
    env.call_method(
        &canvas,
        "drawText",
        "(Ljava/lang/String;FFLandroid/graphics/Paint;)V",
        &[
            JValue::Object(java_text.as_ref()),
            JValue::Float((pad - left) as f32),
            JValue::Float((pad - top) as f32),
            JValue::Object(&paint),
        ],
    )?;
    let count = width * height;
    let pixels = env.new_int_array(count)?;
    env.call_method(
        &bitmap,
        "getPixels",
        "([IIIIIII)V",
        &[
            JValue::Object(pixels.as_ref()),
            JValue::Int(0),
            JValue::Int(width),
            JValue::Int(0),
            JValue::Int(0),
            JValue::Int(width),
            JValue::Int(height),
        ],
    )?;
    let mut argb_pixels = vec![0; count as usize];
    env.get_int_array_region(&pixels, 0, &mut argb_pixels)?;
    let mask = argb_pixels
        .into_iter()
        .map(|pixel| (pixel as u32 >> 24) as u8)
        .collect();
    Ok(AppIcon {
        mask,
        width,
        height,
    })
}

fn launch_component(
    env: &mut jni::JNIEnv,
    activity: &JObject,
    package: &str,
    class_name: &str,
) -> jni::errors::Result<()> {
    let action = env.new_string("android.intent.action.MAIN")?;
    let intent = env.new_object(
        "android/content/Intent",
        "(Ljava/lang/String;)V",
        &[JValue::Object(action.as_ref())],
    )?;
    let category = env.new_string("android.intent.category.LAUNCHER")?;
    env.call_method(
        &intent,
        "addCategory",
        "(Ljava/lang/String;)Landroid/content/Intent;",
        &[JValue::Object(category.as_ref())],
    )?;
    let pkg = env.new_string(package)?;
    let class_name = env.new_string(class_name)?;
    env.call_method(
        &intent,
        "setClassName",
        "(Ljava/lang/String;Ljava/lang/String;)Landroid/content/Intent;",
        &[
            JValue::Object(pkg.as_ref()),
            JValue::Object(class_name.as_ref()),
        ],
    )?;
    env.call_method(
        activity,
        "startActivity",
        "(Landroid/content/Intent;)V",
        &[JValue::Object(&intent)],
    )?;
    Ok(())
}
