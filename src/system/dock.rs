//! macOS'un uygulamadan beklediği iki yanıt: Dock'taki simgeye basılınca pencerenin gelmesi, "Çık" denince kaydetmek.
//! Pencere kitaplığının temsilci sınıfında bu yöntemler yok; çalışırken eklenir.

use std::ffi::CStr;
use std::sync::OnceLock;

use objc2::runtime::{AnyClass, AnyObject, Bool, Imp, Sel};
use objc2::{ffi, sel};

/// `NSTerminateNow`
const GO_AHEAD: usize = 1;

static ANSWERS: OnceLock<(fn(), fn())> = OnceLock::new();

unsafe extern "C-unwind" fn reopen(_: *mut AnyObject, _: Sel, _: *mut AnyObject, visible: Bool) -> Bool {
    // Görünen pencere varsa onu macOS kendisi öne getirir.
    if let Some((reopened, _)) = ANSWERS.get().filter(|_| visible.is_false()) {
        reopened();
    }
    visible
}

/// macOS bu yanıttan sonra süreci kendisi bitirir; olay döngüsünün ardındaki satırlara sıra gelmez.
unsafe extern "C-unwind" fn terminate(_: *mut AnyObject, _: Sel, _: *mut AnyObject) -> usize {
    if let Some((_, leaving)) = ANSWERS.get() {
        leaving();
    }
    GO_AHEAD
}

/// Pencere kitaplığı hazırlandıktan sonra, ilk pencereden önce çağrılır.
pub fn answer_dock(reopened: fn(), leaving: fn()) {
    let Some(delegate) = AnyClass::get(c"WinitApplicationDelegate") else {
        return log::warn!("macOS'un istekleri dinlenemiyor: temsilci sınıf yok");
    };
    if ANSWERS.set((reopened, leaving)).is_err() {
        return;
    }
    let add = |name: Sel, answer: Imp, types: &CStr| {
        // SAFETY: sınıf kayıtlı ve yaşam boyu durur; `types`, eklenen işlevin imzasını anlatır.
        let added =
            unsafe { ffi::class_addMethod(std::ptr::from_ref(delegate).cast_mut(), name, answer, types.as_ptr()) };
        if added.is_false() {
            log::warn!("macOS isteği zaten yanıtlanıyor: {name}");
        }
    };
    type Reopen = unsafe extern "C-unwind" fn(*mut AnyObject, Sel, *mut AnyObject, Bool) -> Bool;
    type Terminate = unsafe extern "C-unwind" fn(*mut AnyObject, Sel, *mut AnyObject) -> usize;
    // SAFETY: yöntemler çalışma ortamına imzasız işlev olarak verilir, gerçek imzaları yanlarında yazar.
    let answers =
        unsafe { [std::mem::transmute::<Reopen, Imp>(reopen), std::mem::transmute::<Terminate, Imp>(terminate)] };
    add(sel!(applicationShouldHandleReopen:hasVisibleWindows:), answers[0], c"B@:@B");
    add(sel!(applicationShouldTerminate:), answers[1], c"Q@:@");
}
