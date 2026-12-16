//! Darwin uses native host counters. Remote hosts still use the Linux parser.
use super::*;
use std::{
    ffi::{CStr, c_int},
    mem::{MaybeUninit, size_of},
    sync::OnceLock,
};

pub fn disk(path: &str) -> Option<Usage> {
    let path = CString::new(path).ok()?;
    let mut out = MaybeUninit::uninit();
    // SAFETY: The kernel supplies a statfs with a NUL-terminated mount path.
    let stat = unsafe {
        if libc::statfs(path.as_ptr(), out.as_mut_ptr()) != 0 {
            return None;
        }
        out.assume_init()
    };
    if unsafe { CStr::from_ptr(stat.f_mntonname.as_ptr()) } != path.as_c_str() {
        return None;
    }
    Usage::from_free(stat.f_blocks, stat.f_bfree, stat.f_bsize.into()).filter(|v| v.total > 0)
}

// SAFETY: callers pair every fixed key with its matching Darwin POD type.
unsafe fn sysctl<T>(key: &CStr) -> Option<T> {
    let mut value = MaybeUninit::<T>::uninit();
    let mut len = size_of::<T>();
    unsafe {
        if libc::sysctlbyname(
            key.as_ptr(),
            value.as_mut_ptr().cast(),
            &mut len,
            std::ptr::null_mut(),
            0,
        ) != 0
            || len != size_of::<T>()
        {
            return None;
        }
        Some(value.assume_init())
    }
}

fn counters<const N: usize>(kind: c_int) -> io::Result<[u32; N]> {
    static PORT: OnceLock<libc::mach_port_t> = OnceLock::new();
    #[allow(deprecated)]
    let port = *PORT.get_or_init(|| unsafe { libc::mach_host_self() });
    let mut words = [0u32; N];
    let mut count = N as u32;
    // SAFETY: the size is expressed in native 32-bit Mach words.
    if unsafe { libc::host_statistics(port, kind, words.as_mut_ptr().cast(), &mut count) } != 0
        || count < 4
    {
        return Err(io::Error::other("no Mach counters"));
    }
    Ok(words)
}

pub fn local(host: &Host, timeout: Duration, stop: &AtomicBool) -> io::Result<Sample> {
    let [user, system, idle, nice] = counters::<4>(libc::HOST_CPU_LOAD_INFO)?.map(u64::from);
    let boot = unsafe { sysctl::<libc::timeval>(c"kern.boottime") }
        .ok_or_else(|| io::Error::other("boot time unavailable"))?;
    let uptime = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(io::Error::other)?
        .as_secs_f64()
        - boot.tv_sec as f64;
    let memory = counters::<{ size_of::<libc::vm_statistics>() / 4 }>(libc::HOST_VM_INFO)
        .ok()
        .and_then(|pages| {
            let total = unsafe { sysctl::<u64>(c"hw.memsize") }?;
            let unit = u64::try_from(unsafe { libc::sysconf(libc::_SC_PAGESIZE) }).ok()?;
            let free = (u64::from(pages[0]) + u64::from(pages[2])).checked_mul(unit)?;
            Usage::from_free(total, free, 1)
        });
    let swap = unsafe { sysctl::<libc::xsw_usage>(c"vm.swapusage") }.map(|v| Usage {
        total: v.xsu_total,
        used: v.xsu_used,
    });
    let mut load = 0.;
    let load = (unsafe { libc::getloadavg(&mut load, 1) } == 1).then_some(load);
    let disk = if host.metrics.contains(&Metric::Disk) {
        probe(&host.mount, timeout, stop)
    } else {
        None
    };
    Ok(from_darwin_counters(
        boot.tv_sec,
        uptime,
        [user, system, idle, nice],
        memory,
        swap,
        disk,
        load,
    ))
}

#[test]
fn samples_local_counters() {
    assert!(counters::<4>(libc::HOST_CPU_LOAD_INFO).is_ok());
    assert!(disk("/").is_some());
    assert!(unsafe { sysctl::<u64>(c"hw.memsize") }.unwrap() > 0);
}
