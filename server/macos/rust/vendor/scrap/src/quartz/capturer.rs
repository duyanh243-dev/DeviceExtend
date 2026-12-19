use block::{Block, ConcreteBlock};
use libc::c_void;
use super::ffi::*;
use super::config::Config;
use super::display::Display;
use super::frame::Frame;
use std::ptr;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

pub struct Capturer {
    stream: CGDisplayStreamRef,
    queue: DispatchQueue,

    width: usize,
    height: usize,
    format: PixelFormat,
    display: Display,
    stopped: Arc<AtomicBool>
}

impl Capturer {
    pub fn new<F: Fn(Frame) + 'static>(
        display: Display,
        width: usize,
        height: usize,
        format: PixelFormat,
        config: Config,
        handler: F
    ) -> Result<Capturer, CGError> {
        let stopped = Arc::new(AtomicBool::new(false));
        let stopped_flag = stopped.clone();
        let handler: FrameAvailableHandler =
            ConcreteBlock::new(move |status, _, surface, _| {
                use self::CGDisplayStreamFrameStatus::*;
                if status == Stopped {
                    stopped_flag.store(true, Ordering::SeqCst);
                }
                if status == FrameComplete {
                    handler(unsafe { Frame::new(surface) });
                }
            }).copy();

        let queue = unsafe {
            dispatch_queue_create(
                b"quadrupleslap.scrap\0".as_ptr() as *const i8,
                ptr::null_mut()
            )
        };

        let stream = unsafe {
            let config = config.build();
            let stream = CGDisplayStreamCreateWithDispatchQueue(
                display.id(),
                width,
                height,
                format,
                config,
                queue,
                &*handler as *const Block<_, _> as *const c_void
            );
            CFRelease(config);
            stream
        };

        match unsafe { CGDisplayStreamStart(stream) } {
            CGError::Success => Ok(Capturer {
                stream, queue, width, height, format, display, stopped
            }),
            x => Err(x)
        }
    }

    pub fn width(&self) -> usize { self.width }
    pub fn height(&self) -> usize { self.height }
    pub fn format(&self) -> PixelFormat { self.format }
    pub fn display(&self) -> Display { self.display }
}

impl Drop for Capturer {
    fn drop(&mut self) {
        unsafe {
            // PATCH: wait for the Stopped callback before releasing, otherwise the stream is freed while still running.
            let _ = CGDisplayStreamStop(self.stream);
            let t0 = Instant::now();
            while !self.stopped.load(Ordering::SeqCst) && t0.elapsed() < Duration::from_millis(400) {
                thread::sleep(Duration::from_millis(2));
            }
            thread::sleep(Duration::from_millis(30));
            CFRelease(self.stream);
            dispatch_release(self.queue);
        }
    }
}
