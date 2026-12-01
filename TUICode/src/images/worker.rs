//! The thread decoding pictures and scaling them to their place.
use super::{Decoded, Picker, decode};
use image::imageops::FilterType;
use ratatui::layout::Size;
use ratatui_image::Resize;
use ratatui_image::protocol::Protocol;
use std::path::PathBuf;
use std::sync::mpsc::{Sender, channel};
use std::thread;

/// Decoded pictures kept for the next change of size.
const KEPT: usize = 4;

pub struct Request {
    pub pane: usize,
    pub doc: usize,
    /// Changes when the file does.
    pub version: u64,
    pub path: PathBuf,
    /// Cells available.
    pub size: Size,
    pub picker: Picker,
}

pub struct Reply {
    pub pane: usize,
    pub doc: usize,
    pub version: u64,
    pub size: Size,
    /// What to draw and the size of the picture in pixels.
    pub result: Result<(Protocol, u32, u32), String>,
}

type Cache = Vec<(PathBuf, u64, Decoded)>;

fn prepare(request: &Request, cache: &mut Cache) -> Result<(Protocol, u32, u32), String> {
    let found = cache.iter().position(|c| c.0 == request.path && c.1 == request.version);
    let index = match found {
        Some(index) => index,
        None => {
            let decoded = decode(&request.path)?;
            cache.retain(|c| c.0 != request.path);
            if cache.len() == KEPT {
                cache.remove(0);
            }
            cache.push((request.path.clone(), request.version, decoded));
            cache.len() - 1
        }
    };
    let picture = &cache[index].2;
    let fit = Resize::Fit(Some(FilterType::Triangle));
    let protocol = request
        .picker
        .new_protocol(picture.pixels.clone(), request.size, fit)
        .map_err(|e| format!("Affichage impossible : {e}"))?;
    Ok((protocol, picture.width, picture.height))
}

#[derive(Default)]
pub struct Worker {
    jobs: Option<Sender<Request>>,
}

impl Worker {
    pub fn start(&mut self, reply: impl Fn(Reply) + Send + 'static) {
        let (sender, jobs) = channel::<Request>();
        thread::spawn(move || {
            let mut cache = Cache::new();
            for request in jobs {
                let result = prepare(&request, &mut cache);
                let Request { pane, doc, version, size, .. } = request;
                reply(Reply { pane, doc, version, size, result });
            }
        });
        self.jobs = Some(sender);
    }

    pub fn available(&self) -> bool {
        self.jobs.is_some()
    }

    pub fn send(&self, request: Request) -> bool {
        self.jobs.as_ref().is_some_and(|jobs| jobs.send(request).is_ok())
    }
}
