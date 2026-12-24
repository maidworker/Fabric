use std::ffi::{c_char, CStr};

#[unsafe(no_mangle)]
pub extern "C" fn distance(a: f64, b: f64) -> f64 {
    a.hypot(b)
}

#[unsafe(no_mangle)]
pub extern "C" fn gcd(mut a: i64, mut b: i64) -> i64 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a.abs()
}

#[unsafe(no_mangle)]
pub extern "C" fn shout_len(text: *const c_char) -> i32 {
    unsafe { CStr::from_ptr(text).to_bytes().len() as i32 }
}
