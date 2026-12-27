// SPDX-License-Identifier: MIT

use ocaml_boxroot_sys::{boxroot_create, boxroot_delete, boxroot_teardown};
use std::{
    marker::PhantomData,
    ops::{Deref, DerefMut},
    sync::{
        atomic::{AtomicBool, AtomicU8, Ordering},
        Mutex, MutexGuard, PoisonError,
    },
};

use crate::{memory::OCamlRef, value::OCaml};

/// What is known about the state of the OCaml runtime: one of the `RUNTIME_*` constants.
static RUNTIME_STATE: AtomicU8 = AtomicU8::new(RUNTIME_UNKNOWN);

/// Not started by us, but it could be running already if the program is an OCaml one.
const RUNTIME_UNKNOWN: u8 = 0;
const RUNTIME_RUNNING: u8 = 1;
const RUNTIME_SHUT_DOWN: u8 = 2;

fn assert_runtime_is_running() {
    match RUNTIME_STATE.load(Ordering::Acquire) {
        RUNTIME_RUNNING => return,
        RUNTIME_SHUT_DOWN => panic!("the OCaml runtime was already shut down"),
        _ => (),
    }

    if !is_ocaml_code_loaded() {
        panic!("the OCaml runtime is not initialized, `OCamlRuntime::init` must be called first");
    }

    RUNTIME_STATE.store(RUNTIME_RUNNING, Ordering::Release);
}

/// Returns true if the runtime was started, by us or because the program is an OCaml one.
fn is_ocaml_code_loaded() -> bool {
    // The OCaml standard library registers this function (for the runtime to call it at
    // exit) before any code from the program runs.
    !unsafe { ocaml_sys::caml_named_value(c"Pervasives.do_at_exit".as_ptr()).is_null() }
}

/// Returns true if the current thread holds the lock of an OCaml domain.
fn is_domain_lock_held() -> bool {
    // The runtime doesn't have a portable way to ask for this, but creating a boxroot
    // checks it, and has no other reason to fail besides running out of memory.
    match unsafe { boxroot_create(ocaml_sys::UNIT) } {
        Some(boxroot) => {
            unsafe { boxroot_delete(boxroot) };
            true
        }
        None => false,
    }
}

/// RAII guard for the OCaml runtime.
///
/// It keeps the runtime alive, but doesn't give access to it, because the thread that
/// starts the runtime doesn't keep the domain lock. Use [`OCamlRuntime::with_domain_lock`]
/// for that.
pub struct OCamlRuntimeStartupGuard {
    _not_send_sync: PhantomData<*const ()>,
}

/// Per-thread handle to the OCaml runtime.
///
/// The first call to `OCamlRuntime::init()` on the “main” thread
/// will perform `caml_startup` and initialize the runtime. The
/// returned `OCamlRuntimeStartupGuard`, once dropped, will
/// perform the OCaml runtime shutdown and release resources.
///
/// In normal use you don’t pass this handle around yourself—invoke
/// `OCamlRuntime::with_domain_lock(...)` (or use the provided FFI
/// export macros) to enter the OCaml domain and get a `&mut` to it.
pub struct OCamlRuntime {
    _not_send_sync: PhantomData<*const ()>,
}

impl OCamlRuntime {
    /// Initialize the OCaml runtime exactly once.
    ///
    /// Returns a `OCamlRuntimeStartupGuard` that will perform the
    /// OCaml runtime shutdown and release resources once dropped.
    ///
    /// Returns `Err(String)` if called more than once, or if the runtime was already started
    /// because the program is an OCaml one that uses a Rust library.
    // The bytecode runtime of OCaml doesn't have `caml_startup`, so the libraries for OCaml programs
    // can't have a reference to it, or they can't be linked in `dune utop`. Being `inline`, this
    // function is only compiled in the programs that call it.
    #[inline]
    pub fn init() -> Result<OCamlRuntimeStartupGuard, String> {
        static INIT_CALLED: AtomicBool = AtomicBool::new(false);

        if INIT_CALLED
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return Err("OCaml runtime already initialized".to_string());
        }
        if is_ocaml_code_loaded() {
            return Err("the OCaml runtime was already started by an OCaml program".to_string());
        }
        unsafe {
            let arg0 = c"ocaml".as_ptr() as *const ocaml_sys::Char;
            let args = [arg0, core::ptr::null()];
            ocaml_sys::caml_startup(args.as_ptr());
            ocaml_boxroot_sys::boxroot_setup();
            ocaml_sys::caml_enter_blocking_section();
        }
        RUNTIME_STATE.store(RUNTIME_RUNNING, Ordering::Release);

        Ok(OCamlRuntimeStartupGuard {
            _not_send_sync: PhantomData,
        })
    }

    /// Release the OCaml runtime lock, call `f`, and re-acquire the OCaml runtime lock.
    pub fn releasing_runtime<T, F>(&mut self, f: F) -> T
    where
        F: FnOnce() -> T,
    {
        OCamlBlockingSection::new().perform(f)
    }

    /// Returns the OCaml value to which this GC-tracked reference points.
    pub fn get<'tmp, T>(&'tmp self, reference: OCamlRef<T>) -> OCaml<'tmp, T> {
        OCaml {
            _marker: PhantomData,
            raw: unsafe { reference.get_raw() },
        }
    }

    /// Run f with the OCaml lock held (enter / leave automatically).
    ///
    /// This is a blocking call that will wait until the OCaml runtime is available.
    ///
    /// # Panics
    ///
    /// Panics if the OCaml runtime is not running, or if the current thread already holds the
    /// lock. The latter is the case inside of another call to this function, and inside of the
    /// functions exported to OCaml. Use the [`OCamlRuntime`] handle that is available there, or
    /// release the lock with [`releasing_runtime`](Self::releasing_runtime) before.
    pub fn with_domain_lock<F, T>(f: F) -> T
    where
        F: FnOnce(&mut Self) -> T,
    {
        let mut lock = OCamlDomainLock::new();
        f(&mut lock)
    }
}

impl Drop for OCamlRuntimeStartupGuard {
    fn drop(&mut self) {
        // Waits for the threads that are being unregistered at this moment
        *can_unregister_threads() = false;
        unsafe {
            ocaml_sys::caml_leave_blocking_section();
            ocaml_sys::caml_shutdown();
            // `boxroot_teardown` is not called, because any `BoxRoot` that is dropped later
            // would access memory that was released by it. It doesn't make a difference in
            // practice, because the runtime can't be started again.
        }
        RUNTIME_STATE.store(RUNTIME_SHUT_DOWN, Ordering::Release);
    }
}

struct OCamlBlockingSection;

impl OCamlBlockingSection {
    fn new() -> Self {
        Self
    }

    fn perform<T, F>(self, f: F) -> T
    where
        F: FnOnce() -> T,
    {
        unsafe { ocaml_sys::caml_enter_blocking_section() };
        f()
    }
}

impl Drop for OCamlBlockingSection {
    fn drop(&mut self) {
        unsafe { ocaml_sys::caml_leave_blocking_section() };
    }
}

/// In OCaml 5 each **domain** has its own minor-heap and GC state.  Entering
/// OCaml from C requires the thread to *leave* the “blocking section”, thereby
/// resuming normal allocation/GC activity for **this domain**.  This guard
/// performs that transition in `new()` and restores the blocking section in
/// `Drop`.
///
/// While the guard is alive the current OS thread is the **only** thread that
/// can run OCaml code *inside this domain*.  That exclusivity makes it sound
/// to hand out **one** mutable reference to an [`OCamlRuntime`] handle, that is
/// owned by the guard and can't outlive it.
///
/// # Safety invariant
///
/// *Each* live `OCamlDomainLock` owns the “entered” state of the current
/// domain.  Creating a second guard simultaneously (nesting) would yield two
/// handles that can be used at the same time, and would also violate the
/// enter/leave protocol required by the OCaml C API.  Likewise, leaking a guard
/// with `mem::forget` keeps the domain permanently *entered*.
///
/// Consequently this type is **!Send + !Sync** (like the handle that it contains)
/// and must remain on the thread where it was constructed.
struct OCamlDomainLock {
    runtime: OCamlRuntime,
}

impl OCamlDomainLock {
    #[inline(always)]
    fn new() -> Self {
        assert_runtime_is_running();
        // Besides leaving two handles to the runtime in use, trying to acquire the lock
        // again would block forever.
        if is_domain_lock_held() {
            panic!("the current thread already holds the OCaml domain lock");
        }
        OCamlThreadRegistrationGuard::ensure();
        unsafe {
            ocaml_sys::caml_leave_blocking_section();
        };
        Self {
            runtime: unsafe { internal::local_runtime_handle() },
        }
    }
}

impl Drop for OCamlDomainLock {
    fn drop(&mut self) {
        unsafe {
            ocaml_sys::caml_enter_blocking_section();
        };
    }
}

impl Deref for OCamlDomainLock {
    type Target = OCamlRuntime;

    fn deref(&self) -> &OCamlRuntime {
        &self.runtime
    }
}

impl DerefMut for OCamlDomainLock {
    fn deref_mut(&mut self) -> &mut OCamlRuntime {
        &mut self.runtime
    }
}

// Thread registration handling

extern "C" {
    pub fn caml_c_thread_register() -> isize;
    pub fn caml_c_thread_unregister() -> isize;
}

/// RAII guard for per-thread OCaml runtime registration.
///
/// This struct is instantiated once per thread (via the `thread_local!`
/// `OCAML_THREAD`) to ensure that the OCaml runtime is registered
/// before any FFI calls into OCaml. The `registered` field is set to `true`
/// **only** if the initial call to `caml_c_thread_register()` returns `1`
/// (indicating success). When the thread exits, the guard’s `Drop`
/// implementation will call `caml_c_thread_unregister()` exactly once
/// if and only if `registered` is `true` and the runtime was not shut down.
struct OCamlThreadRegistrationGuard {
    registered: bool,
}

thread_local! {
    static OCAML_THREAD_REGISTRATION_GUARD: OCamlThreadRegistrationGuard = {
        let ok = unsafe { caml_c_thread_register() } == 1;
        OCamlThreadRegistrationGuard { registered: ok }
    };
}

/// Unregistering a thread needs the domain lock, that is never available again after the shutdown,
/// so the threads that exit later must not try it. The mutex is locked for as long as it takes,
/// for the shutdown to not start in the middle.
fn can_unregister_threads() -> MutexGuard<'static, bool> {
    static CAN_UNREGISTER_THREADS: Mutex<bool> = Mutex::new(true);

    CAN_UNREGISTER_THREADS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}

impl OCamlThreadRegistrationGuard {
    /// **Call this at the start of any function that may touch the OCaml runtime.**
    ///
    /// After the first invocation in the thread it’s just a cheap TLS lookup.
    #[inline(always)]
    pub fn ensure() {
        OCAML_THREAD_REGISTRATION_GUARD.with(|_| {});
    }
}

impl Drop for OCamlThreadRegistrationGuard {
    fn drop(&mut self) {
        if self.registered {
            let can_unregister = can_unregister_threads();
            if *can_unregister {
                unsafe { caml_c_thread_unregister() };
            }
        }
    }
}

// For initializing from an OCaml-driven program

#[no_mangle]
extern "C" fn ocaml_interop_setup(_unit: crate::RawOCaml) -> crate::RawOCaml {
    ocaml_sys::UNIT
}

#[no_mangle]
extern "C" fn ocaml_interop_teardown(_unit: crate::RawOCaml) -> crate::RawOCaml {
    unsafe { boxroot_teardown() };
    ocaml_sys::UNIT
}

#[doc(hidden)]
pub mod internal {
    use super::OCamlRuntime;
    use std::marker::PhantomData;

    /// Creates a handle to the runtime.
    ///
    /// It is returned by value for the caller to own it, so that references to it (and the
    /// OCaml values that are bound to them) can't outlive the function called by OCaml, or the
    /// guard of the domain lock.
    ///
    /// # Safety
    ///
    /// The current thread must hold the domain lock for as long as the handle exists, and
    /// there must not be any other handle in use.
    #[inline(always)]
    pub unsafe fn local_runtime_handle() -> OCamlRuntime {
        OCamlRuntime {
            _not_send_sync: PhantomData,
        }
    }
}
