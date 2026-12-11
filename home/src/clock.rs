use android_activity::AndroidApp;
use jni::objects::{JObject, JString, JValue};

use crate::open::with_activity;

const DATE_PATTERN: &str = "EEE d MMM";
const TIME_PATTERN: &str = "HH:mm";

pub struct Shelf {
    pub date: String,
    pub time: String,
}

pub fn read(app: &AndroidApp) -> Shelf {
    with_activity(app, format_shelf).unwrap_or_else(blank)
}

fn blank() -> Shelf {
    Shelf {
        date: String::new(),
        time: String::new(),
    }
}

fn format_shelf(env: &mut jni::JNIEnv, _activity: &JObject) -> jni::errors::Result<Shelf> {
    let locale = env
        .call_static_method("java/util/Locale", "getDefault", "()Ljava/util/Locale;", &[])?
        .l()?;
    let now = env.new_object("java/util/Date", "()V", &[])?;
    let date = format_field(env, DATE_PATTERN, &locale, &now)?;
    let time = format_field(env, TIME_PATTERN, &locale, &now)?;
    Ok(Shelf { date, time })
}

fn format_field(
    env: &mut jni::JNIEnv,
    pattern: &str,
    locale: &JObject,
    now: &JObject,
) -> jni::errors::Result<String> {
    let pattern = env.new_string(pattern)?;
    let formatter = env.new_object(
        "java/text/SimpleDateFormat",
        "(Ljava/lang/String;Ljava/util/Locale;)V",
        &[
            JValue::Object(pattern.as_ref()),
            JValue::Object(locale),
        ],
    )?;
    let formatted = env
        .call_method(
            &formatter,
            "format",
            "(Ljava/util/Date;)Ljava/lang/String;",
            &[JValue::Object(now)],
        )?
        .l()?;
    let java = unsafe { JString::from_raw(formatted.into_raw()) };
    let text = env.get_string(&java)?.to_string_lossy().into_owned();
    let _ = java.into_raw();
    Ok(text)
}
