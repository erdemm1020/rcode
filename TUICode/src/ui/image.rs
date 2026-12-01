//! A pane showing a picture, centred.
use super::row;
use crate::app::{App, PaneArea};
use ratatui::buffer::Buffer;
use ratatui::layout::{Alignment, Rect};
use ratatui::text::Line;
use ratatui::widgets::Widget;
use ratatui_image::Image;

pub fn draw(buf: &mut Buffer, app: &App, pane: &PaneArea, doc: usize) {
    let area = pane.text;
    let theme = app.theme();
    let message = |buf: &mut Buffer, text: &str| {
        let line = Rect { y: area.y + area.height / 2, height: area.height.min(1), ..area };
        row(buf, line, Line::from(text.to_string()).alignment(Alignment::Center), theme.text);
    };
    if app.config().images.protocol == "off" {
        return message(buf, "Aperçu des images désactivé");
    }
    match app.picture(doc, area.width, area.height).map(|p| &p.result) {
        None => message(buf, "Chargement de l'image…"),
        Some(Err(e)) => message(buf, e),
        Some(Ok(_)) if app.pictures_hidden() => {}
        Some(Ok(protocol)) => {
            let size = protocol.size();
            let (width, height) = (size.width.min(area.width), size.height.min(area.height));
            let place = Rect {
                x: area.x + (area.width - width) / 2,
                y: area.y + (area.height - height) / 2,
                width,
                height,
            };
            Image::new(protocol).render(place.intersection(buf.area), buf);
        }
    }
}
