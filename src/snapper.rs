//! `utils.other.Snapper`.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Frame {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Frame {
    pub fn x2(self) -> i32 {
        self.x.wrapping_add(self.w)
    }
    pub fn y2(self) -> i32 {
        self.y.wrapping_add(self.h)
    }
    fn beside(self, o: Frame) -> bool {
        overlaps(self.y, self.h, o.y, o.h)
    }
    fn above_or_below(self, o: Frame) -> bool {
        overlaps(self.x, self.w, o.x, o.w)
    }
}

/// `isNextToHorizontally` and `isNextToVertically`.
fn overlaps(a: i32, a_len: i32, b: i32, b_len: i32) -> bool {
    let between = |v: i32, min: i32, len: i32| v > min && v < min + len;
    between(a, b, b_len) || between(a + a_len, b, b_len) || between(b, a, a_len) || between(b + b_len, a, a_len)
}

pub trait Element {
    fn frame(&self) -> Frame;
    fn set_pos(&mut self, x: i32, y: i32);
    fn move_by(&mut self, dx: i32, dy: i32);
}

#[derive(Default)]
pub struct Snapper {
    /// What it snapped to, and whether that was sideways.
    to: Option<(Frame, bool)>,
    main_pos: i32,
    secondary: bool,
    secondary_pos: i32,
}

impl Snapper {
    pub fn unsnap(&mut self) {
        self.to = None;
    }
    /// `others`: what the element may snap to.
    pub fn move_by(&mut self, e: &mut dyn Element, others: &[Frame], range: i32, dx: i32, dy: i32) {
        match self.to {
            _ if range == 0 => e.move_by(dx, dy),
            None => self.move_free(e, others, range, dx, dy),
            Some((to, sideways)) => self.move_snapped(e, to, sideways, range, dx, dy),
        }
    }
    fn move_free(&mut self, e: &mut dyn Element, others: &[Frame], range: i32, dx: i32, dy: i32) {
        e.move_by(dx, dy);
        let own = e.frame();
        let closest = |dist: &dyn Fn(Frame) -> i32, next: &dyn Fn(Frame) -> bool| {
            let near = others.iter().copied().filter(|o| (1..=range).contains(&dist(*o)) && next(*o));
            near.min_by_key(|o| dist(*o))
        };
        let (beside, stacked) = (|o: Frame| own.beside(o), |o: Frame| own.above_or_below(o));
        let (found, at): (_, fn(Frame, Frame) -> [i32; 2]) = if dx > 0 {
            (closest(&|o| o.x - own.x2(), &beside), |own, o| [o.x - own.w, own.y])
        } else if dx < 0 {
            (closest(&|o| own.x - o.x2(), &beside), |own, o| [o.x2(), own.y])
        } else if dy > 0 {
            (closest(&|o| o.y - own.y2(), &stacked), |own, o| [own.x, o.y - own.h])
        } else if dy < 0 {
            (closest(&|o| own.y - o.y2(), &stacked), |own, o| [own.x, o.y2()])
        } else {
            return;
        };
        if let Some(o) = found {
            let [x, y] = at(own, o);
            e.set_pos(x, y);
            *self = Snapper { to: Some((o, dx != 0)), main_pos: 0, secondary: false, secondary_pos: self.secondary_pos };
        }
    }
    fn move_snapped(&mut self, e: &mut dyn Element, to: Frame, sideways: bool, range: i32, dx: i32, dy: i32) {
        let (along, across) = if sideways { (dy, dx) } else { (dx, dy) };
        if self.secondary {
            self.secondary_pos += along;
        } else if sideways {
            e.move_by(0, along);
        } else {
            e.move_by(along, 0);
        }
        self.main_pos += across;
        let own = e.frame();
        let next = if sideways { own.beside(to) } else { own.above_or_below(to) };
        if !next {
            self.unsnap();
        } else if !self.secondary {
            // its end to the other's end, or start to start
            let near = |dist: i32| dist > 0 && dist < range;
            let at = match (sideways, along) {
                (true, 1..) if near(to.y2() - own.y2()) => Some([own.x, to.y2() - own.h]),
                (true, ..=-1) if near(own.y - to.y) => Some([own.x, to.y]),
                (false, 1..) if near(to.x2() - own.x2()) => Some([to.x2() - own.w, own.y]),
                (false, ..=-1) if near(own.x - to.x) => Some([to.x, own.y]),
                _ => None,
            };
            if let Some([x, y]) = at {
                e.set_pos(x, y);
                self.secondary = true;
                self.secondary_pos = 0;
            }
        }
        if self.main_pos.abs() > range * 5 {
            self.unsnap();
        } else if self.secondary_pos.abs() > range * 5 {
            self.secondary = false;
        }
    }
}
