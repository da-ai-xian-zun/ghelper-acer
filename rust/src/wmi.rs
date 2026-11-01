//! A small WMI client over COM: connect to a namespace, list instances, read properties and call methods.
//! Method arguments are converted to the VARIANT type WMI expects for the parameter's CIM type,
//! as System.Management did in the C# build (a uint64 travels as a decimal string).

use std::collections::HashMap;
use std::mem::ManuallyDrop;

use windows::core::{Result, BSTR, PCWSTR};
use windows::Win32::System::Com::{
    CoCreateInstance, CoSetProxyBlanket, CLSCTX_INPROC_SERVER, EOAC_NONE, RPC_C_AUTHN_LEVEL_CALL, RPC_C_IMP_LEVEL_IMPERSONATE,
};
use windows::Win32::System::Ole::{SafeArrayAccessData, SafeArrayCreateVector, SafeArrayUnaccessData};
use windows::Win32::System::Rpc::{RPC_C_AUTHN_WINNT, RPC_C_AUTHZ_NONE};
use windows::Win32::System::Variant::{
    VariantClear, VARENUM, VARIANT, VT_ARRAY, VT_BOOL, VT_BSTR, VT_I1, VT_I2, VT_I4, VT_I8, VT_UI1, VT_UI2, VT_UI4, VT_UI8,
};
use windows::Win32::System::Wmi::{
    IWbemClassObject, IWbemLocator, IWbemServices, WbemLocator, CIM_FLAG_ARRAY, CIM_SINT16, CIM_SINT32, CIM_SINT64, CIM_SINT8,
    CIM_UINT16, CIM_UINT32, CIM_UINT64, CIM_UINT8, WBEM_FLAG_FORWARD_ONLY, WBEM_FLAG_RETURN_IMMEDIATELY,
    WBEM_FLAG_RETURN_WBEM_COMPLETE, WBEM_INFINITE,
};

use crate::util::{pcwstr, wide};

/// An owned VARIANT, cleared on drop.
pub struct Var(pub VARIANT);

impl Drop for Var {
    fn drop(&mut self) {
        unsafe {
            let _ = VariantClear(&mut self.0);
        }
    }
}

impl Var {
    fn empty() -> Var {
        Var(VARIANT::default())
    }

    fn vt(&self) -> VARENUM {
        unsafe { self.0.Anonymous.Anonymous.vt }
    }

    fn with(vt: VARENUM, set: impl FnOnce(&mut windows::Win32::System::Variant::VARIANT_0_0_0)) -> Var {
        let mut v = VARIANT::default();
        unsafe {
            let inner = &mut *v.Anonymous.Anonymous;
            inner.vt = vt;
            set(&mut inner.Anonymous);
        }
        Var(v)
    }

    fn bstr(s: &str) -> Var {
        Var::with(VT_BSTR, |a| a.bstrVal = ManuallyDrop::new(BSTR::from(s)))
    }

    fn bytes(data: &[u8]) -> Option<Var> {
        unsafe {
            let psa = SafeArrayCreateVector(VT_UI1, 0, data.len() as u32);
            if psa.is_null() {
                return None;
            }
            // Owned by the VARIANT from here on, so VariantClear frees it on every path
            let var = Var::with(VARENUM(VT_ARRAY.0 | VT_UI1.0), |a| a.parray = psa);
            let mut ptr = std::ptr::null_mut();
            SafeArrayAccessData(psa, &mut ptr).ok()?;
            std::ptr::copy_nonoverlapping(data.as_ptr(), ptr as *mut u8, data.len());
            SafeArrayUnaccessData(psa).ok()?;
            Some(var)
        }
    }

    /// Integer value of any integer VARIANT, including the decimal string WMI uses for 64-bit values.
    pub fn to_u64(&self) -> Option<u64> {
        unsafe {
            let a = &self.0.Anonymous.Anonymous.Anonymous;
            match self.vt() {
                VT_BSTR => {
                    let s = a.bstrVal.to_string();
                    let t = s.trim();
                    t.parse::<u64>().ok().or_else(|| t.parse::<i64>().ok().map(|v| v as u64))
                }
                VT_I4 => Some(a.lVal as u32 as u64),
                VT_UI4 => Some(a.ulVal as u64),
                VT_I2 => Some(a.iVal as u16 as u64),
                VT_UI2 => Some(a.uiVal as u64),
                VT_I1 => Some(a.cVal as u8 as u64),
                VT_UI1 => Some(a.bVal as u64),
                VT_I8 => Some(a.llVal as u64),
                VT_UI8 => Some(a.ullVal),
                VT_BOOL => Some((a.boolVal.0 != 0) as u64),
                _ => None,
            }
        }
    }

    pub fn to_string(&self) -> Option<String> {
        unsafe { (self.vt() == VT_BSTR).then(|| self.0.Anonymous.Anonymous.Anonymous.bstrVal.to_string()) }
    }
}

/// A method argument; its VARIANT type follows the parameter's declared CIM type.
pub enum Arg<'a> {
    Int(u64),
    Bytes(&'a [u8]),
}

fn to_variant(arg: &Arg, cimtype: i32) -> Option<Var> {
    let array = cimtype & CIM_FLAG_ARRAY.0 != 0;
    let base = cimtype & !CIM_FLAG_ARRAY.0;
    match (arg, array) {
        (Arg::Bytes(data), true) if base == CIM_UINT8.0 => Var::bytes(data),
        (Arg::Int(v), false) => Some(match base {
            b if b == CIM_UINT64.0 || b == CIM_SINT64.0 => Var::bstr(&v.to_string()),
            b if b == CIM_UINT32.0 || b == CIM_SINT32.0 || b == CIM_UINT16.0 => Var::with(VT_I4, |a| a.lVal = *v as u32 as i32),
            b if b == CIM_SINT16.0 || b == CIM_SINT8.0 => Var::with(VT_I2, |a| a.iVal = *v as i16),
            b if b == CIM_UINT8.0 => Var::with(VT_UI1, |a| a.bVal = *v as u8),
            _ => return None,
        }),
        _ => None,
    }
}

pub struct Wmi {
    svc: IWbemServices,
    // Input parameter definitions per "Class.Method", fetched once
    signatures: HashMap<String, Option<IWbemClassObject>>,
}

impl Wmi {
    /// Connects to a namespace such as `root\wmi`; COM must be initialized on this thread.
    pub fn connect(namespace: &str) -> Result<Wmi> {
        unsafe {
            let locator: IWbemLocator = CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER)?;
            let empty = BSTR::new();
            let svc = locator.ConnectServer(&BSTR::from(namespace), &empty, &empty, &empty, 0, &empty, None)?;
            CoSetProxyBlanket(
                &svc,
                RPC_C_AUTHN_WINNT,
                RPC_C_AUTHZ_NONE,
                PCWSTR::null(),
                RPC_C_AUTHN_LEVEL_CALL,
                RPC_C_IMP_LEVEL_IMPERSONATE,
                None,
                EOAC_NONE,
            )?;
            Ok(Wmi { svc, signatures: HashMap::new() })
        }
    }

    /// Instances of a class; an empty list when there are none.
    pub fn instances(&self, class: &str) -> Result<Vec<IWbemClassObject>> {
        let mut list = Vec::new();
        unsafe {
            let e = self.svc.CreateInstanceEnum(&BSTR::from(class), WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY, None)?;
            loop {
                let mut objs = [None];
                let mut returned = 0u32;
                e.Next(WBEM_INFINITE, &mut objs, &mut returned).ok()?;
                match (returned, objs[0].take()) {
                    (1, Some(obj)) => list.push(obj),
                    _ => break,
                }
            }
        }
        Ok(list)
    }

    pub fn get(obj: &IWbemClassObject, name: &str) -> Result<Var> {
        let n = wide(name);
        let mut v = Var::empty();
        unsafe { obj.Get(pcwstr(&n), 0, &mut v.0, None, None)? };
        Ok(v)
    }

    /// The `__PATH` that ExecMethod takes to address an instance.
    pub fn path(obj: &IWbemClassObject) -> Result<String> {
        Self::get(obj, "__PATH")?.to_string().ok_or_else(|| windows::core::Error::from_hresult(windows::Win32::Foundation::E_FAIL))
    }

    fn signature(&mut self, class: &str, method: &str) -> Result<Option<IWbemClassObject>> {
        let key = format!("{class}.{method}");
        if let Some(sig) = self.signatures.get(&key) {
            return Ok(sig.clone());
        }
        let mut class_obj = None;
        let mut in_sig = None;
        unsafe {
            self.svc.GetObject(&BSTR::from(class), WBEM_FLAG_RETURN_WBEM_COMPLETE, None, Some(&mut class_obj), None)?;
            let class_obj = class_obj.ok_or_else(|| windows::core::Error::from_hresult(windows::Win32::Foundation::E_FAIL))?;
            let m = wide(method);
            class_obj.GetMethod(pcwstr(&m), 0, &mut in_sig, std::ptr::null_mut())?;
        }
        self.signatures.insert(key, in_sig.clone());
        Ok(in_sig)
    }

    /// Calls `method` on the instance at `path` and returns its output parameters.
    pub fn exec(&mut self, class: &str, path: &str, method: &str, args: &[(&str, Arg)]) -> Result<Option<IWbemClassObject>> {
        let bad = || windows::core::Error::from_hresult(windows::Win32::Foundation::E_INVALIDARG);
        let in_params = match self.signature(class, method)? {
            Some(sig) => unsafe {
                let inst = sig.SpawnInstance(0)?;
                for (name, arg) in args {
                    let n = wide(name);
                    let mut cimtype = 0i32;
                    let mut current = Var::empty();
                    inst.Get(pcwstr(&n), 0, &mut current.0, Some(&mut cimtype), None)?;
                    let value = to_variant(arg, cimtype).ok_or_else(bad)?;
                    inst.Put(pcwstr(&n), 0, &value.0, 0)?;
                }
                Some(inst)
            },
            None if args.is_empty() => None,
            None => return Err(bad()),
        };
        let mut out = None;
        unsafe {
            self.svc.ExecMethod(&BSTR::from(path), &BSTR::from(method), WBEM_FLAG_RETURN_WBEM_COMPLETE, None, in_params.as_ref(), Some(&mut out), None)?;
        }
        Ok(out)
    }
}
