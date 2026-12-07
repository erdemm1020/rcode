//! The two animations of the window. Nothing moves, nothing is drawn: when they
//! are over no further frame is asked for.
use std::time::{Duration, Instant};

const GLIDE: Duration = Duration::from_millis(70);
const FADE: Duration = Duration::from_millis(110);

/// Fast at first, settling at the end.
fn ease(done: f32) -> f32 {
    1.0 - (1.0 - done).powi(3)
}

fn done(since: Instant, now: Instant, length: Duration) -> f32 {
    (now.saturating_duration_since(since).as_secs_f32() / length.as_secs_f32()).min(1.0)
}

type Point = (f32, f32);

/// A caret sliding from where it was to where it goes.
#[derive(Default)]
pub struct Glide {
    /// From, to, and since when.
    ends: Option<(Point, Point, Instant)>,
}

impl Glide {
    /// Where to paint now on the way to `target`, and whether it is still moving.
    pub fn toward(&mut self, target: Point, now: Instant) -> (Point, bool) {
        let here = match self.ends {
            Some((from, to, since)) => {
                let t = ease(done(since, now, GLIDE));
                (from.0 + (to.0 - from.0) * t, from.1 + (to.1 - from.1) * t)
            }
            None => target,
        };
        if self.ends.is_none_or(|(_, to, _)| to != target) {
            self.ends = Some((here, target, now));
        }
        (here, here != target)
    }

    /// The next position is taken at once.
    pub fn forget(&mut self) {
        self.ends = None;
    }
}

/// A popup appearing.
#[derive(Default)]
pub struct Fade {
    since: Option<Instant>,
}

impl Fade {
    /// How opaque something `open` is, from 0 to 1.
    pub fn level(&mut self, open: bool, now: Instant) -> f32 {
        if !open {
            self.since = None;
            return 0.0;
        }
        ease(done(*self.since.get_or_insert(now), now, FADE))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_caret_slides_then_stops() {
        let start = Instant::now();
        let mut caret = Glide::default();
        assert_eq!(caret.toward((0.0, 0.0), start), ((0.0, 0.0), false));
        assert_eq!(caret.toward((10.0, 0.0), start), ((0.0, 0.0), true));
        let (here, moving) = caret.toward((10.0, 0.0), start + GLIDE / 2);
        assert!(here.0 > 5.0 && here.0 < 10.0 && moving, "{here:?}");
        assert_eq!(caret.toward((10.0, 0.0), start + GLIDE), ((10.0, 0.0), false));
    }

    #[test]
    fn a_popup_fades_in_each_time_it_opens() {
        let start = Instant::now();
        let mut popup = Fade::default();
        assert_eq!(popup.level(true, start), 0.0);
        assert_eq!(popup.level(true, start + FADE), 1.0);
        assert_eq!(popup.level(false, start + FADE), 0.0);
        assert_eq!(popup.level(true, start + FADE * 2), 0.0);
    }
}
