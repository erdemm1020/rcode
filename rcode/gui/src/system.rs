//! What reaches the editor from the system rather than from its window: files to
//! open, and "Quit" from the Dock.
use crate::view::Editor;
use futures::StreamExt;
use futures::channel::mpsc::UnboundedReceiver;
use gpui::Context;
#[cfg(target_os = "macos")]
use rcode::action::Action;
use rcode::lsp::uri::uri_to_path;
use std::path::PathBuf;

pub enum Request {
    /// `file://` addresses, from the Finder or a file dropped on the Dock icon.
    Open(Vec<String>),
    #[cfg(target_os = "macos")]
    Quit,
}

impl Editor {
    pub fn listen(&self, mut requests: UnboundedReceiver<Request>, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            while let Some(request) = requests.next().await {
                let served = this.update(cx, |this, cx| {
                    match request {
                        Request::Open(urls) => {
                            let paths: Vec<PathBuf> =
                                urls.iter().filter_map(|u| uri_to_path(u)).collect();
                            this.app.open_from_system(&paths);
                        }
                        #[cfg(target_os = "macos")]
                        Request::Quit => this.app.dispatch(Action::Quit),
                    }
                    cx.activate(true);
                    this.after(cx);
                });
                if served.is_err() {
                    break;
                }
            }
        })
        .detach();
    }
}
