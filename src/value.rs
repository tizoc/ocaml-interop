// SPDX-License-Identifier: MIT

use crate::{
    boxroot::BoxRoot,
    error::OCamlFixnumConversionError,
    memory::{alloc_box, OCamlCell, PinnedDynBox},
    mlvalues::*,
    FromOCaml, OCamlRef, OCamlRuntime,
};
use core::borrow::Borrow;
use core::{marker::PhantomData, ops::Deref, slice, str};
use ocaml_sys::{
    caml_callback2_exn, caml_callback3_exn, caml_callbackN_exn, caml_callback_exn,
    caml_string_length, int_val, val_int,
};
use std::pin::Pin;

/// Representation of OCaml values.
pub struct OCaml<'a, T: 'a> {
    pub(crate) _marker: PhantomData<&'a T>,
    pub(crate) raw: RawOCaml,
}

impl<T> Clone for OCaml<'_, T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for OCaml<'_, T> {}

impl<T> Deref for OCaml<'_, T> {
    type Target = OCamlCell<T>;

    fn deref(&self) -> OCamlRef<'_, T> {
        self.as_ref()
    }
}

impl<'a, T> OCaml<'a, T> {
    #[doc(hidden)]
    pub unsafe fn new(_cr: &'a OCamlRuntime, x: RawOCaml) -> OCaml<'a, T> {
        OCaml {
            _marker: PhantomData,
            raw: x,
        }
    }

    /// The same value as another type, for types that OCaml represents in the same way.
    #[doc(hidden)]
    pub unsafe fn cast<U>(self) -> OCaml<'a, U> {
        OCaml {
            _marker: PhantomData,
            raw: self.raw,
        }
    }

    #[doc(hidden)]
    pub unsafe fn size(&self) -> UIntnat {
        wosize_val(self.raw)
    }

    #[doc(hidden)]
    pub unsafe fn field<F>(&self, i: UIntnat) -> OCaml<'a, F> {
        assert!(
            tag_val(self.raw) < tag::NO_SCAN,
            "unexpected OCaml value tag >= NO_SCAN"
        );
        assert!(
            i < self.size(),
            "trying to access a field bigger than the OCaml block value"
        );
        OCaml {
            _marker: PhantomData,
            raw: *(self.raw as *const RawOCaml).add(i),
        }
    }

    #[doc(hidden)]
    pub fn is_block(&self) -> bool {
        is_block(self.raw)
    }

    #[doc(hidden)]
    pub fn is_block_sized(&self, size: usize) -> bool {
        self.is_block() && unsafe { self.size() == size }
    }

    #[doc(hidden)]
    pub fn is_long(&self) -> bool {
        is_long(self.raw)
    }

    #[doc(hidden)]
    pub fn tag_value(&self) -> u8 {
        assert!(
            self.is_block(),
            "attempted to access the tag on an OCaml value that isn't a block"
        );
        unsafe { tag_val(self.raw) }
    }

    /// Obtains an [`OCamlRef`]`<T>` for this value.
    pub fn as_ref<'b>(&'b self) -> OCamlRef<'b, T>
    where
        'a: 'b,
    {
        let ptr = &self.raw as *const RawOCaml;
        unsafe { OCamlCell::create_ref(ptr) }
    }

    pub fn root(self) -> BoxRoot<T> {
        BoxRoot::new(self)
    }

    /// Gets the raw representation for this value reference (pointer or int).
    ///
    /// # Safety
    ///
    /// The resulting raw pointer will not be tracked, and may become invalid
    /// after any call into the OCaml runtime. Great care must be taken when
    /// working with these values.
    pub unsafe fn raw(&self) -> RawOCaml {
        self.raw
    }

    /// Converts this OCaml value into a Rust value.
    pub fn to_rust<RustT>(&self) -> RustT
    where
        RustT: FromOCaml<T>,
    {
        RustT::from_ocaml(*self)
    }

    /// Meant to match Data_custom_val from mlvalues.h
    ///
    /// **Experimental**
    ///
    /// # Safety
    ///
    /// Casts to an arbitrary pointer type, take care before
    /// dereferencing
    ///
    /// Similar to raw(), the resulting pointer can become invalid
    /// after any call into the OCaml runtime, for example allocating
    /// OCaml values or calling OCaml functions
    pub unsafe fn custom_ptr_val<U>(&self) -> *const U {
        ocaml_sys::field(self.raw, 1) as *const U
    }
}

impl<'a, T: Send + Sync + 'static> OCaml<'a, DynBox<T>> {
    /// Build an OCaml value wrapping a Rust value
    ///
    /// The returned value will be opaque to the OCaml side, though you
    /// can provide functions using it and expose them to OCaml.
    ///
    /// It will be dropped if it stops being referenced by the GC.
    ///
    /// The wrapped value must be [`Send`] and [`Sync`], because nothing prevents OCaml
    /// from sharing it between domains, and it can be dropped by any of them. For values
    /// that are modified, use a `Mutex` or a `RwLock` instead of a `RefCell`.
    ///
    /// **Experimental**
    pub fn box_value(cr: &'a mut OCamlRuntime, v: T) -> Self {
        alloc_box(cr, v)
    }
}

impl OCaml<'static, ()> {
    /// Returns a value that represent OCaml's unit value.
    pub fn unit() -> Self {
        OCaml {
            _marker: PhantomData,
            raw: UNIT,
        }
    }
}

// Be careful about not deriving anything on OCaml to
// uphold the Borrow contract on Eq/Ord/Hash
impl<A: 'static> Borrow<A> for OCaml<'_, DynBox<A>> {
    fn borrow(&self) -> &A {
        Pin::get_ref(Pin::as_ref(
            unsafe { self.custom_ptr_val::<PinnedDynBox>().as_ref() }
                .expect("Custom block contains null pointer"),
        ))
        .downcast_ref::<A>()
        .expect("DynBox of wrong type, cannot downcast")
    }
}

impl<T> OCaml<'static, Option<T>> {
    /// Returns a value that represent OCaml's None value.
    pub fn none() -> Self {
        OCaml {
            _marker: PhantomData,
            raw: NONE,
        }
    }
}

impl<'a> OCaml<'a, String> {
    /// Returns an `[u8]` reference to the internal bytes of this value.
    pub fn as_bytes(&self) -> &'a [u8] {
        let s = self.raw;
        unsafe {
            assert!(
                tag_val(s) == tag::STRING,
                "attempt to perform a string operation on an OCaml value that is not a string"
            );
            slice::from_raw_parts(string_val(s), caml_string_length(s))
        }
    }

    /// Returns a `str` reference to the internal bytes of this value.
    ///
    /// # Panics
    ///
    /// Panics if the bytes do not form a valid utf8 string. Use [`try_as_str`](Self::try_as_str)
    /// to handle that case.
    pub fn as_str(&self) -> &'a str {
        self.try_as_str().unwrap()
    }

    /// Returns a `str` reference to the internal bytes of this value, or an error if they do not
    /// form a valid utf8 string.
    pub fn try_as_str(&self) -> Result<&'a str, str::Utf8Error> {
        str::from_utf8(self.as_bytes())
    }

    /// Returns a `str` reference to the internal bytes of this value.
    ///
    /// # Safety
    ///
    /// No checks are performed to ensure that the returned value is a valid utf8 string.
    pub unsafe fn as_str_unchecked(&self) -> &'a str {
        str::from_utf8_unchecked(self.as_bytes())
    }
}

impl<'a> OCaml<'a, OCamlBytes> {
    /// Returns an `[u8]` reference to the internal bytes of this value.
    ///
    /// # Data races
    ///
    /// OCaml `bytes` are mutable. The code of the current domain can't run while the reference is in
    /// use, but nothing prevents another domain from changing the same `bytes` at the same time,
    /// and that is undefined behavior in Rust. If the program has more than one domain, the OCaml
    /// code must not share the value with the others until the function returns, or it must use
    /// a lock. Copying the value has the same problem, because the copy also has to read it.
    pub fn as_bytes(&self) -> &'a [u8] {
        let s = self.raw;
        unsafe {
            assert!(
                tag_val(s) == tag::STRING,
                "attempt to perform a string operation on an OCaml value that is not a string"
            );
            slice::from_raw_parts(string_val(s), caml_string_length(s))
        }
    }

    /// Returns a `str` reference to the internal bytes of this value.
    ///
    /// The contents must not change while the reference is in use, see
    /// [`as_bytes`](Self::as_bytes).
    ///
    /// # Panics
    ///
    /// Panics if the bytes do not form a valid utf8 string. Use [`try_as_str`](Self::try_as_str)
    /// to handle that case.
    pub fn as_str(&self) -> &'a str {
        self.try_as_str().unwrap()
    }

    /// Returns a `str` reference to the internal bytes of this value, or an error if they do not
    /// form a valid utf8 string.
    ///
    /// The contents must not change while the reference is in use, see
    /// [`as_bytes`](Self::as_bytes).
    pub fn try_as_str(&self) -> Result<&'a str, str::Utf8Error> {
        str::from_utf8(self.as_bytes())
    }

    /// Returns a `str` reference to the internal bytes of this value.
    ///
    /// # Safety
    ///
    /// No checks are performed to ensure that the returned value is a valid utf8 string.
    ///
    /// The contents must not change while the reference is in use, see
    /// [`as_bytes`](Self::as_bytes).
    pub unsafe fn as_str_unchecked(&self) -> &'a str {
        str::from_utf8_unchecked(self.as_bytes())
    }
}

impl OCaml<'_, OCamlInt> {
    /// Converts an OCaml int to an `i64`.
    pub fn to_i64(&self) -> i64 {
        unsafe { int_val(self.raw) as i64 }
    }

    /// Creates an OCaml int from an `i64` without checking that it fits in an OCaml fixnum.
    ///
    /// # Safety
    ///
    /// OCaml ints are represented as 63bits + 1bit tag, so when converting
    /// from an i64, a bit of precision is lost.
    pub unsafe fn of_i64_unchecked(n: i64) -> OCaml<'static, OCamlInt> {
        OCaml {
            _marker: PhantomData,
            raw: val_int(n as isize),
        }
    }

    /// Creates an OCaml int from an `i64`.
    ///
    /// The conversion fails if the `i64` value doesn't fit in an OCaml fixnum and
    /// an error is returned instead.
    pub fn of_i64(n: i64) -> Result<OCaml<'static, OCamlInt>, OCamlFixnumConversionError> {
        if n > MAX_FIXNUM as i64 {
            Err(OCamlFixnumConversionError::InputTooBig(n))
        } else if n < MIN_FIXNUM as i64 {
            Err(OCamlFixnumConversionError::InputTooSmall(n))
        } else {
            Ok(OCaml {
                _marker: PhantomData,
                raw: unsafe { val_int(n as isize) },
            })
        }
    }

    /// Creates an OCaml int from an i32.
    pub fn of_i32(n: i32) -> OCaml<'static, OCamlInt> {
        OCaml {
            _marker: PhantomData,
            raw: unsafe { val_int(n as isize) },
        }
    }
}

impl OCaml<'_, bool> {
    /// Converts an OCaml boolean into a Rust boolean.
    pub fn to_bool(&self) -> bool {
        unsafe { int_val(self.raw) != 0 }
    }

    /// Creates an OCaml boolean from a Rust boolean.
    pub fn of_bool(b: bool) -> OCaml<'static, bool> {
        OCaml {
            _marker: PhantomData,
            raw: if b { TRUE } else { FALSE },
        }
    }
}

impl<'a, A> OCaml<'a, Option<A>> {
    /// Returns true if this OCaml option value is an OCaml `None`.
    pub fn is_none(&self) -> bool {
        self.raw == NONE
    }

    /// Returns true if this OCaml option value is an OCaml `Some`.
    pub fn is_some(&self) -> bool {
        self.is_block()
    }

    /// Converts an OCaml `Option<T>` value into a Rust `Option<OCaml<T>>`.
    pub fn to_option(&self) -> Option<OCaml<'a, A>> {
        if self.is_none() {
            None
        } else {
            let value: OCaml<A> = unsafe { self.field(0) };
            Some(OCaml {
                _marker: PhantomData,
                raw: value.raw,
            })
        }
    }
}

impl<'a, A, Err> OCaml<'a, Result<A, Err>> {
    /// Returns true if this OCaml result value is an OCaml `Ok`.
    pub fn is_ok(&self) -> bool {
        self.tag_value() == tag::TAG_OK
    }

    /// Returns true if this OCaml result value is an OCaml `Error`.
    pub fn is_error(&self) -> bool {
        self.tag_value() == tag::TAG_ERROR
    }

    /// Converts an OCaml `Result<T, E>` value into a Rust `Result<OCaml<T>, OCaml<E>>`.
    pub fn to_result(&self) -> Result<OCaml<'a, A>, OCaml<'a, Err>> {
        if self.is_ok() {
            let value: OCaml<A> = unsafe { self.field(0) };
            Ok(OCaml {
                _marker: PhantomData,
                raw: value.raw,
            })
        } else if self.is_error() {
            let value: OCaml<Err> = unsafe { self.field(0) };
            Err(OCaml {
                _marker: PhantomData,
                raw: value.raw,
            })
        } else {
            panic!(
                "Unexpected tag value for OCaml<Result<...>>: {}",
                self.tag_value()
            )
        }
    }
}

impl<'a, A> OCaml<'a, OCamlList<A>> {
    /// Returns an OCaml nil (empty list) value.
    pub fn nil(_: &'a mut OCamlRuntime) -> Self {
        OCaml {
            _marker: PhantomData,
            raw: EMPTY_LIST,
        }
    }

    /// Returns true if the value is OCaml's nil (empty list).
    pub fn is_empty(&self) -> bool {
        self.raw == EMPTY_LIST
    }

    /// Returns the head of an OCaml list.
    pub fn hd(&self) -> Option<OCaml<'a, A>> {
        if self.is_empty() {
            None
        } else {
            Some(unsafe { self.field(0) })
        }
    }

    /// Returns the tail of an OCaml list.
    pub fn tl(&self) -> Option<OCaml<'a, OCamlList<A>>> {
        if self.is_empty() {
            None
        } else {
            Some(unsafe { self.field(1) })
        }
    }

    /// Returns a tuple of the head and tail of an OCaml list.
    pub fn uncons(&self) -> Option<(OCaml<'a, A>, Self)> {
        if self.is_empty() {
            None
        } else {
            Some(unsafe { (self.field(0), self.field(1)) })
        }
    }
}

// Tuples

macro_rules! impl_tuple {
    ($($n:tt: $accessor:ident -> $t:ident),+) => {
        impl<'a, $($t),+> OCaml<'a, ($($t),+)>
        {
            pub fn to_tuple(&self) -> ($(OCaml<'a, $t>),+) {
                ($(self.$accessor()),+)
            }

            $(
                pub fn $accessor(&self) -> OCaml<'a, $t> {
                    unsafe { self.field($n) }
                }
            )+
        }
    };
}

impl_tuple!(
    0: fst -> A,
    1: snd -> B);
impl_tuple!(
    0: fst -> A,
    1: snd -> B,
    2: tuple_3 -> C);
impl_tuple!(
    0: fst -> A,
    1: snd -> B,
    2: tuple_3 -> C,
    3: tuple_4 -> D);
impl_tuple!(
    0: fst -> A,
    1: snd -> B,
    2: tuple_3 -> C,
    3: tuple_4 -> D,
    4: tuple_5 -> E);
impl_tuple!(
    0: fst -> A,
    1: snd -> B,
    2: tuple_3 -> C,
    3: tuple_4 -> D,
    4: tuple_5 -> E,
    5: tuple_6 -> F);
impl_tuple!(
    0: fst -> A,
    1: snd -> B,
    2: tuple_3 -> C,
    3: tuple_4 -> D,
    4: tuple_5 -> E,
    5: tuple_6 -> F,
    6: tuple_7 -> G);
impl_tuple!(
    0: fst -> A,
    1: snd -> B,
    2: tuple_3 -> C,
    3: tuple_4 -> D,
    4: tuple_5 -> E,
    5: tuple_6 -> F,
    6: tuple_7 -> G,
    7: tuple_8 -> H);
impl_tuple!(
    0: fst -> A,
    1: snd -> B,
    2: tuple_3 -> C,
    3: tuple_4 -> D,
    4: tuple_5 -> E,
    5: tuple_6 -> F,
    6: tuple_7 -> G,
    7: tuple_8 -> H,
    8: tuple_9 -> I);
impl_tuple!(
    0: fst -> A,
    1: snd -> B,
    2: tuple_3 -> C,
    3: tuple_4 -> D,
    4: tuple_5 -> E,
    5: tuple_6 -> F,
    6: tuple_7 -> G,
    7: tuple_8 -> H,
    8: tuple_9 -> I,
    9: tuple_10 -> J);

impl<A: bigarray::BigarrayElt> OCaml<'_, bigarray::Array1<A>> {
    /// Returns the number of items in `self`
    pub fn len(&self) -> usize {
        let ba = unsafe { self.custom_ptr_val::<ocaml_sys::bigarray::Bigarray>() };
        unsafe { *((*ba).dim.as_ptr() as *const usize) }
    }

    /// Returns true when `self.len() == 0`
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Get underlying data as Rust slice
    ///
    /// # Data races
    ///
    /// Bigarrays are mutable, and they can share their data with others (`Bigarray.Array1.sub`) or
    /// with a file (`Unix.map_file`). The code of the current domain can't run while the slice is in
    /// use, but nothing prevents another domain, or a C library that releases the domain lock, from
    /// changing the data at the same time, and that is undefined behavior in Rust. If it is possible
    /// in your program, the OCaml code must not share the bigarray with the others until the function
    /// returns, or it must use a lock.
    ///
    /// # Panics
    ///
    /// Panics if the data is not aligned, which is only possible for bigarrays that are not
    /// allocated by OCaml, like the ones from `Unix.map_file` with an arbitrary position.
    pub fn as_slice(&self) -> &[A] {
        if self.is_empty() {
            // The pointer to the data can be null in this case
            return &[];
        }
        unsafe {
            let ba = self.custom_ptr_val::<ocaml_sys::bigarray::Bigarray>();
            let data = (*ba).data as *const A;
            assert!(data.is_aligned(), "the data of the bigarray is not aligned");
            slice::from_raw_parts(data, self.len())
        }
    }
}

impl<'a> OCaml<'a, OCamlException> {
    #[doc(hidden)]
    pub unsafe fn of_exception_result(
        cr: &'a OCamlRuntime,
        exception_result: RawOCaml,
    ) -> Option<OCaml<'a, OCamlException>> {
        if is_exception_result(exception_result) {
            Some(OCaml::new(cr, extract_exception(exception_result)))
        } else {
            None
        }
    }

    /// If the exception has a single argument of type string, extracts and
    /// returns it. Examples of such exceptions are `Failure of string`
    /// (raised via the `failwith` OCaml function, or the
    /// `caml_raise_with_string` C function) or `Invalid_argument of string`.
    pub fn message(&self) -> Option<String> {
        if self.is_block_sized(2) && self.tag_value() == tag::TAG_EXCEPTION {
            let exn_argument: OCaml<String> = unsafe { self.field(1) };
            if exn_argument.is_block() && exn_argument.tag_value() == tag::STRING {
                Some(exn_argument.to_rust())
            } else {
                None
            }
        } else {
            None
        }
    }
}

// Functions

/// An argument for an OCaml function that has a parameter of type `OCamlValue`.
///
/// It is implemented by all the types that can be converted with [`ToOCaml`](crate::ToOCaml),
/// and by the references to them. This includes [`BoxRoot`] and [`OCamlRef`], which are used
/// directly because their values are already rooted. The other values are converted and rooted.
pub trait OCamlParam<RustValue, OCamlValue: 'static> {
    /// Obtains a reference to the OCaml value, that can be used while the runtime allocates.
    ///
    /// If the value has to be rooted, `root` is where the new root is stored.
    fn to_rooted<'r>(
        &'r self,
        cr: &mut OCamlRuntime,
        root: &'r mut Option<BoxRoot<OCamlValue>>,
    ) -> OCamlRef<'r, OCamlValue>;
}

impl<RustValue, OCamlValue: 'static> OCamlParam<RustValue, OCamlValue> for RustValue
where
    RustValue: crate::ToOCaml<OCamlValue>,
{
    fn to_rooted<'r>(
        &'r self,
        cr: &mut OCamlRuntime,
        root: &'r mut Option<BoxRoot<OCamlValue>>,
    ) -> OCamlRef<'r, OCamlValue> {
        match self.as_rooted() {
            Some(ocaml_ref) => ocaml_ref,
            None => root.insert(self.to_boxroot(cr)),
        }
    }
}

impl<RustValue, OCamlValue: 'static> OCamlParam<RustValue, OCamlValue> for &RustValue
where
    RustValue: crate::ToOCaml<OCamlValue>,
{
    fn to_rooted<'r>(
        &'r self,
        cr: &mut OCamlRuntime,
        root: &'r mut Option<BoxRoot<OCamlValue>>,
    ) -> OCamlRef<'r, OCamlValue> {
        OCamlParam::<RustValue, OCamlValue>::to_rooted(*self, cr, root)
    }
}

macro_rules! try_call_impl {
    (
        $( { $method:ident, ($( ($argname:ident: $ot:ident $rt:ident) ),*) } ),*,
        NPARAMS:
        $( { $( ($argname2:ident: $ot2:ident $rt2:ident) ),* } ),*,
    ) => {
        $(
            #[allow(non_camel_case_types)]
            impl<'c, $($ot: 'static),+, RetT> BoxRoot<fn($($ot,)+) -> RetT> {
                /// Calls the OCaml closure, converting the arguments to OCaml if necessary
                pub fn try_call<$($argname),* $(,$rt)* >(
                    &self,
                    cr: &'c mut OCamlRuntime,
                    $($argname: $argname),+
                ) -> Result<OCaml<'c, RetT>, OCaml<'c, OCamlException>>
                where
                    $($argname: OCamlParam<$rt, $ot>),+
                {
                    $(
                        let mut root = None;
                        let $argname = $argname.to_rooted(cr, &mut root);
                    )*

                    let result = unsafe { $method(self.get_raw(), $($argname.get_raw()),+) };
                    match unsafe { OCaml::of_exception_result(cr, result) } {
                        Some(ex) => Err(ex),
                        None => Ok(unsafe { OCaml::new(cr, result) })
                    }
                }
            }
        )*
        $(
            #[allow(clippy::too_many_arguments)]
            #[allow(non_camel_case_types)]
            impl<'c, $($ot2: 'static,)* RetT> BoxRoot<fn($($ot2,)*) -> RetT> {
                /// Calls the OCaml closure, converting the arguments to OCaml if necessary
                pub fn try_call<$($argname2),* $(,$rt2)* >(
                    &self,
                    cr: &'c mut OCamlRuntime,
                    $($argname2: $argname2),*
                ) -> Result<OCaml<'c, RetT>, OCaml<'c, OCamlException>>
                where
                    $($argname2: OCamlParam<$rt2, $ot2>),*
                {
                    $(
                        let mut root = None;
                        let $argname2 = $argname2.to_rooted(cr, &mut root);
                    )*

                    let mut args = unsafe {
                        [$($argname2.get_raw()),*]
                    };

                    let result = unsafe { caml_callbackN_exn(self.get_raw(), args.len(), args.as_mut_ptr()) };
                    match unsafe { OCaml::of_exception_result(cr, result) } {
                        Some(ex) => Err(ex),
                        None => Ok(unsafe { OCaml::new(cr, result) })
                    }
                }
            }
        )*
    }
}

try_call_impl! {
    { caml_callback_exn, ((arg1: OCaml1 Rust1)) },
    { caml_callback2_exn, ((arg1: OCaml1 Rust1), (arg2: OCaml2 Rust2)) },
    { caml_callback3_exn, ((arg1: OCaml1 Rust1), (arg2: OCaml2 Rust2), (arg3: OCaml3 Rust3)) },
    NPARAMS:
    { (arg1: OCaml1 Rust1), (arg2: OCaml2 Rust2), (arg3: OCaml3 Rust3), (arg4: OCaml4 Rust4) },
    { (arg1: OCaml1 Rust1), (arg2: OCaml2 Rust2), (arg3: OCaml3 Rust3), (arg4: OCaml4 Rust4),
       (arg5: OCaml5 Rust5) },
    { (arg1: OCaml1 Rust1), (arg2: OCaml2 Rust2), (arg3: OCaml3 Rust3), (arg4: OCaml4 Rust4),
       (arg5: OCaml5 Rust5), (arg6: OCaml6 Rust6) },
    { (arg1: OCaml1 Rust1), (arg2: OCaml2 Rust2), (arg3: OCaml3 Rust3), (arg4: OCaml4 Rust4),
       (arg5: OCaml5 Rust5), (arg6: OCaml6 Rust6), (arg7: OCaml7 Rust7) },
}
