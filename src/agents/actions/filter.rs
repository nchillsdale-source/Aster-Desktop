//! Bubblewrap installs this additional filter just before executing Python.
//! Allow one process with ordinary file, memory, clock and signal operations.
//! In particular a test cannot create sockets, fork children, enter another
//! namespace or attach to another process. Unsupported kernels, libraries or
//! ABIs must fail closed. Other fixed checks never execute project code.

use super::commands;
use std::{
    ffi::{c_char, c_int, c_void, CString},
    fs::File,
    io::Seek,
    os::fd::AsRawFd,
    ptr,
};

const MISSING: &str = "Python tests require the system libseccomp.so.2 sandbox filter.";
const ERROR: &str = "Cannot build the Python sandbox filter. No test was run.";

// Use the native architecture's syscall numbers and libseccomp's built-in
// ABI guard. Several names are absent on newer architectures, where the
// equivalent operation uses the corresponding *at or *time64 variant.
const ALLOWED: &str = "
    execve exit exit_group wait4 waitid
    read write readv writev pread64 pwrite64 close close_range lseek
    open openat getdents getdents64 newfstatat stat fstat lstat statx
    access faccessat faccessat2 fcntl ioctl readlink readlinkat
    mkdir mkdirat rmdir unlink unlinkat rename renameat renameat2
    truncate ftruncate fsync fdatasync getcwd chdir fchdir umask
    brk mmap mremap mprotect madvise munmap
    arch_prctl set_tid_address set_robust_list rseq futex futex_time64
    rt_sigaction rt_sigprocmask rt_sigreturn sigaltstack
    getpid getppid gettid getuid geteuid getgid getegid getgroups
    getrandom uname sysinfo prlimit64 getrlimit getrusage times
    clock_gettime clock_gettime64 clock_nanosleep clock_nanosleep_time64
    gettimeofday time nanosleep sched_getaffinity sched_yield
    poll ppoll pselect6 select dup dup2 dup3
";

pub(super) fn python() -> Result<File, String> {
    use libloading::Library;
    type Init = unsafe extern "C" fn(u32) -> *mut c_void;
    type Resolve = unsafe extern "C" fn(*const c_char) -> c_int;
    type Add = unsafe extern "C" fn(*mut c_void, u32, c_int, u32, *const c_void) -> c_int;
    type Export = unsafe extern "C" fn(*const c_void, c_int) -> c_int;
    type Release = unsafe extern "C" fn(*mut c_void);
    let mut file = commands::anonymous().map_err(|_| ERROR)?;
    // SAFETY: the five signatures follow libseccomp's public C ABI. Keep
    // the library and output fd alive until the filter has been released.
    // No filter is installed in the desktop or its worker thread.
    unsafe {
        let lib = Library::new("libseccomp.so.2").map_err(|_| MISSING)?;
        let init = lib.get::<Init>(b"seccomp_init\0").map_err(|_| MISSING)?;
        let resolve = lib
            .get::<Resolve>(b"seccomp_syscall_resolve_name\0")
            .map_err(|_| MISSING)?;
        let add = lib
            .get::<Add>(b"seccomp_rule_add_array\0")
            .map_err(|_| MISSING)?;
        let export = lib
            .get::<Export>(b"seccomp_export_bpf\0")
            .map_err(|_| MISSING)?;
        let release = lib
            .get::<Release>(b"seccomp_release\0")
            .map_err(|_| MISSING)?;
        let ctx = init(libc::SECCOMP_RET_ERRNO | libc::EPERM as u32);
        if ctx.is_null() {
            return Err(ERROR.into());
        }
        let ok = ALLOWED.split_whitespace().all(|name| {
            let name = CString::new(name).unwrap();
            let number = resolve(name.as_ptr());
            number < 0 || add(ctx, libc::SECCOMP_RET_ALLOW, number, 0, ptr::null()) == 0
        }) && export(ctx, file.as_raw_fd()) == 0;
        release(ctx);
        if !ok {
            return Err(ERROR.into());
        }
    }
    file.rewind().map_err(|_| ERROR)?;
    Ok(file)
}
