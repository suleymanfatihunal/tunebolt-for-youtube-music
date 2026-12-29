//! Arka plan işleri. Ağ istekleri burada yapılır, sonuç arayüzün iş parçacığına döner.

use std::sync::{Arc, Condvar, Mutex, PoisonError};

use crate::system::{self, Pace};

type Work = Box<dyn FnOnce() + Send>;

struct Shared {
    work: Mutex<Vec<Work>>,
    ready: Condvar,
}

/// Az sayıda iş parçacığı; en son istenen önce yapılır, çünkü kullanıcı ona bakıyordur.
#[derive(Clone)]
pub struct Pool(Arc<Shared>);

impl Pool {
    pub fn new(name: &str, threads: usize) -> Self {
        Self::with_pace(name, threads, Pace::Normal)
    }

    /// Kapak hazırlama gibi, çalan sesin önüne geçmemesi gereken işler için.
    pub fn quiet(name: &str, threads: usize) -> Self {
        Self::with_pace(name, threads, Pace::Low)
    }

    fn with_pace(name: &str, threads: usize, pace: Pace) -> Self {
        let shared = Arc::new(Shared { work: Mutex::default(), ready: Condvar::new() });
        for _ in 0..threads {
            let shared = Arc::clone(&shared);
            let run = move || {
                system::set_pace(pace);
                loop {
                    let mut waiting = shared.work.lock().unwrap_or_else(PoisonError::into_inner);
                    let work = loop {
                        match waiting.pop() {
                            Some(work) => break work,
                            None => waiting = shared.ready.wait(waiting).unwrap_or_else(PoisonError::into_inner),
                        }
                    };
                    drop(waiting);
                    work();
                }
            };
            if let Err(error) = std::thread::Builder::new().name(name.into()).spawn(run) {
                log::error!("arka plan işi başlatılamadı: {error}");
            }
        }
        Self(shared)
    }

    pub fn run(&self, work: impl FnOnce() + Send + 'static) {
        self.0.work.lock().unwrap_or_else(PoisonError::into_inner).push(Box::new(work));
        self.0.ready.notify_one();
    }

    /// `work` arka planda, `then` arayüzün iş parçacığında çalışır.
    pub fn ask<T: Send + 'static>(
        &self,
        work: impl FnOnce() -> T + Send + 'static,
        then: impl FnOnce(T) + Send + 'static,
    ) {
        self.run(move || {
            let result = work();
            // Uygulama kapanıyorsa sonuç kimseye gerekmez.
            let _ = slint::invoke_from_event_loop(move || then(result));
        });
    }
}
