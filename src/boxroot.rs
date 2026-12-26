// SPDX-License-Identifier: MIT

use std::{marker::PhantomData, ops::Deref};

use ocaml_boxroot_sys::{
    boxroot_create, boxroot_delete, boxroot_error_string, boxroot_get_ref, boxroot_modify,
    BoxRoot as PrimitiveBoxRoot,
};

use crate::{memory::OCamlCell, mlvalues::is_long, OCaml, OCamlRef, OCamlRuntime, RawOCaml};

/// `BoxRoot<T>` is a container for a rooted [`OCaml`]`<T>` value.
pub struct BoxRoot<T: 'static> {
    slot: Slot,
    _marker: PhantomData<T>,
}

enum Slot {
    /// Immediate values are not pointers, so the GC doesn't have to know about them. Only the
    /// creation of a real root needs the domain lock.
    Immediate(RawOCaml),
    Rooted(PrimitiveBoxRoot),
}

impl Slot {
    fn new(raw: RawOCaml) -> Self {
        if is_long(raw) {
            return Self::Immediate(raw);
        }
        match unsafe { boxroot_create(raw) } {
            Some(boxroot) => Self::Rooted(boxroot),
            None => boxroot_fail(),
        }
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        if let Self::Rooted(boxroot) = self {
            unsafe { boxroot_delete(*boxroot) }
        }
    }
}

fn boxroot_fail() -> ! {
    let reason = unsafe { std::ffi::CStr::from_ptr(boxroot_error_string()) }.to_string_lossy();
    panic!("Failed to allocate boxroot, boxroot_error_string() -> {reason}");
}

impl<T> BoxRoot<T> {
    /// Creates a new root from an [`OCaml`]`<T>` value.
    ///
    /// # Panics
    ///
    /// Panics if the memory for the root can't be allocated.
    pub fn new(val: OCaml<T>) -> BoxRoot<T> {
        BoxRoot {
            slot: Slot::new(val.raw),
            _marker: PhantomData,
        }
    }

    /// Gets the value stored in this root as an [`OCaml`]`<T>`.
    pub fn get<'a>(&self, cr: &'a OCamlRuntime) -> OCaml<'a, T> {
        cr.get(self)
    }

    /// Roots the OCaml value `val`, returning an [`OCamlRef`]`<T>`.
    ///
    /// # Panics
    ///
    /// Panics in the same case as [`BoxRoot::new`].
    pub fn keep<'tmp>(&'tmp mut self, val: OCaml<T>) -> OCamlRef<'tmp, T> {
        match &mut self.slot {
            Slot::Rooted(boxroot) if !is_long(val.raw) => {
                if !unsafe { boxroot_modify(boxroot, val.raw) } {
                    boxroot_fail();
                }
            }
            slot => *slot = Slot::new(val.raw),
        }
        self
    }
}

impl<T> Deref for BoxRoot<T> {
    type Target = OCamlCell<T>;

    fn deref(&self) -> OCamlRef<'_, T> {
        let raw = match &self.slot {
            Slot::Immediate(raw) => raw,
            Slot::Rooted(boxroot) => boxroot_get_ref(*boxroot) as *const RawOCaml,
        };
        unsafe { OCamlCell::create_ref(raw) }
    }
}

#[cfg(test)]
mod boxroot_assertions {
    use super::*;
    use static_assertions::assert_not_impl_any;

    // Assert that BoxRoot<T> does not implement Send or Sync for some concrete T.
    // Using a simple type like () or i32 is sufficient.
    assert_not_impl_any!(BoxRoot<()>: Send, Sync);
    assert_not_impl_any!(BoxRoot<i32>: Send, Sync);
}
