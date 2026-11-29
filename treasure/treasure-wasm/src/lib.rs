//! The Treasure Hunt engine in the browser: the four C-ABI functions the page calls
//! (`alloc`, `dealloc`, `run`, `free_result`, the same as the other engines) and the
//! page's one run.  `run` takes a UTF-8 request in the line protocol of
//! [`treasure_core::protocol`] and returns length-prefixed UTF-8 JSON.  Everything
//! else (the graphs, the sequences, the run, the picture) is in `treasure-core`.

use std::cell::RefCell;
use treasure_core::Engine;

thread_local! {
    /// The page's run, kept between requests (one per WebAssembly instance).
    static ENGINE: RefCell<Engine> = const { RefCell::new(Engine::new()) };
}

/// Runs one request on the page's engine.
pub fn handle(input: &str) -> String {
    ENGINE.with(|e| e.borrow_mut().handle(input))
}

/// A buffer of `len` bytes the caller fills with the request.
#[no_mangle]
pub extern "C" fn alloc(len: usize) -> *mut u8 {
    let mut v: Vec<u8> = Vec::with_capacity(len.max(1));
    let p = v.as_mut_ptr();
    std::mem::forget(v);
    p
}

/// Frees a buffer from `alloc` (`len` as requested).
///
/// # Safety
/// `ptr` must come from `alloc(len)`.
#[no_mangle]
pub unsafe extern "C" fn dealloc(ptr: *mut u8, len: usize) {
    drop(Vec::from_raw_parts(ptr, 0, len.max(1)));
}

/// Runs a request; returns a buffer holding a little-endian `u32` length
/// followed by that many bytes of UTF-8 JSON.  Free it with `free_result`.
///
/// # Safety
/// `ptr..ptr+len` must be readable.
#[no_mangle]
pub unsafe extern "C" fn run(ptr: *const u8, len: usize) -> *mut u8 {
    let input = std::str::from_utf8(std::slice::from_raw_parts(ptr, len)).unwrap_or("");
    let out = handle(input).into_bytes();
    let mut buf: Vec<u8> = Vec::with_capacity(out.len() + 4);
    buf.extend_from_slice(&(out.len() as u32).to_le_bytes());
    buf.extend_from_slice(&out);
    let p = buf.as_mut_ptr();
    std::mem::forget(buf);
    p
}

/// Frees a buffer returned by `run`.
///
/// # Safety
/// `ptr` must come from `run`.
#[no_mangle]
pub unsafe extern "C" fn free_result(ptr: *mut u8) {
    let n = u32::from_le_bytes([*ptr, *ptr.add(1), *ptr.add(2), *ptr.add(3)]) as usize;
    drop(Vec::from_raw_parts(ptr, 0, n + 4));
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_page_keeps_one_run_between_requests() {
        assert!(super::handle("cmd build\ngraph example\nsvg 0").contains("\"n\":8"));
        assert!(super::handle("cmd run\nsvg 0").contains("\"moves\":13"));
    }
}
