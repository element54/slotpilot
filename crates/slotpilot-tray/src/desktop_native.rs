//! The tray on Windows and macOS: their own tray icon and menu
//! (`tray-icon`) with the event loop they need (`tao`) on the main thread,
//! while the runtime has a thread of its own, and their message boxes
//! (`rfd`).

use std::future::Future;
use std::pin::pin;
use std::sync::Arc;
use std::sync::mpsc::{Sender, channel};
use std::task::{Context, Poll, Wake, Waker};
use std::thread::Thread;
use std::time::Duration;

use rfd::{AsyncMessageDialog, MessageButtons, MessageDialogResult, MessageLevel};
use tao::event::{Event, StartCause};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy};
use tray_icon::menu::{CheckMenuItem, IsMenuItem, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{TrayIcon, TrayIconBuilder};

use crate::desktop::{Desktop, Message, Question};
use crate::icon::ICONS;
use crate::machine::Input;
use crate::menu::{Entry, Item, Menu};
use crate::runtime::Msg;

/// What the runtime wants of the main thread.
#[derive(Debug)]
enum Wanted {
    Show(Menu),
    /// An entry of the menu was clicked.
    Clicked(MenuEvent),
    /// The tray has ended.
    End,
}

/// How long the system's wish to end (a logout) waits for the service.
const END_WAIT: Duration = Duration::from_secs(25);

/// Runs a future on this thread.
fn block_on<F: Future>(future: F) -> F::Output {
    struct Unpark(Thread);
    impl Wake for Unpark {
        fn wake(self: Arc<Self>) {
            self.0.unpark();
        }
    }
    let waker = Waker::from(Arc::new(Unpark(std::thread::current())));
    let mut future = pin!(future);
    loop {
        match future.as_mut().poll(&mut Context::from_waker(&waker)) {
            Poll::Ready(output) => return output,
            Poll::Pending => std::thread::park(),
        }
    }
}

pub struct NativeDesktop {
    proxy: EventLoopProxy<Wanted>,
}

impl Desktop for NativeDesktop {
    fn show(&mut self, menu: Menu) {
        let _ = self.proxy.send_event(Wanted::Show(menu));
    }

    fn ask(&mut self, question: Question, answer: Box<dyn FnOnce(bool) + Send>) {
        std::thread::spawn(move || {
            // Windows shows its own texts on the buttons.
            let yes = question.yes.clone();
            let result = block_on(
                AsyncMessageDialog::new()
                    .set_level(MessageLevel::Warning)
                    .set_title(question.title)
                    .set_description(question.text)
                    .set_buttons(MessageButtons::OkCancelCustom(question.yes, question.no))
                    .show(),
            );
            answer(match result {
                MessageDialogResult::Ok | MessageDialogResult::Yes => true,
                MessageDialogResult::Custom(button) => button == yes,
                _ => false,
            });
        });
    }

    fn tell(&mut self, message: Message) {
        tracing::warn!("{}: {}", message.title, message.text);
        std::thread::spawn(move || {
            block_on(
                AsyncMessageDialog::new()
                    .set_level(MessageLevel::Warning)
                    .set_title(message.title)
                    .set_description(message.text)
                    .set_buttons(MessageButtons::Ok)
                    .show(),
            );
        });
    }
}

/// Tells the main thread when the runtime is gone, also after a panic.
struct EndOnDrop(EventLoopProxy<Wanted>);

impl Drop for EndOnDrop {
    fn drop(&mut self) {
        let _ = self.0.send_event(Wanted::End);
    }
}

/// An entry of the system's menu.
enum Drawn {
    Plain(MenuItem),
    Check(CheckMenuItem),
}

impl Drawn {
    fn new(entry: &Entry) -> Drawn {
        match entry.checked {
            Some(checked) => Drawn::Check(CheckMenuItem::new(
                &entry.label,
                entry.enabled,
                checked,
                None,
            )),
            None => Drawn::Plain(MenuItem::new(&entry.label, entry.enabled, None)),
        }
    }

    fn update(&self, entry: &Entry) {
        match self {
            Drawn::Plain(item) => {
                item.set_text(&entry.label);
                item.set_enabled(entry.enabled);
            }
            Drawn::Check(item) => {
                item.set_text(&entry.label);
                item.set_enabled(entry.enabled);
                item.set_checked(entry.checked == Some(true));
            }
        }
    }

    fn as_item(&self) -> &dyn IsMenuItem {
        match self {
            Drawn::Plain(item) => item,
            Drawn::Check(item) => item,
        }
    }
}

struct Shown {
    icon: TrayIcon,
    entries: Vec<(Item, Drawn)>,
}

impl Shown {
    fn new(menu: &Menu) -> Result<Shown, Box<dyn std::error::Error>> {
        let drawn = tray_icon::menu::Menu::new();
        let mut entries = Vec::new();
        for (index, group) in menu.groups.iter().enumerate() {
            if index > 0 {
                drawn.append(&PredefinedMenuItem::separator())?;
            }
            for entry in group {
                let item = Drawn::new(entry);
                drawn.append(item.as_item())?;
                entries.push((entry.item, item));
            }
        }
        // Windows scales it down itself, macOS to the height of its bar.
        let icon = ICONS[if cfg!(windows) { 1 } else { 3 }];
        let icon = tray_icon::Icon::from_rgba(icon.rgba.to_vec(), icon.size, icon.size)?;
        let icon = TrayIconBuilder::new()
            .with_icon(icon)
            .with_tooltip(&menu.tooltip)
            .with_menu(Box::new(drawn))
            .build()?;
        Ok(Shown { icon, entries })
    }

    /// The entries are always the same ones, in the same order, so an open
    /// menu stays open.
    fn update(&self, menu: &Menu) {
        for ((_, drawn), entry) in self.entries.iter().zip(menu.entries()) {
            drawn.update(entry);
        }
        if let Err(error) = self.icon.set_tooltip(Some(&menu.tooltip)) {
            tracing::warn!("cannot change the tooltip: {error}");
        }
    }

    fn clicked(&self, event: &MenuEvent) -> Option<Item> {
        self.entries
            .iter()
            .find(|(_, drawn)| drawn.as_item().id() == event.id())
            .map(|(item, _)| *item)
    }
}

/// Runs the icon on this, the main thread, and `runtime` on another, which
/// hears the clicks through `sender`; ends the process with it.
pub fn run(sender: Sender<Msg>, runtime: impl FnOnce(NativeDesktop) + Send + 'static) -> ! {
    #[cfg_attr(windows, allow(unused_mut))]
    let mut event_loop = EventLoopBuilder::<Wanted>::with_user_event().build();
    #[cfg(target_os = "macos")]
    {
        // No icon in the Dock and no menu bar of its own.
        use tao::platform::macos::{ActivationPolicy, EventLoopExtMacOS};
        event_loop.set_activation_policy(ActivationPolicy::Accessory);
    }
    let proxy = event_loop.create_proxy();
    let (ended, end) = channel::<()>();
    let spawned = std::thread::Builder::new()
        .name("runtime".to_owned())
        .spawn({
            let proxy = proxy.clone();
            move || {
                let _end = EndOnDrop(proxy.clone());
                let _ended = ended;
                runtime(NativeDesktop { proxy });
            }
        });
    if let Err(error) = spawned {
        tracing::error!("cannot start the runtime: {error}");
        std::process::exit(1);
    }

    // A click does not wake the event loop by itself.
    MenuEvent::set_event_handler(Some(Arc::new(move |event| {
        let _ = proxy.send_event(Wanted::Clicked(event));
    })));
    let mut shown: Option<Shown> = None;
    // The icon has to wait for the event loop on macOS.
    let mut ready = false;
    let mut waiting: Option<Menu> = None;
    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        match event {
            Event::NewEvents(StartCause::Init) => ready = true,
            Event::UserEvent(Wanted::Show(menu)) => waiting = Some(menu),
            Event::UserEvent(Wanted::Clicked(event)) => {
                if let Some(item) = shown.as_ref().and_then(|shown| shown.clicked(&event)) {
                    let _ = sender.send(Msg::Clicked(item));
                }
            }
            Event::UserEvent(Wanted::End) => {
                shown = None;
                *control_flow = ControlFlow::Exit;
            }
            // Also when the system ends the app, e.g. at a logout: the
            // service has to end in order first.
            Event::LoopDestroyed => {
                let _ = sender.send(Msg::Input(Input::MustQuit));
                let _ = end.recv_timeout(END_WAIT);
            }
            _ => {}
        }
        if ready && let Some(menu) = waiting.take() {
            match &shown {
                Some(shown) => shown.update(&menu),
                None => match Shown::new(&menu) {
                    Ok(new) => shown = Some(new),
                    Err(error) => tracing::error!("no tray icon: {error}"),
                },
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn futures_run_on_this_thread() {
        let (sender, receiver) = channel();
        let mut polled = false;
        let value = block_on(std::future::poll_fn(move |context| {
            if polled {
                return Poll::Ready(receiver.recv().unwrap());
            }
            polled = true;
            let (waker, sender) = (context.waker().clone(), sender.clone());
            std::thread::spawn(move || {
                sender.send(7).unwrap();
                waker.wake();
            });
            Poll::Pending
        }));
        assert_eq!(value, 7);
    }
}
