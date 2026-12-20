//! Frame ticks in step with the display, for the bar's slide.

use super::*;
use windows_sys::Win32::Graphics::Dwm::DwmFlush;

const SYNCED_FLOOR: Duration = Duration::from_millis(4);
const UNSYNCED_STEP: Duration = Duration::from_millis(8);

static PENDING: AtomicBool = AtomicBool::new(false);

pub(super) fn tick_taken() {
    PENDING.store(false, SeqCst);
}

pub(super) struct Pacer {
    on: Arc<AtomicBool>,
    thread: std::thread::Thread,
}

impl Pacer {
    pub(super) fn start(shared: Arc<Shared>) -> Option<Pacer> {
        let on = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&on);
        let handle = std::thread::Builder::new()
            .name("mittens-pacer".into())
            .spawn(move || {
                loop {
                    while !flag.load(SeqCst) {
                        std::thread::park();
                    }
                    let began = Instant::now();
                    // SAFETY: DwmFlush takes no arguments and only waits for the compositor.
                    let synced = unsafe { DwmFlush() } >= 0;
                    let step = if synced { SYNCED_FLOOR } else { UNSYNCED_STEP };
                    if let Some(rest) = step.checked_sub(began.elapsed()) {
                        std::thread::sleep(rest);
                    }
                    if !PENDING.swap(true, SeqCst) {
                        shared.post(WM_APP_PACE, 0);
                    }
                }
            })
            .ok()?;
        Some(Pacer {
            on,
            thread: handle.thread().clone(),
        })
    }

    pub(super) fn set(&self, on: bool) {
        self.on.store(on, SeqCst);
        if on {
            self.thread.unpark();
        }
    }
}
