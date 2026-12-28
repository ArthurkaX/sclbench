//! `Simatic.Simatic` through `IDispatch`, late bound by member name as the C helpers called it
//! (`helper/s7com.h`): no type library, no generated bindings. Only property reads and method
//! calls; no property is ever put (UnattendedServerMode is one).

use std::ffi::c_void;
use std::fmt;
use std::ptr::{NonNull, null_mut};
use windows_sys::Win32::Foundation::{
    DISP_E_EXCEPTION, E_FAIL, SysAllocString, SysFreeString, SysStringLen,
};
use windows_sys::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, CLSCTX_LOCAL_SERVER, CLSIDFromProgID, CoCreateInstance, DISPATCH_FLAGS,
    DISPATCH_METHOD, DISPATCH_PROPERTYGET, DISPPARAMS, EXCEPINFO,
};
use windows_sys::Win32::System::Ole::DISPID_NEWENUM;
use windows_sys::Win32::System::Variant::{
    VARENUM, VARIANT, VT_BOOL, VT_BSTR, VT_BYREF, VT_DATE, VT_DISPATCH, VT_EMPTY, VT_I4,
    VT_UNKNOWN, VariantChangeType, VariantClear,
};
use windows_sys::core::{BSTR, GUID, HRESULT, PCWSTR};

const IID_NULL: GUID = GUID::from_u128(0);
const IID_IDISPATCH: GUID = GUID::from_u128(0x00020400_0000_0000_c000_000000000046);
const IID_IENUMVARIANT: GUID = GUID::from_u128(0x00020404_0000_0000_c000_000000000046);
const LOCALE_USER_DEFAULT: u32 = 0x400;

#[repr(C)]
struct UnknownVtbl {
    query_interface:
        unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> HRESULT,
    add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
}

#[repr(C)]
struct DispatchVtbl {
    base: UnknownVtbl,
    _get_type_info_count: usize,
    _get_type_info: usize,
    get_ids_of_names: unsafe extern "system" fn(
        *mut c_void,
        *const GUID,
        *const PCWSTR,
        u32,
        u32,
        *mut i32,
    ) -> HRESULT,
    invoke: unsafe extern "system" fn(
        *mut c_void,
        i32,
        *const GUID,
        u32,
        DISPATCH_FLAGS,
        *mut DISPPARAMS,
        *mut VARIANT,
        *mut EXCEPINFO,
        *mut u32,
    ) -> HRESULT,
}

#[repr(C)]
struct EnumVariantVtbl {
    base: UnknownVtbl,
    next: unsafe extern "system" fn(*mut c_void, u32, *mut VARIANT, *mut u32) -> HRESULT,
    _skip: usize,
    _reset: usize,
    _clone: usize,
}

/// The vtable of a COM object; every COM object starts with a pointer to it.
///
/// # Safety
/// `this` is a live COM object whose vtable starts like `T`.
unsafe fn vtbl<'a, T>(this: *mut c_void) -> &'a T {
    unsafe { &**(this as *const *const T) }
}

/// Why a COM call failed, in the words the C helpers used (`GenerateSource failed: 0x80004005
/// (E_FAIL)`), one line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComError(pub String);

impl fmt::Display for ComError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl From<ComError> for String {
    fn from(e: ComError) -> String {
        e.0
    }
}

/// A UTF-16 string ended by a zero, for the Windows API.
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

/// A zero-ended UTF-16 buffer as text.
pub fn from_wide(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

pub(super) fn bstr_text(b: BSTR) -> String {
    if b.is_null() {
        return String::new();
    }
    // SAFETY: a BSTR's length prefix gives its units
    let units = unsafe { std::slice::from_raw_parts(b, SysStringLen(b) as usize) };
    String::from_utf16_lossy(units)
}

/// A VARIANT owned here: cleared (its string freed, its object released) when dropped.
#[repr(transparent)]
pub struct Variant(VARIANT);

impl Drop for Variant {
    fn drop(&mut self) {
        // SAFETY: the VARIANT is initialised (zeroed is VT_EMPTY) and owned
        unsafe { VariantClear(&mut self.0) };
    }
}

impl Variant {
    pub fn empty() -> Variant {
        Variant(VARIANT::default())
    }

    fn with(vt: VARENUM, set: impl FnOnce(&mut VARIANT)) -> Variant {
        let mut v = VARIANT::default();
        // the tag first; `set` writes the member it names (a union write needs no unsafe)
        v.Anonymous.Anonymous.vt = vt;
        set(&mut v);
        Variant(v)
    }

    pub fn text(s: &str) -> Variant {
        let w = wide(s);
        // SAFETY: `w` is zero-ended; the BSTR is owned by the VARIANT and freed by VariantClear
        let b = unsafe { SysAllocString(w.as_ptr()) };
        Variant::with(VT_BSTR, |v| v.Anonymous.Anonymous.Anonymous.bstrVal = b)
    }

    pub fn int(n: i32) -> Variant {
        Variant::with(VT_I4, |v| v.Anonymous.Anonymous.Anonymous.lVal = n)
    }

    /// A `long*` argument: the server writes an int through the pointer while the call runs.
    /// `VT_BYREF | VT_I4` is what an IDispatch method with an `[in,out] long` takes.
    fn byref_i32(p: *mut i32) -> Variant {
        Variant::with(VT_I4 | VT_BYREF, |v| {
            v.Anonymous.Anonymous.Anonymous.plVal = p
        })
    }

    /// An object argument: the VARIANT holds a reference of its own.
    pub fn object(d: &Disp) -> Variant {
        let p = d.clone().into_raw();
        Variant::with(VT_DISPATCH, |v| {
            v.Anonymous.Anonymous.Anonymous.pdispVal = p
        })
    }

    fn vt(&self) -> VARENUM {
        // SAFETY: the tag is always initialised
        unsafe { self.0.Anonymous.Anonymous.vt }
    }

    /// The value as type `vt`, through `VariantChangeType`.
    fn changed(&self, vt: VARENUM) -> Option<Variant> {
        let mut out = Variant::empty();
        // SAFETY: both VARIANTs are initialised; `out` owns the result
        let hr = unsafe { VariantChangeType(&mut out.0, &self.0, 0, vt) };
        (hr >= 0).then_some(out)
    }

    pub fn as_text(&self) -> Option<String> {
        let v = self.changed(VT_BSTR)?;
        // SAFETY: VT_BSTR after the change
        Some(bstr_text(unsafe {
            v.0.Anonymous.Anonymous.Anonymous.bstrVal
        }))
    }

    pub fn as_int(&self) -> Option<i64> {
        let v = self.changed(VT_I4)?;
        // SAFETY: VT_I4 after the change
        Some(i64::from(unsafe { v.0.Anonymous.Anonymous.Anonymous.lVal }))
    }

    pub fn as_bool(&self) -> Option<bool> {
        let v = self.changed(VT_BOOL)?;
        // SAFETY: VT_BOOL after the change
        Some(unsafe { v.0.Anonymous.Anonymous.Anonymous.boolVal } != 0)
    }

    pub fn as_date(&self) -> Option<f64> {
        let v = self.changed(VT_DATE)?;
        // SAFETY: VT_DATE after the change
        Some(unsafe { v.0.Anonymous.Anonymous.Anonymous.date })
    }

    /// The object it holds, taken out (the VARIANT left empty).
    pub fn into_object(mut self) -> Option<Disp> {
        let vt = self.vt();
        if vt != VT_DISPATCH && vt != VT_UNKNOWN {
            return None;
        }
        // SAFETY: an object VARIANT; its reference moves to the Disp, the tag is cleared so that
        // VariantClear releases nothing
        let p = unsafe {
            let p = self.0.Anonymous.Anonymous.Anonymous.pdispVal;
            self.0.Anonymous.Anonymous.vt = VT_EMPTY;
            p
        };
        let unknown = NonNull::new(p)?;
        if vt == VT_DISPATCH {
            return Some(Disp(unknown));
        }
        // SAFETY: a live IUnknown; the reference taken over is released after the query
        unsafe {
            let d = query(unknown.as_ptr(), &IID_IDISPATCH);
            (vtbl::<UnknownVtbl>(unknown.as_ptr()).release)(unknown.as_ptr());
            d.map(Disp)
        }
    }
}

/// `QueryInterface` for `iid`: a new reference, or none.
///
/// # Safety
/// `this` is a live COM object.
unsafe fn query(this: *mut c_void, iid: &GUID) -> Option<NonNull<c_void>> {
    let mut out = null_mut();
    let hr = unsafe { (vtbl::<UnknownVtbl>(this).query_interface)(this, iid, &mut out) };
    if hr < 0 { None } else { NonNull::new(out) }
}

/// The description of a server's exception (filled in now when it deferred that), its strings
/// freed: they are ours after `Invoke`.
fn exception_text(hr: HRESULT, ex: &mut EXCEPINFO) -> String {
    if hr == DISP_E_EXCEPTION
        && let Some(fill) = ex.pfnDeferredFillIn
    {
        // SAFETY: the server's own deferred filler of its EXCEPINFO
        unsafe { fill(ex) };
    }
    let description = bstr_text(ex.bstrDescription);
    for b in [ex.bstrDescription, ex.bstrSource, ex.bstrHelpFile] {
        if !b.is_null() {
            // SAFETY: the server allocated them for us
            unsafe { SysFreeString(b) };
        }
    }
    description
}

/// An `IDispatch` reference, released when dropped.
pub struct Disp(NonNull<c_void>);

impl Drop for Disp {
    fn drop(&mut self) {
        // SAFETY: the reference is owned
        unsafe { (vtbl::<UnknownVtbl>(self.0.as_ptr()).release)(self.0.as_ptr()) };
    }
}

impl Clone for Disp {
    fn clone(&self) -> Disp {
        // SAFETY: a live object gets one more reference, owned by the clone
        unsafe { (vtbl::<UnknownVtbl>(self.0.as_ptr()).add_ref)(self.0.as_ptr()) };
        Disp(self.0)
    }
}

impl Disp {
    fn into_raw(self) -> *mut c_void {
        let p = self.0.as_ptr();
        std::mem::forget(self);
        p
    }

    /// `name` called with `args` (in their natural order).
    fn invoke(
        &self,
        name: &str,
        flags: DISPATCH_FLAGS,
        mut args: Vec<Variant>,
    ) -> Result<Variant, ComError> {
        let this = self.0.as_ptr();
        // SAFETY: a live IDispatch
        let vt = unsafe { vtbl::<DispatchVtbl>(this) };
        let w = wide(name);
        let names = [w.as_ptr()];
        let mut id = 0i32;
        // SAFETY: one zero-ended name, one id out
        let hr = unsafe {
            (vt.get_ids_of_names)(
                this,
                &IID_NULL,
                names.as_ptr(),
                1,
                LOCALE_USER_DEFAULT,
                &mut id,
            )
        };
        if hr < 0 {
            return Err(ComError(format!("no member {name} (0x{:08x})", hr as u32)));
        }
        // IDispatch takes the arguments last first
        args.reverse();
        let mut params = DISPPARAMS {
            rgvarg: args.as_mut_ptr().cast::<VARIANT>(),
            rgdispidNamedArgs: null_mut(),
            cArgs: args.len() as u32,
            cNamedArgs: 0,
        };
        let mut out = Variant::empty();
        let mut ex = EXCEPINFO::default();
        let mut bad = 0u32;
        // SAFETY: the arguments live in `args` for the call (Variant is a transparent VARIANT)
        let hr = unsafe {
            (vt.invoke)(
                this,
                id,
                &IID_NULL,
                LOCALE_USER_DEFAULT,
                flags,
                &mut params,
                &mut out.0,
                &mut ex,
                &mut bad,
            )
        };
        let description = exception_text(hr, &mut ex);
        if hr >= 0 {
            return Ok(out);
        }
        let code = if hr == DISP_E_EXCEPTION && ex.scode < 0 {
            ex.scode
        } else {
            hr
        };
        let tail = if !description.is_empty() {
            format!(" {description}")
        } else if code == E_FAIL {
            " (E_FAIL)".to_string()
        } else {
            String::new()
        };
        let text = format!("{name} failed: 0x{:08x}{tail}", code as u32);
        Err(ComError(text.replace(['\t', '\r', '\n'], " ")))
    }

    /// A method call.
    pub fn call(&self, name: &str, args: Vec<Variant>) -> Result<Variant, ComError> {
        self.invoke(name, DISPATCH_METHOD, args)
    }

    /// A method call whose one `[in,out] int` argument is a pointer (`CompareOnlineOfflineEx`).
    /// The server writes the answer through it; the value is read after the call.
    pub fn call_ref_i32(&self, name: &str, initial: i32) -> Result<i32, ComError> {
        let mut value = initial;
        let arg = Variant::byref_i32(&mut value);
        let _ = self.invoke(name, DISPATCH_METHOD, vec![arg])?;
        Ok(value)
    }

    /// A property read.
    pub fn get(&self, name: &str) -> Result<Variant, ComError> {
        self.invoke(name, DISPATCH_PROPERTYGET, Vec::new())
    }

    /// An object property (or a method without arguments giving one).
    pub fn object(&self, name: &str) -> Result<Disp, ComError> {
        self.invoke(name, DISPATCH_PROPERTYGET | DISPATCH_METHOD, Vec::new())?
            .into_object()
            .ok_or_else(|| ComError(format!("{name} is no object")))
    }

    /// A text property; empty when it fails.
    pub fn text(&self, name: &str) -> String {
        self.get(name)
            .ok()
            .and_then(|v| v.as_text())
            .unwrap_or_default()
    }

    /// A number property; -1 when it fails, as the C helpers wrote it.
    pub fn int(&self, name: &str) -> i64 {
        self.get(name).ok().and_then(|v| v.as_int()).unwrap_or(-1)
    }

    pub fn flag(&self, name: &str) -> Option<bool> {
        self.get(name).ok()?.as_bool()
    }

    pub fn date(&self, name: &str) -> Option<f64> {
        self.get(name).ok()?.as_date()
    }

    /// The members of a collection, through `_NewEnum`; none when it fails, those read so far
    /// when it fails on the way (one broken project of the list does not hide the others).
    pub fn items(&self) -> Vec<Disp> {
        self.read_items().0
    }

    /// The members of a collection, through `_NewEnum`; a COM failure is its error text (the
    /// caller passes it on instead of taking an empty collection for a real one).
    pub fn items_result(&self) -> Result<Vec<Disp>, ComError> {
        match self.read_items() {
            (items, None) => Ok(items),
            (_, Some(e)) => Err(e),
        }
    }

    /// The members read and the failure that ended the reading, if any.
    fn read_items(&self) -> (Vec<Disp>, Option<ComError>) {
        let failed = |why: String| (Vec::new(), Some(ComError(why)));
        let this = self.0.as_ptr();
        // SAFETY: a live IDispatch
        let vt = unsafe { vtbl::<DispatchVtbl>(this) };
        let mut params = DISPPARAMS::default();
        let mut v = Variant::empty();
        // SAFETY: no arguments; the result goes into `v`
        let hr = unsafe {
            (vt.invoke)(
                this,
                DISPID_NEWENUM,
                &IID_NULL,
                LOCALE_USER_DEFAULT,
                DISPATCH_PROPERTYGET | DISPATCH_METHOD,
                &mut params,
                &mut v.0,
                null_mut(),
                null_mut(),
            )
        };
        if hr < 0 {
            return failed(format!("_NewEnum failed: 0x{:08x}", hr as u32));
        }
        let vtag = v.vt();
        if vtag != VT_UNKNOWN && vtag != VT_DISPATCH {
            return failed("_NewEnum is no collection".into());
        }
        // SAFETY: an object VARIANT
        let unknown = unsafe { v.0.Anonymous.Anonymous.Anonymous.punkVal };
        if unknown.is_null() {
            return failed("_NewEnum is no collection".into());
        }
        // SAFETY: a live object; the enumerator's reference is released below
        let Some(e) = (unsafe { query(unknown, &IID_IENUMVARIANT) }) else {
            return failed("_NewEnum is no enumerator".into());
        };
        let mut out = Vec::new();
        let mut broken = None;
        loop {
            let mut it = Variant::empty();
            let mut got = 0u32;
            // SAFETY: one VARIANT out
            let hr = unsafe {
                (vtbl::<EnumVariantVtbl>(e.as_ptr()).next)(e.as_ptr(), 1, &mut it.0, &mut got)
            };
            if hr < 0 {
                broken = Some(ComError(format!(
                    "_NewEnum next failed: 0x{:08x}",
                    hr as u32
                )));
            }
            if hr != 0 || got != 1 {
                break;
            }
            if let Some(d) = it.into_object() {
                out.push(d);
            }
        }
        // SAFETY: the reference `query` gave
        unsafe { (vtbl::<UnknownVtbl>(e.as_ptr()).release)(e.as_ptr()) };
        (out, broken)
    }

    /// `name`'s collection's members (`Next`, `Programs`, `Projects`).
    pub fn members(&self, name: &str) -> Vec<Disp> {
        self.object(name).map(|c| c.items()).unwrap_or_default()
    }
}

/// An interface pointer from `QueryInterface`, released when dropped.
pub struct Interface(NonNull<c_void>);

impl Interface {
    pub fn as_ptr(&self) -> *mut c_void {
        self.0.as_ptr()
    }
}

impl Drop for Interface {
    fn drop(&mut self) {
        // SAFETY: the reference `QueryInterface` gave is owned
        unsafe { (vtbl::<UnknownVtbl>(self.0.as_ptr()).release)(self.0.as_ptr()) };
    }
}

impl Disp {
    /// `QueryInterface` for `iid`: a new reference, or none.
    pub fn query_interface(&self, iid: &GUID) -> Option<Interface> {
        // SAFETY: a live COM object
        unsafe { query(self.0.as_ptr(), iid).map(Interface) }
    }
}

/// The CLSID registered for a ProgID.
pub fn clsid(prog_id: &str) -> Result<GUID, ComError> {
    let w = wide(prog_id);
    let mut cls = GUID::from_u128(0);
    // SAFETY: a zero-ended name, one GUID out
    let hr = unsafe { CLSIDFromProgID(w.as_ptr(), &mut cls) };
    if hr < 0 {
        return Err(ComError(format!(
            "{prog_id} is not registered (STEP 7 missing?): 0x{:08x}",
            hr as u32
        )));
    }
    Ok(cls)
}

/// A CLSID as the registry names it: `{XXXXXXXX-XXXX-XXXX-XXXX-XXXXXXXXXXXX}`.
pub fn guid_text(g: &GUID) -> String {
    format!(
        "{{{:08X}-{:04X}-{:04X}-{:02X}{:02X}-{:02X}{:02X}{:02X}{:02X}{:02X}{:02X}}}",
        g.data1,
        g.data2,
        g.data3,
        g.data4[0],
        g.data4[1],
        g.data4[2],
        g.data4[3],
        g.data4[4],
        g.data4[5],
        g.data4[6],
        g.data4[7]
    )
}

/// A registered COM class of `prog_id`, in this process (`CLSCTX_INPROC_SERVER`) or through
/// its local server as well (`CLSCTX_LOCAL_SERVER | CLSCTX_INPROC_SERVER`).
pub fn instance(prog_id: &str, local: bool) -> Result<Disp, ComError> {
    let cls = clsid(prog_id)?;
    let mut p: *mut c_void = null_mut();
    let ctx = if local {
        CLSCTX_INPROC_SERVER | CLSCTX_LOCAL_SERVER
    } else {
        CLSCTX_INPROC_SERVER
    };
    // SAFETY: an in-process or local server asked for IDispatch, one pointer out
    let hr = unsafe { CoCreateInstance(&cls, null_mut(), ctx, &IID_IDISPATCH, &mut p) };
    if hr < 0 {
        return Err(ComError(format!(
            "{prog_id} not created: 0x{:08x}",
            hr as u32
        )));
    }
    NonNull::new(p)
        .map(Disp)
        .ok_or_else(|| ComError(format!("{prog_id} not created: no object")))
}

/// `Simatic.Simatic`, in this process (its server is a 32-bit DLL that talks to the Manager).
pub fn simatic() -> Result<Disp, ComError> {
    instance("Simatic.Simatic", false)
}
