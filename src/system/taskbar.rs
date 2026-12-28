//! Görev çubuğundaki önizlemenin altındaki önceki, çal ve sonraki düğmeleri.

use std::cell::RefCell;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows::Win32::UI::Shell::{
    DefSubclassProc, ITaskbarList3, SetWindowSubclass, THB_FLAGS, THB_ICON, THB_TOOLTIP, THBF_ENABLED, THUMBBUTTON,
    TaskbarList,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateIcon, GetSystemMetrics, HICON, RegisterWindowMessageW, SM_CXSMICON, WM_COMMAND,
};
use windows::core::{Result, w};

use super::MediaAction;

const CLICKED: usize = 0x1800;
const FIRST: u32 = 100;

struct Taskbar {
    list: ITaskbarList3,
    window: HWND,
    act: fn(MediaAction),
    /// Windows'un "düğme hazır" iletisi; pencere gizlenip açılınca yeniden gelir.
    created: u32,
    icons: [HICON; 4],
    playing: bool,
}

thread_local! {
    static TASKBAR: RefCell<Option<Taskbar>> = const { RefCell::new(None) };
}

#[derive(Clone, Copy)]
enum Shape {
    Previous,
    Play,
    Pause,
    Next,
}

impl Shape {
    /// Nokta (0-1 arası) şeklin içinde mi.
    fn covers(self, x: f32, y: f32) -> bool {
        let triangle = |left: f32, right: f32, x: f32| {
            let along = (x - left) / (right - left);
            (0.0..=1.0).contains(&along) && (y - 0.5).abs() <= 0.36 * (1.0 - along)
        };
        let bar = |from: f32, to: f32| (from..=to).contains(&x) && (y - 0.5).abs() <= 0.36;
        match self {
            Self::Play => triangle(0.24, 0.86, x),
            Self::Pause => bar(0.2, 0.41) || bar(0.59, 0.8),
            Self::Next => triangle(0.14, 0.7, x) || bar(0.72, 0.86),
            Self::Previous => triangle(0.14, 0.7, 1.0 - x) || bar(0.14, 0.28),
        }
    }

    fn icon(self, size: usize, shade: u8) -> Result<HICON> {
        const FINE: usize = 4;
        let mut pixels = Vec::with_capacity(size * size * 4);
        for index in 0..size * size {
            let (column, row) = (index % size, index / size);
            let step = |cell: usize, part: usize| (cell as f32 + (part as f32 + 0.5) / FINE as f32) / size as f32;
            let inside =
                (0..FINE * FINE).filter(|part| self.covers(step(column, part % FINE), step(row, part / FINE))).count();
            let alpha = (inside * 255 / (FINE * FINE)) as u8;
            pixels.extend([shade, shade, shade, alpha]);
        }
        let mask = vec![0u8; size.div_ceil(16) * 2 * size];
        // SAFETY: İki dizi de verilen boyun gerektirdiği uzunluktadır.
        unsafe { CreateIcon(None, size as i32, size as i32, 1, 32, mask.as_ptr(), pixels.as_ptr()) }
    }
}

/// Açık görev çubuğunda beyaz simge görünmez.
fn light() -> bool {
    let (mut value, mut size) = (0u32, 4u32);
    // SAFETY: Hedef dört baytlık bir sayıdır, boyu da öyle verilir.
    let read = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("SystemUsesLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut value).cast()),
            Some(&raw mut size),
        )
    };
    read.is_ok() && value == 1
}

impl Taskbar {
    fn buttons(&self) -> [THUMBBUTTON; 3] {
        let [previous, play, pause, next] = self.icons;
        let names = [
            crate::lang::t("Previous"),
            crate::lang::t(if self.playing { "Pause" } else { "Play" }),
            crate::lang::t("Next"),
        ];
        let icons = [previous, if self.playing { pause } else { play }, next];
        std::array::from_fn(|index| {
            let mut button = THUMBBUTTON {
                dwMask: THB_ICON | THB_TOOLTIP | THB_FLAGS,
                iId: FIRST + index as u32,
                hIcon: icons[index],
                dwFlags: THBF_ENABLED,
                ..Default::default()
            };
            let room = button.szTip.len() - 1;
            for (to, from) in button.szTip.iter_mut().zip(names[index].encode_utf16().take(room)) {
                *to = from;
            }
            button
        })
    }

    fn add(&self) {
        // SAFETY: Pencere uygulama boyunca yaşar. Düğme henüz yoksa Windows hata döner, ileti gelince yinelenir.
        let _ = unsafe { self.list.ThumbBarAddButtons(self.window, &self.buttons()) };
    }
}

pub fn open(window: HWND, act: fn(MediaAction)) -> Result<()> {
    // SAFETY: Arayüzün iş parçacığında, COM açıkken çağrılır.
    unsafe {
        let list: ITaskbarList3 = CoCreateInstance(&TaskbarList, None, CLSCTX_INPROC_SERVER)?;
        list.HrInit()?;
        let size = GetSystemMetrics(SM_CXSMICON).clamp(16, 64) as usize;
        let shade = if light() { 20 } else { 255 };
        let icons = [
            Shape::Previous.icon(size, shade)?,
            Shape::Play.icon(size, shade)?,
            Shape::Pause.icon(size, shade)?,
            Shape::Next.icon(size, shade)?,
        ];
        let created = RegisterWindowMessageW(w!("TaskbarButtonCreated"));
        let taskbar = Taskbar { list, window, act, created, icons, playing: false };
        taskbar.add();
        TASKBAR.with(|held| *held.borrow_mut() = Some(taskbar));
        SetWindowSubclass(window, Some(message), 1, 0).ok()
    }
}

pub fn show(playing: bool) {
    TASKBAR.with(|held| {
        if let Some(taskbar) = held.borrow_mut().as_mut()
            && taskbar.playing != playing
        {
            taskbar.playing = playing;
            // SAFETY: `add` ile aynı.
            let _ = unsafe { taskbar.list.ThumbBarUpdateButtons(taskbar.window, &taskbar.buttons()) };
        }
    });
}

unsafe extern "system" fn message(window: HWND, kind: u32, w: WPARAM, l: LPARAM, _: usize, _: usize) -> LRESULT {
    let act = TASKBAR.with(|held| {
        let held = held.try_borrow().ok()?;
        let taskbar = held.as_ref()?;
        if kind == taskbar.created {
            taskbar.add();
        }
        (kind == WM_COMMAND && (w.0 >> 16) & 0xffff == CLICKED).then_some(taskbar.act)
    });
    if let Some(act) = act {
        match (w.0 & 0xffff) as u32 - FIRST {
            0 => act(MediaAction::Previous),
            1 => act(MediaAction::Toggle),
            _ => act(MediaAction::Next),
        }
        return LRESULT(0);
    }
    // SAFETY: İletiler olduğu gibi sıradaki yordama aktarılır.
    unsafe { DefSubclassProc(window, kind, w, l) }
}
