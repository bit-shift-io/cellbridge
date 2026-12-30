//! The JNI side of `Host`: static calls on `dev.cellbridge.CellBridgeBridge`.

use super::android::{Arg, Host};
use jni::objects::{GlobalRef, JString, JValue};
use jni::sys::{JNI_VERSION_1_6, jint};
use jni::{JNIEnv, JavaVM};
use std::ffi::c_void;
use std::sync::OnceLock;

static VM: OnceLock<JavaVM> = OnceLock::new();
static CLASS: OnceLock<GlobalRef> = OnceLock::new();

/// Fixed by the Kotlin package.
const BRIDGE: &str = "dev/cellbridge/CellBridgeBridge";

/// Runs when Java loads the library. This thread's class loader is the app's,
/// so `FindClass` works here and only here: keep the class for later threads.
#[unsafe(no_mangle)]
pub extern "system" fn JNI_OnLoad(vm: *mut jni::sys::JavaVM, _reserved: *mut c_void) -> jint {
    let Ok(vm) = (unsafe { JavaVM::from_raw(vm) }) else { return JNI_VERSION_1_6 };
    if let Ok(mut env) = vm.get_env()
        && let Ok(class) = env.find_class(BRIDGE)
        && let Ok(global) = env.new_global_ref(class)
    {
        let _ = CLASS.set(global);
    }
    let _ = VM.set(vm);
    JNI_VERSION_1_6
}

pub struct JniHost;

fn signature(args: &[Arg], returns: &str) -> String {
    let params: String = args.iter().map(|a| match a { Arg::Str(_) => "Ljava/lang/String;", Arg::Int(_) => "I" }).collect();
    format!("({params}){returns}")
}

/// The message of the pending Java exception, which is cleared.
fn take_exception(env: &mut JNIEnv) -> String {
    let message = env.exception_occurred().ok().and_then(|throwable| {
        let _ = env.exception_clear();
        let text = env.call_method(&throwable, "getMessage", "()Ljava/lang/String;", &[]).ok()?.l().ok()?;
        if text.is_null() { return None; }
        let text: String = env.get_string(&JString::from(text)).ok()?.into();
        Some(text)
    });
    let _ = env.exception_clear();
    message.unwrap_or_else(|| "Android could not do that".into())
}

fn with_env<T>(run: impl FnOnce(&mut JNIEnv, &GlobalRef) -> Result<T, String>) -> Result<T, String> {
    let vm = VM.get().ok_or("the JVM is not available")?;
    let class = CLASS.get().ok_or("the bridge class was not captured")?;
    let mut env = vm.attach_current_thread().map_err(|e| format!("attach failed: {e}"))?;
    run(&mut env, class)
}

fn invoke<'a>(env: &mut JNIEnv<'a>, class: &GlobalRef, method: &str, args: &[Arg], returns: &str) -> Result<jni::objects::JValueOwned<'a>, String> {
    let strings: Vec<Option<JString>> = args.iter().map(|a| match a {
        Arg::Str(s) => env.new_string(s).map(Some).map_err(|e| e.to_string()),
        Arg::Int(_) => Ok(None),
    }).collect::<Result<_, _>>()?;
    let values: Vec<JValue> = args.iter().zip(&strings).map(|(a, s)| match (a, s) {
        (Arg::Int(i), _) => JValue::Int(*i),
        (_, Some(s)) => JValue::Object(s),
        _ => JValue::Int(0),
    }).collect();
    match env.call_static_method(class, method, signature(args, returns), &values) {
        Ok(value) => Ok(value),
        Err(_) => Err(take_exception(env)),
    }
}

impl Host for JniHost {
    fn void(&self, method: &str, args: &[Arg]) -> Result<(), String> {
        with_env(|env, class| invoke(env, class, method, args, "V").map(|_| ()))
    }

    fn string(&self, method: &str, args: &[Arg]) -> Result<Option<String>, String> {
        with_env(|env, class| {
            let value = invoke(env, class, method, args, "Ljava/lang/String;")?;
            let object = value.l().map_err(|e| e.to_string())?;
            if object.is_null() { return Ok(None); }
            let text: String = env.get_string(&JString::from(object)).map_err(|e| e.to_string())?.into();
            Ok(Some(text))
        })
    }
}
