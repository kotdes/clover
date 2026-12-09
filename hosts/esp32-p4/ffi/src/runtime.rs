use core::{
    alloc::{GlobalAlloc, Layout},
    ffi::{c_char, c_int},
    fmt::{self, Write},
    sync::atomic::{AtomicBool, Ordering},
};

unsafe extern "C" {
    fn aligned_alloc(alignment: usize, size: usize) -> *mut u8;
    fn heap_caps_aligned_alloc(alignment: usize, size: usize, caps: u32) -> *mut u8;
    fn free(pointer: *mut u8);
    fn abort() -> !;
    fn esp_rom_printf(format: *const c_char, ...) -> c_int;
}

struct Heap;

const INTERNAL: u32 = (1 << 2) | (1 << 11);
static INSIDE: AtomicBool = AtomicBool::new(false);

pub(crate) fn internal(allocate: impl FnOnce()) {
    INSIDE.store(true, Ordering::Relaxed);
    allocate();
    INSIDE.store(false, Ordering::Relaxed);
}

unsafe impl GlobalAlloc for Heap {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let alignment = layout.align().max(8);
        let size = layout.size().next_multiple_of(alignment);
        if INSIDE.load(Ordering::Relaxed) {
            let inside = unsafe { heap_caps_aligned_alloc(alignment, size, INTERNAL) };
            if !inside.is_null() {
                return inside;
            }
        }
        unsafe { aligned_alloc(alignment, size) }
    }

    unsafe fn dealloc(&self, pointer: *mut u8, _: Layout) {
        unsafe { free(pointer) }
    }
}

#[global_allocator]
static HEAP: Heap = Heap;

struct Message {
    text: [u8; 200],
    length: usize,
}

impl Write for Message {
    fn write_str(&mut self, added: &str) -> fmt::Result {
        let room = self.text.len() - 1 - self.length;
        let taken = added.len().min(room);
        self.text[self.length..self.length + taken].copy_from_slice(&added.as_bytes()[..taken]);
        self.length += taken;
        Ok(())
    }
}

#[panic_handler]
fn panic(info: &core::panic::PanicInfo) -> ! {
    let mut message = Message {
        text: [0; 200],
        length: 0,
    };
    let _ = write!(message, "{}", info.message());
    if let Some(at) = info.location() {
        let file = at.file().rsplit("/library/").next().unwrap_or_default();
        let _ = write!(message, " ({file}:{})", at.line());
    }
    unsafe {
        esp_rom_printf(c"Rust panic: %s\n".as_ptr(), message.text.as_ptr());
        abort()
    }
}
