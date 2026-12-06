//! Memory, processor, free space and the device's name, for the device
//! screen, model choice and Your devices. sysinfo answers everywhere but
//! iOS, where it does not build: there the system is asked directly.

use std::path::Path;

/// Bytes of memory, 0 if unknown.
#[cfg(not(target_os = "ios"))]
pub fn total_memory() -> u64 {
    let mut sys = sysinfo::System::new();
    sys.refresh_memory();
    sys.total_memory()
}

/// The processor's name and how many cores it has.
#[cfg(not(target_os = "ios"))]
pub fn cpu() -> (String, u32) {
    let mut sys = sysinfo::System::new();
    sys.refresh_cpu_all();
    let brand = sys.cpus().first().map(|c| c.brand().trim().to_owned()).unwrap_or_default();
    (brand, sys.cpus().len() as u32)
}

/// Free space in GB on the disk that holds `path`.
#[cfg(not(target_os = "ios"))]
pub fn free_disk_gb(path: &Path) -> Option<f32> {
    let disks = sysinfo::Disks::new_with_refreshed_list();
    disks
        .list()
        .iter()
        .filter(|d| path.starts_with(d.mount_point()))
        .max_by_key(|d| d.mount_point().as_os_str().len())
        .map(|d| d.available_space() as f32 / 1_073_741_824.0)
}

/// The name people gave this device, if the system says.
#[cfg(not(any(target_os = "ios", target_os = "android")))]
pub fn host_name() -> Option<String> {
    sysinfo::System::host_name()
}

/// Android's host name is "localhost" on every phone: the maker and model
/// instead (what Build.MANUFACTURER and Build.MODEL read), e.g. "Google Pixel 8"
/// or "Samsung SM-S918B".
#[cfg(target_os = "android")]
pub fn host_name() -> Option<String> {
    fn prop(name: &std::ffi::CStr) -> String {
        let mut buf = [0u8; libc::PROP_VALUE_MAX as usize];
        // SAFETY: the value is NUL-ended and at most PROP_VALUE_MAX bytes long, which `buf` holds.
        let n = unsafe { libc::__system_property_get(name.as_ptr(), buf.as_mut_ptr().cast()) };
        let n = usize::try_from(n).unwrap_or(0).min(buf.len());
        String::from_utf8_lossy(&buf[..n]).trim_end_matches('\0').to_owned()
    }
    Some(android_name(&prop(c"ro.product.manufacturer"), &prop(c"ro.product.model")))
}

/// "Google Pixel 8" from "Google" and "Pixel 8"; "Samsung SM-S918B" from "samsung"
/// and "SM-S918B"; "Android phone" when the system says nothing.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub fn android_name(maker: &str, model: &str) -> String {
    let (maker, model) = (maker.trim(), model.trim());
    let mut maker_title: String = maker.chars().take(1).flat_map(char::to_uppercase).collect();
    maker_title.push_str(&maker.chars().skip(1).collect::<String>());
    let name = if model.is_empty() {
        maker_title
    } else if maker.is_empty() || model.to_lowercase().starts_with(&maker.to_lowercase()) {
        model.to_owned()
    } else {
        format!("{maker_title} {model}")
    };
    if name.is_empty() || name.eq_ignore_ascii_case("localhost") {
        "Android phone".into()
    } else {
        name.chars().take(60).collect()
    }
}

#[cfg(target_os = "ios")]
pub fn total_memory() -> u64 {
    let mut bytes: u64 = 0;
    let mut len = std::mem::size_of::<u64>();
    // SAFETY: hw.memsize is a 64-bit number; `len` says how much room there is.
    let ok = unsafe { libc::sysctlbyname(c"hw.memsize".as_ptr(), (&mut bytes as *mut u64).cast(), &mut len, std::ptr::null_mut(), 0) } == 0;
    if ok {
        bytes
    } else {
        0
    }
}

#[cfg(target_os = "ios")]
pub fn cpu() -> (String, u32) {
    let cores = std::thread::available_parallelism().map(|n| n.get() as u32).unwrap_or(0);
    (String::new(), cores)
}

#[cfg(target_os = "ios")]
pub fn free_disk_gb(path: &Path) -> Option<f32> {
    use std::os::unix::ffi::OsStrExt;
    let c = std::ffi::CString::new(path.as_os_str().as_bytes()).ok()?;
    // SAFETY: statvfs fills the zeroed struct for a valid, NUL-ended path.
    let mut st: libc::statvfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statvfs(c.as_ptr(), &mut st) } != 0 {
        return None;
    }
    Some(st.f_bavail as f32 * st.f_frsize as f32 / 1_073_741_824.0)
}

/// iOS keeps the name people gave their phone to itself (since iOS 16):
/// the model is the best there is.
#[cfg(target_os = "ios")]
pub fn host_name() -> Option<String> {
    let mut buf = [0u8; 256];
    let mut len = buf.len();
    // SAFETY: hw.machine is a NUL-ended string that fits `buf`.
    let ok = unsafe { libc::sysctlbyname(c"hw.machine".as_ptr(), buf.as_mut_ptr().cast(), &mut len, std::ptr::null_mut(), 0) } == 0;
    let machine = if ok { String::from_utf8_lossy(&buf[..len.saturating_sub(1)]).into_owned() } else { String::new() };
    Some(if machine.starts_with("iPad") { "iPad".into() } else { "iPhone".into() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn android_phones_are_named_by_maker_and_model() {
        assert_eq!(android_name("Google", "Pixel 8"), "Google Pixel 8");
        assert_eq!(android_name("samsung", "SM-S918B"), "Samsung SM-S918B");
        assert_eq!(android_name("OnePlus", "OnePlus 12"), "OnePlus 12", "no maker twice");
        assert_eq!(android_name("Xiaomi", ""), "Xiaomi");
        assert_eq!(android_name("", "Pixel 8"), "Pixel 8");
        assert_eq!(android_name("", ""), "Android phone");
        assert_eq!(android_name("", "localhost"), "Android phone");
    }
}
