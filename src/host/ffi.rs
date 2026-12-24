use std::path::Path;

use crate::value::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct LibId(pub u32);

impl LibId {
    pub fn index(self) -> u32 {
        self.0
    }
}

#[cfg(feature = "ffi")]
mod imp {
    use std::cell::RefCell;
    use std::collections::HashMap;
    use std::ffi::{c_char, c_void, CStr, CString};
    use std::path::Path;
    use std::rc::Rc;

    use libffi::low;
    use libffi::middle::{CodePtr, Type};
    use libloading::Library;

    use super::{active_machine, set_pending, take_pending, LibId};
    use crate::signature::{self, CType, Signature, EXACT};
    use crate::value::{Closure, Value};

    struct Prepared {
        cif: Box<low::ffi_cif>,
        _args: Vec<Type>,
        _atypes: Vec<*mut low::ffi_type>,
        _ret: Type,
    }

    struct Symbol {
        code: CodePtr,
        prepared: Prepared,
        signature: Signature,
    }

    struct Loaded {
        path: String,
        symbols: HashMap<String, Rc<Symbol>>,
        library: Library,
    }

    struct CallbackData {
        closure: Rc<Closure>,
        signature: Signature,
    }

    struct Callback {
        alloc: *mut low::ffi_closure,
        address: usize,
        _data: Box<CallbackData>,
        _prepared: Prepared,
    }

    impl Drop for Callback {
        fn drop(&mut self) {
            unsafe { low::closure_free(self.alloc) };
        }
    }

    #[derive(Default)]
    struct Inner {
        libs: Vec<Option<Loaded>>,
        callbacks: Vec<Option<Callback>>,
    }

    #[derive(Default, Clone)]
    pub struct Ffi(Rc<RefCell<Inner>>);

    enum Slot {
        I8(i8),
        I16(i16),
        I32(i32),
        I64(i64),
        U8(u8),
        U16(u16),
        U32(u32),
        U64(u64),
        F32(f32),
        F64(f64),
        Ptr(*const c_char),
        Rec(*const u8),
    }

    fn scalar_size(ctype: CType) -> (usize, usize) {
        match ctype {
            CType::I8 | CType::U8 | CType::Bool => (1, 1),
            CType::I16 | CType::U16 => (2, 2),
            CType::I32 | CType::U32 | CType::F32 => (4, 4),
            _ => (8, 8),
        }
    }

    pub fn record_size(fields: &[CType]) -> usize {
        let (mut size, mut align) = (0usize, 1usize);
        for field in fields {
            let (bytes, alignment) = scalar_size(*field);
            size = size.div_ceil(alignment) * alignment + bytes;
            align = align.max(alignment);
        }
        size.div_ceil(align) * align
    }

    fn ffi_type(ctype: CType, records: &[Vec<CType>]) -> Type {
        match ctype {
            CType::Rec(index) => Type::structure(records[index as usize].iter().map(|field| ffi_type(*field, records))),
            CType::I8 => Type::i8(),
            CType::I16 => Type::i16(),
            CType::I32 => Type::i32(),
            CType::I64 => Type::i64(),
            CType::U8 | CType::Bool => Type::u8(),
            CType::U16 => Type::u16(),
            CType::U32 => Type::u32(),
            CType::U64 => Type::u64(),
            CType::F32 => Type::f32(),
            CType::F64 => Type::f64(),
            CType::Str | CType::Ptr => Type::pointer(),
        }
    }

    fn prepare(signature: &Signature) -> Result<Prepared, String> {
        let ret = signature.ret.map_or_else(Type::void, |ret| ffi_type(ret, &signature.records));
        let args: Vec<Type> = signature.params.iter().map(|param| ffi_type(*param, &signature.records)).collect();
        let mut atypes: Vec<*mut low::ffi_type> = args.iter().map(Type::as_raw_ptr).collect();
        let mut cif = Box::new(low::ffi_cif::default());
        let prepared = unsafe {
            match signature.fixed {
                None => low::prep_cif(&mut *cif, low::ffi_abi_FFI_DEFAULT_ABI, args.len(), ret.as_raw_ptr(), atypes.as_mut_ptr()),
                Some(fixed) => {
                    low::prep_cif_var(&mut *cif, low::ffi_abi_FFI_DEFAULT_ABI, fixed, args.len(), ret.as_raw_ptr(), atypes.as_mut_ptr())
                }
            }
        };
        prepared.map_err(|error| format!("cannot prepare the call to `{}`: {error:?}", signature.name))?;
        Ok(Prepared { cif, _args: args, _atypes: atypes, _ret: ret })
    }

    fn describe(value: &Value) -> String {
        value.ty().to_string()
    }

    fn convert(
        name: &str,
        position: usize,
        ctype: CType,
        value: &Value,
        strings: &mut Vec<CString>,
    ) -> Result<Slot, String> {
        let mismatch = || {
            format!(
                "bridge::call `{name}`: argument {position} must be {} ({ctype}), got {}",
                ctype.ty(),
                describe(value)
            )
        };
        match (ctype, value) {
            (CType::Bool, Value::Bool(flag)) => Ok(Slot::U8(u8::from(*flag))),
            (CType::Str, Value::Text(text)) => {
                let owned = CString::new(text.as_bytes()).map_err(|_| {
                    format!("bridge::call `{name}`: argument {position} contains a NUL byte and cannot be a C string")
                })?;
                let pointer = owned.as_ptr();
                strings.push(owned);
                Ok(Slot::Ptr(pointer))
            }
            (CType::Ptr, Value::Num(n)) => {
                if !n.is_finite() || n.fract() != 0.0 || *n < 0.0 || *n > EXACT {
                    return Err(format!(
                        "bridge::call `{name}`: argument {position} must be a non-negative whole address for ptr, got {n}"
                    ));
                }
                Ok(Slot::Ptr(*n as usize as *const c_char))
            }
            (CType::Rec(_), Value::Num(n)) => {
                if !n.is_finite() || n.fract() != 0.0 || *n <= 0.0 || *n > EXACT {
                    return Err(format!(
                        "bridge::call `{name}`: argument {position} must be a raw::Block holding the struct, got {n}"
                    ));
                }
                Ok(Slot::Rec(*n as usize as *const u8))
            }
            (CType::F64, Value::Num(n)) => Ok(Slot::F64(*n)),
            (CType::F32, Value::Num(n)) => Ok(Slot::F32(*n as f32)),
            (integer, Value::Num(n)) if integer.range().is_some() => {
                let (low, high) = integer.range().unwrap_or((0.0, 0.0));
                if !n.is_finite() || n.fract() != 0.0 {
                    return Err(format!(
                        "bridge::call `{name}`: argument {position} must be a whole number for {integer}, got {n}"
                    ));
                }
                if *n < low || *n > high {
                    return Err(format!(
                        "bridge::call `{name}`: argument {position} is out of range for {integer} ({low} to {high}), got {n}"
                    ));
                }
                Ok(match integer {
                    CType::I8 => Slot::I8(*n as i8),
                    CType::I16 => Slot::I16(*n as i16),
                    CType::I32 => Slot::I32(*n as i32),
                    CType::I64 => Slot::I64(*n as i64),
                    CType::U8 => Slot::U8(*n as u8),
                    CType::U16 => Slot::U16(*n as u16),
                    CType::U32 => Slot::U32(*n as u32),
                    _ => Slot::U64(*n as u64),
                })
            }
            _ => Err(mismatch()),
        }
    }

    fn argument(slot: &Slot) -> *mut c_void {
        match slot {
            Slot::I8(v) => v as *const i8 as *mut c_void,
            Slot::I16(v) => v as *const i16 as *mut c_void,
            Slot::I32(v) => v as *const i32 as *mut c_void,
            Slot::I64(v) => v as *const i64 as *mut c_void,
            Slot::U8(v) => v as *const u8 as *mut c_void,
            Slot::U16(v) => v as *const u16 as *mut c_void,
            Slot::U32(v) => v as *const u32 as *mut c_void,
            Slot::U64(v) => v as *const u64 as *mut c_void,
            Slot::F32(v) => v as *const f32 as *mut c_void,
            Slot::F64(v) => v as *const f64 as *mut c_void,
            Slot::Ptr(v) => v as *const *const c_char as *mut c_void,
            Slot::Rec(address) => *address as *mut c_void,
        }
    }

    fn whole(name: &str, ctype: CType, value: f64) -> Result<Value, String> {
        if value.abs() > EXACT {
            return Err(format!(
                "bridge::call `{name}`: the {ctype} result {value} cannot be represented exactly as a Fabric number"
            ));
        }
        Ok(Value::Num(value))
    }

    unsafe fn read(name: &str, ctype: CType, at: *const u8) -> Result<Value, String> {
        unsafe {
            match ctype {
                CType::I8 => Ok(Value::Num(f64::from(*(at as *const i8)))),
                CType::I16 => Ok(Value::Num(f64::from((at as *const i16).read_unaligned()))),
                CType::I32 => Ok(Value::Num(f64::from((at as *const i32).read_unaligned()))),
                CType::I64 => whole(name, ctype, (at as *const i64).read_unaligned() as f64),
                CType::U8 => Ok(Value::Num(f64::from(*at))),
                CType::U16 => Ok(Value::Num(f64::from((at as *const u16).read_unaligned()))),
                CType::U32 => Ok(Value::Num(f64::from((at as *const u32).read_unaligned()))),
                CType::U64 | CType::Ptr => whole(name, ctype, (at as *const u64).read_unaligned() as f64),
                CType::F32 => Ok(Value::Num(f64::from((at as *const f32).read_unaligned()))),
                CType::F64 => Ok(Value::Num((at as *const f64).read_unaligned())),
                CType::Bool => Ok(Value::Bool(*at != 0)),
                CType::Str => {
                    let pointer = (at as *const *const c_char).read_unaligned();
                    if pointer.is_null() {
                        return Err(format!("{name}: the string pointer is null"));
                    }
                    Ok(Value::Text(CStr::from_ptr(pointer).to_string_lossy().as_ref().into()))
                }
                CType::Rec(_) => Err(format!("{name}: a struct cannot be read as one value")),
            }
        }
    }

    fn write(slot: &Slot, at: *mut u8) {
        unsafe {
            match slot {
                Slot::I8(v) => (at as *mut i8).write_unaligned(*v),
                Slot::I16(v) => (at as *mut i16).write_unaligned(*v),
                Slot::I32(v) => (at as *mut i32).write_unaligned(*v),
                Slot::I64(v) => (at as *mut i64).write_unaligned(*v),
                Slot::U8(v) => at.write(*v),
                Slot::U16(v) => (at as *mut u16).write_unaligned(*v),
                Slot::U32(v) => (at as *mut u32).write_unaligned(*v),
                Slot::U64(v) => (at as *mut u64).write_unaligned(*v),
                Slot::F32(v) => (at as *mut f32).write_unaligned(*v),
                Slot::F64(v) => (at as *mut f64).write_unaligned(*v),
                Slot::Ptr(v) => (at as *mut *const c_char).write_unaligned(*v),
                Slot::Rec(_) => {}
            }
        }
    }

    fn address_of(name: &str, value: &Value) -> Result<usize, String> {
        match value {
            Value::Num(n) if n.is_finite() && n.fract() == 0.0 && *n > 0.0 && *n <= EXACT => Ok(*n as usize),
            other => Err(format!("{name}: the address must be a positive whole number, got {}", describe(other))),
        }
    }

    fn scalar(name: &str, word: &str) -> Result<CType, String> {
        match CType::parse(word) {
            Some(CType::Rec(_)) | None => Err(format!("{name}: unknown type `{word}`; use i8 i16 i32 i64 u8 u16 u32 u64 f32 f64 bool ptr or str")),
            Some(ctype) => Ok(ctype),
        }
    }

    unsafe extern "C" fn trampoline(_cif: &low::ffi_cif, result: &mut u64, args: *const *const c_void, data: &CallbackData) {
        *result = 0;
        let outcome = unsafe { invoke(data, args) };
        match outcome {
            Ok(value) => {
                let mut strings = Vec::new();
                let signature = &data.signature;
                let Some(ret) = signature.ret else { return };
                match convert(&signature.name, 0, ret, &value, &mut strings) {
                    Ok(slot) => match slot {
                        Slot::I8(v) => *result = v as i64 as u64,
                        Slot::I16(v) => *result = v as i64 as u64,
                        Slot::I32(v) => *result = v as i64 as u64,
                        Slot::I64(v) => *result = v as u64,
                        Slot::U8(v) => *result = u64::from(v),
                        Slot::U16(v) => *result = u64::from(v),
                        Slot::U32(v) => *result = u64::from(v),
                        Slot::U64(v) => *result = v,
                        Slot::Ptr(v) => *result = v as usize as u64,
                        Slot::F32(v) => unsafe { (result as *mut u64 as *mut f32).write(v) },
                        Slot::F64(v) => unsafe { (result as *mut u64 as *mut f64).write(v) },
                        Slot::Rec(_) => {}
                    },
                    Err(message) => set_pending(message.replace("bridge::call", "callback")),
                }
            }
            Err(message) => set_pending(message),
        }
    }

    unsafe fn invoke(data: &CallbackData, args: *const *const c_void) -> Result<Value, String> {
        let machine = active_machine();
        if machine.is_null() {
            return Err(format!("the C library called the callback `{}` while no Fabric code was waiting for it", data.closure.name));
        }
        let mut values = Vec::with_capacity(data.signature.params.len());
        for (index, ctype) in data.signature.params.iter().enumerate() {
            let at = unsafe { *args.add(index) } as *const u8;
            values.push(unsafe { read(&format!("callback argument {}", index + 1), *ctype, at)? });
        }
        unsafe { (*machine).call_function(&data.closure, values) }
    }

    impl Ffi {
        pub fn open(&self, path: &str, base: &Path) -> Result<LibId, String> {
            let decorated = format!("{}{path}{}", std::env::consts::DLL_PREFIX, std::env::consts::DLL_SUFFIX);
            let mut candidates = vec![base.join(path).into_os_string(), base.join(&decorated).into_os_string()];
            candidates.retain(|candidate| Path::new(candidate).exists());
            candidates.push(path.into());
            candidates.push(decorated.into());
            let mut failure = None;
            let mut loaded = None;
            for candidate in &candidates {
                match unsafe { Library::new(candidate) } {
                    Ok(library) => {
                        loaded = Some(library);
                        break;
                    }
                    Err(error) => {
                        failure.get_or_insert(error);
                    }
                }
            }
            let library = loaded.ok_or_else(|| {
                let reason = failure.map(|error| error.to_string()).unwrap_or_default();
                format!("bridge::open: cannot load `{path}`: {reason}")
            })?;
            let mut inner = self.0.borrow_mut();
            let id = LibId(inner.libs.len() as u32);
            inner.libs.push(Some(Loaded { path: path.to_string(), symbols: HashMap::new(), library }));
            Ok(id)
        }

        pub fn close(&self, lib: LibId) -> Result<(), String> {
            let mut inner = self.0.borrow_mut();
            let slot = inner.libs.get_mut(lib.0 as usize).ok_or("bridge::close: unknown library")?;
            match slot.take() {
                Some(_) => Ok(()),
                None => Err("bridge::close: library is already closed".into()),
            }
        }

        pub fn symbol(&self, lib: LibId, name: &str) -> Result<Value, String> {
            let inner = self.0.borrow();
            let loaded = inner.libs.get(lib.0 as usize).and_then(Option::as_ref).ok_or("bridge::symbol: library is closed")?;
            let address = unsafe { loaded.library.get::<*const c_void>(name.as_bytes()) }
                .map_err(|error| format!("bridge::symbol: `{name}` not found in `{}`: {error}", loaded.path))?;
            Ok(Value::Num(*address as usize as f64))
        }

        pub fn peek(&self, args: &[Value]) -> Result<Value, String> {
            let (Some(address), Some(Value::Text(word))) = (args.first(), args.get(1)) else {
                return Err("bridge::peek needs an address and a type".into());
            };
            let at = address_of("bridge::peek", address)?;
            let ctype = scalar("bridge::peek", word)?;
            unsafe { read("bridge::peek", ctype, at as *const u8) }
        }

        pub fn poke(&self, args: &[Value]) -> Result<Value, String> {
            let (Some(address), Some(Value::Text(word)), Some(value)) = (args.first(), args.get(1), args.get(2)) else {
                return Err("bridge::poke needs an address, a type and a value".into());
            };
            let at = address_of("bridge::poke", address)?;
            let ctype = scalar("bridge::poke", word)?;
            if ctype == CType::Str {
                return Err("bridge::poke cannot store a string; the C side owns the memory a string pointer refers to".into());
            }
            let mut strings = Vec::new();
            let slot = convert("bridge::poke", 3, ctype, value, &mut strings)?;
            write(&slot, at as *mut u8);
            Ok(Value::Nil)
        }

        pub fn callback(&self, text: &str, function: &Value) -> Result<Value, String> {
            let Value::Func(closure) = function else {
                return Err(format!("bridge::callback needs a function value, got {}", describe(function)));
            };
            let signature = signature::parse(text).map_err(|error| format!("bridge::callback: invalid signature `{text}`: {error}"))?;
            if signature.fixed.is_some() {
                return Err("bridge::callback: a callback cannot be variadic".into());
            }
            if signature.params.iter().chain(signature.ret.iter()).any(|ctype| matches!(ctype, CType::Rec(_))) {
                return Err("bridge::callback: structs cannot be passed by value to or from a callback".into());
            }
            if signature.ret == Some(CType::Str) {
                return Err("bridge::callback: a callback cannot return a string".into());
            }
            let prepared = prepare(&signature)?;
            let data = Box::new(CallbackData { closure: closure.clone(), signature });
            let (alloc, code) = low::closure_alloc();
            unsafe {
                low::prep_closure(alloc, prepared.cif.as_ref() as *const low::ffi_cif as *mut low::ffi_cif, trampoline, &*data as *const CallbackData, code)
                    .map_err(|error| format!("bridge::callback: cannot create the closure: {error:?}"))?;
            }
            let address = code.as_ptr() as usize;
            let mut inner = self.0.borrow_mut();
            inner.callbacks.push(Some(Callback { alloc, address, _data: data, _prepared: prepared }));
            Ok(Value::Num(address as f64))
        }

        pub fn release_callback(&self, address: &Value) -> Result<Value, String> {
            let at = address_of("bridge::callback_free", address)?;
            let mut inner = self.0.borrow_mut();
            let slot = inner.callbacks.iter_mut().find(|slot| slot.as_ref().is_some_and(|callback| callback.address == at));
            match slot {
                Some(slot) => {
                    *slot = None;
                    Ok(Value::Nil)
                }
                None => Err("bridge::callback_free: no live callback has this address".into()),
            }
        }

        fn lookup(&self, lib: LibId, text: &str) -> Result<Rc<Symbol>, String> {
            let mut inner = self.0.borrow_mut();
            let loaded = inner.libs.get_mut(lib.0 as usize).and_then(Option::as_mut).ok_or("bridge::call: library is closed")?;
            if let Some(found) = loaded.symbols.get(text) {
                return Ok(found.clone());
            }
            let parsed = signature::parse(text).map_err(|error| format!("bridge::call: invalid signature `{text}`: {error}"))?;
            let address = unsafe { loaded.library.get::<unsafe extern "C" fn()>(parsed.name.as_bytes()) }
                .map_err(|error| format!("bridge::call: `{}` not found in `{}`: {error}", parsed.name, loaded.path))?;
            let code = CodePtr::from_ptr(*address as *mut c_void);
            let prepared = prepare(&parsed)?;
            let symbol = Rc::new(Symbol { code, prepared, signature: parsed });
            loaded.symbols.insert(text.to_string(), symbol.clone());
            Ok(symbol)
        }

        pub fn call(&self, lib: LibId, text: &str, args: &[Value], lengths: &[Option<usize>]) -> Result<Value, String> {
            let symbol = self.lookup(lib, text)?;
            let signature = &symbol.signature;
            let name = signature.name.as_str();
            let wanted = signature.arg_types();
            if args.len() != wanted.len() {
                return Err(format!(
                    "bridge::call `{name}` takes {} argument(s), got {}",
                    wanted.len(),
                    args.len()
                ));
            }
            let out_record = match signature.ret {
                Some(CType::Rec(index)) => Some(index as usize),
                _ => None,
            };
            for (position, ctype) in wanted.iter().enumerate() {
                let record = match (ctype, out_record, position) {
                    (_, Some(index), 0) => Some(index),
                    (CType::Rec(index), _, _) => Some(*index as usize),
                    _ => None,
                };
                if let (Some(index), Some(Some(length))) = (record, lengths.get(position)) {
                    let needed = record_size(&signature.records[index]);
                    if *length < needed {
                        return Err(format!(
                            "bridge::call `{name}`: argument {} is a block of {length} bytes but the struct needs {needed}",
                            position + 1
                        ));
                    }
                }
            }
            let skip = usize::from(out_record.is_some());
            let mut strings = Vec::new();
            let mut slots = Vec::with_capacity(args.len());
            for (index, (ctype, value)) in wanted.iter().zip(args).enumerate().skip(skip) {
                slots.push(convert(name, index + 1, *ctype, value, &mut strings)?);
            }
            let mut arguments: Vec<*mut c_void> = slots.iter().map(argument).collect();
            let out_address = match (out_record, args.first()) {
                (Some(_), Some(Value::Num(n))) if n.is_finite() && *n > 0.0 && n.fract() == 0.0 && *n <= EXACT => *n as usize,
                (Some(_), _) => {
                    return Err(format!("bridge::call `{name}`: argument 1 must be a raw::Block that receives the returned struct"))
                }
                _ => 0,
            };
            let size = match signature.ret {
                Some(CType::Rec(index)) => record_size(&signature.records[index as usize]),
                _ => 8,
            };
            let mut buffer = vec![0u64; size.div_ceil(8) + 2];
            take_pending();
            unsafe {
                libffi::raw::ffi_call(
                    symbol.prepared.cif.as_ref() as *const low::ffi_cif as *mut low::ffi_cif,
                    Some(*symbol.code.as_fun()),
                    buffer.as_mut_ptr() as *mut c_void,
                    arguments.as_mut_ptr(),
                );
            }
            if let Some(message) = take_pending() {
                return Err(message);
            }
            let result = buffer.as_ptr() as *const u8;
            let value = unsafe {
                match signature.ret {
                    None => Value::Nil,
                    Some(CType::Rec(_)) => {
                        std::ptr::copy_nonoverlapping(result, out_address as *mut u8, size);
                        Value::Nil
                    }
                    Some(CType::Str) => {
                        let pointer = (result as *const *const c_char).read();
                        if pointer.is_null() {
                            return Err(format!("bridge::call `{name}` returned a null string"));
                        }
                        Value::Text(CStr::from_ptr(pointer).to_string_lossy().as_ref().into())
                    }
                    Some(CType::Bool) => Value::Bool(*result != 0),
                    Some(ctype) => read(name, ctype, result)?,
                }
            };
            drop(strings);
            Ok(value)
        }
    }
}

#[cfg(not(feature = "ffi"))]
mod imp {
    use super::*;

    const MISSING: &str = "this build of Fabric has no FFI support; rebuild with the `ffi` feature";

    #[derive(Default, Clone)]
    pub struct Ffi;

    impl Ffi {
        pub fn open(&self, _path: &str, _base: &Path) -> Result<LibId, String> {
            Err(MISSING.into())
        }

        pub fn close(&self, _lib: LibId) -> Result<(), String> {
            Err(MISSING.into())
        }

        pub fn call(&self, _lib: LibId, _signature: &str, _args: &[Value], _lengths: &[Option<usize>]) -> Result<Value, String> {
            Err(MISSING.into())
        }

        pub fn symbol(&self, _lib: LibId, _name: &str) -> Result<Value, String> {
            Err(MISSING.into())
        }

        pub fn peek(&self, _args: &[Value]) -> Result<Value, String> {
            Err(MISSING.into())
        }

        pub fn poke(&self, _args: &[Value]) -> Result<Value, String> {
            Err(MISSING.into())
        }

        pub fn callback(&self, _signature: &str, _function: &Value) -> Result<Value, String> {
            Err(MISSING.into())
        }

        pub fn release_callback(&self, _address: &Value) -> Result<Value, String> {
            Err(MISSING.into())
        }
    }
}

pub use imp::Ffi;

use std::cell::{Cell, RefCell};

use crate::vm::Machine;

thread_local! {
    static ACTIVE: Cell<*mut Machine> = const { Cell::new(std::ptr::null_mut()) };
    static PENDING: RefCell<Option<String>> = const { RefCell::new(None) };
}

pub fn activate(machine: *mut Machine) -> *mut Machine {
    ACTIVE.with(|active| active.replace(machine))
}

#[cfg(feature = "ffi")]
fn active_machine() -> *mut Machine {
    ACTIVE.with(Cell::get)
}

#[cfg(feature = "ffi")]
fn set_pending(message: String) {
    PENDING.with(|pending| {
        pending.borrow_mut().get_or_insert(message);
    });
}

#[cfg(feature = "ffi")]
fn take_pending() -> Option<String> {
    PENDING.with(|pending| pending.borrow_mut().take())
}
