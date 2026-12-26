//! Stands between whisper.cpp and Vulkan, so that the program also starts on computers without it.
//!
//! whisper.cpp wants the Vulkan loader to be linked, and then the operating system refuses to start
//! the program if there is none. But it calls only two of its functions by name and asks the first
//! one for all others. Both are defined here and look for the real ones while running.

use std::ffi::{CStr, c_char, c_void};
use std::sync::OnceLock;

use libloading::Library;

type Function = unsafe extern "system" fn();
type GetProc = unsafe extern "system" fn(*mut c_void, *const c_char) -> Option<Function>;
type CopyBuffer = unsafe extern "system" fn(*mut c_void, u64, u64, u32, *const c_void);

struct Loader {
    get: GetProc,
    copy: CopyBuffer,
}

fn loader() -> Option<&'static Loader> {
    static LOADER: OnceLock<Option<Loader>> = OnceLock::new();
    let load = || {
        // SAFETY: the loader of the system, which may run code when it is loaded, as if it was linked.
        #[cfg(windows)]
        let library: Library = unsafe {
            use libloading::os::windows::{LOAD_LIBRARY_SEARCH_SYSTEM32, Library};
            Library::load_with_flags("vulkan-1.dll", LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?.into()
        };
        #[cfg(not(windows))]
        let library = unsafe { Library::new("libvulkan.so.1").ok()? };
        // It stays until the program ends.
        let library: &'static Library = Box::leak(Box::new(library));
        // SAFETY: the types are those of the Vulkan specification.
        unsafe {
            Some(Loader {
                get: *library.get::<GetProc>(b"vkGetInstanceProcAddr\0").ok()?,
                copy: *library.get::<CopyBuffer>(b"vkCmdCopyBuffer\0").ok()?,
            })
        }
    };
    LOADER.get_or_init(load).as_ref()
}

/// Says "Vulkan 1.0", which whisper.cpp takes as "no usable graphics card".
unsafe extern "system" fn too_old(version: *mut u32) -> i32 {
    // SAFETY: Vulkan demands a valid pointer here.
    unsafe { *version = 1 << 22 };
    0
}

#[unsafe(no_mangle)]
unsafe extern "system" fn vkGetInstanceProcAddr(instance: *mut c_void, name: *const c_char) -> Option<Function> {
    // SAFETY: passed on as it came. The name is a C string by contract, and `too_old` has the type
    // that belongs to the name.
    unsafe {
        let found = loader().and_then(|l| (l.get)(instance, name));
        if found.is_none() && CStr::from_ptr(name) == c"vkEnumerateInstanceVersion" {
            return Some(std::mem::transmute::<unsafe extern "system" fn(*mut u32) -> i32, Function>(too_old));
        }
        found
    }
}

#[unsafe(no_mangle)]
unsafe extern "system" fn vkCmdCopyBuffer(commands: *mut c_void, from: u64, to: u64, count: u32, regions: *const c_void) {
    if let Some(loader) = loader() {
        // SAFETY: passed on as it came.
        unsafe { (loader.copy)(commands, from, to, count, regions) }
    }
}

/// Has to be called from somewhere, or the linker may leave this file out and take the real loader.
pub fn keep() {
    std::hint::black_box((vkGetInstanceProcAddr as *const (), vkCmdCopyBuffer as *const ()));
}
